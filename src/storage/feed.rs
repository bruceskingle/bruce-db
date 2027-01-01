//! A store's feed (replication.md Section 3): its Journal served in order, a page at a time, after a reader's Cursor;
//! the Cursors a store keeps for the Nodes it pulls from; and the records it received which it could not yet verify,
//! held aside until it can.
//!
//! The server keeps nothing about its readers (replication.md Section 2, principle 2): a request carries its Cursor,
//! and a page is read from the Journal's hours, those not yet compacted and those kept after compaction, from the
//! hour the Cursor is in. Nothing is read in proportion to the store: a Cursor older than the Journal kept, or one the
//! Journal kept no longer reaches without a gap, is answered [`Feed::TooFarBehind`], never with a scan.

use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use anyhow::Context;
use bruce_graphql::bruce_id::BruceId;
use serde::{Deserialize, Serialize};

use super::{Body, FileStorage, JOURNAL, KEPT, Line};
use crate::files::{restore, write_atomically};
use crate::records::Item;
use crate::scalars::Time;

/// The file of a store's Cursors, one for each Node it pulls from.
const CURSORS: &str = "cursors.json";

/// The file of the records a store received and could not yet verify.
const HELD_ASIDE: &str = "held-aside.json";

/// A record in a store's feed: its number in the Journal, the peer the store received it from, if it did, and the
/// record as stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub n: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub record: Item,
    /// The Versions of its Object it superseded, which the store dropped (records.md Section 6.2).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supersedes: Vec<BruceId>,
}

/// A store's answer to a request for its changes after a Cursor (replication.md Sections 3.2 and 6.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "answer")]
pub enum Feed {
    /// The changes after the Cursor, in Journal order, of the store's generation: from its start, if the Cursor named
    /// another. `last` is the number the reader's Cursor moves to, which covers the lines read and not served, such as
    /// the store's own Record Index and a batch a crash cut short, so that the reader never asks for them again.
    /// `more` says the page was cut at its limit, so that the reader asks again at once.
    #[serde(rename_all = "camelCase")]
    Page {
        generation: u32,
        changes: Vec<Change>,
        last: u64,
        more: bool,
    },
    /// The Cursor is older than the oldest number the Journal keeps, or the Journal kept has a gap after it, as when a
    /// damaged line could not be read: the reader makes a Full Copy (replication.md Section 5).
    #[serde(rename_all = "camelCase")]
    TooFarBehind { generation: u32, oldest: u64 },
    /// Nothing for the reader now: the Node had no room to start, or to go on holding, its request, and asks it to come
    /// back after the seconds given, or to go to another Node which holds the same data (replication.md Section 3.5).
    /// The reader's Cursor stays where it was.
    #[serde(rename_all = "camelCase")]
    ComeBackLater { seconds: u32 },
}

/// A signal raised each time a store's Journal grows, by a count of the times, so that a Node holding a reader's
/// request for changes until there is something to serve it wakes at once, and wakes no one else.
#[derive(Debug, Default)]
pub struct Grown {
    times: Mutex<u64>,
    signal: Condvar,
}

impl Grown {
    /// How many times the Journal has grown, to wait past: read before the feed is, so that growth between the two is
    /// not missed.
    pub fn times(&self) -> u64 {
        self.times.lock().map(|times| *times).unwrap_or_default()
    }

    /// Says that the Journal grew.
    pub(super) fn raise(&self) {
        if let Ok(mut times) = self.times.lock() {
            *times += 1;
        }
        self.signal.notify_all();
    }

    /// Wakes every waiter without the Journal having grown, so that each looks again at why it waits, as when a Node
    /// makes room among the requests it holds, or closes.
    pub fn wake(&self) {
        let _times = self.times.lock();
        self.signal.notify_all();
    }

    /// Waits until the Journal has grown past `seen` times, or for `timeout`, or until woken, whichever is first.
    pub fn wait(&self, seen: u64, timeout: Duration) {
        let Ok(times) = self.times.lock() else {
            return;
        };
        if *times != seen {
            return;
        }
        let _ = self.signal.wait_timeout(times, timeout);
    }
}

/// What a reader keeps for each Node it pulls from (replication.md Section 3.2): the Node, the generation of its store,
/// and the last number received.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    pub node: BruceId,
    pub generation: u32,
    pub number: u64,
}

/// A record received from a peer which could not yet be verified, as when the Key it was signed with has not arrived
/// (replication.md Section 3.4): neither stored as valid nor refused, and tried again as the store's pulls go on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldAside {
    /// The peer it came from.
    pub from: BruceId,
    /// When it was first held aside, by which a record held too long is reported.
    pub since: Time,
    /// Whether it has been reported as held too long, so that it is reported once.
    #[serde(default)]
    pub reported: bool,
    /// Why it could not be verified, the last time it was tried.
    pub reason: String,
    pub record: Item,
    /// The Versions the peer said it superseded, as a Full Copy gives them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supersedes: Vec<BruceId>,
}

/// A Journal file: its hour, and its path, among those not yet compacted or among those kept.
struct HourFile {
    hour: String,
    path: PathBuf,
}

/// A batch whose lines have been read and whose commit has not: its first number, and its records.
type OpenBatch = (u64, Vec<Change>);

impl FileStorage {
    /// The store's generation, which its feed's pages carry, and which changes when the store is restored or rebuilt,
    /// so that its numbers are not taken for those given before.
    pub fn generation(&self) -> anyhow::Result<u32> {
        Ok(self.lock()?.state.generation)
    }

    /// The changes after the number given, of the generation given, up to about `limit` records: a batch is never cut,
    /// so that a reader holds all of one or none of it, as the store does (replication.md Section 3.2). A Cursor of
    /// another generation is answered from the store's start.
    pub fn changes(&self, generation: u32, after: u64, limit: usize) -> anyhow::Result<Feed> {
        // Held throughout, so that no line is appended, and no hour compacted, while the page is read.
        let inner = self.lock()?;
        let current = inner.state.generation;
        let after = if generation == current { after } else { 0 };
        let next = inner.state.next;
        if after + 1 >= next {
            return Ok(Feed::Page {
                generation: current,
                changes: Vec::new(),
                last: after,
                more: false,
            });
        }

        let files = self.journal_files()?;
        let mut firsts = Vec::with_capacity(files.len());
        for file in &files {
            firsts.push(first_number(file)?);
        }
        let oldest = firsts.iter().flatten().next().copied().unwrap_or(next);
        if after + 1 < oldest {
            return Ok(Feed::TooFarBehind {
                generation: current,
                oldest,
            });
        }
        // The last file which starts at or before the first number wanted; every earlier one is wholly read.
        let start = firsts
            .iter()
            .rposition(|first| first.is_some_and(|first| first <= after + 1))
            .unwrap_or(0);

        let mut changes = Vec::new();
        let mut last = after;
        let mut previous: Option<u64> = None;
        let mut batch: Option<OpenBatch> = None;
        for file in &files[start..] {
            let mut reader = BufReader::new(
                File::open(&file.path).with_context(|| format!("Unable to read the Journal's hour {}", file.hour))?,
            );
            let mut text = String::new();
            loop {
                text.clear();
                if reader.read_line(&mut text)? == 0 {
                    break;
                }
                // A damaged line is found by the gap it leaves in the numbers around it.
                let Ok(line) = Line::parse(text.trim_end_matches('\n')) else {
                    continue;
                };
                let n = line.n;
                let gap = previous.is_some_and(|previous| n != previous + 1);
                previous = Some(n);
                if n <= after {
                    continue;
                }
                if gap {
                    // Whatever was read before the gap is served; the next request meets the gap at once.
                    if changes.is_empty() {
                        return Ok(Feed::TooFarBehind {
                            generation: current,
                            oldest,
                        });
                    }
                    return Ok(Feed::Page {
                        generation: current,
                        changes,
                        last,
                        more: true,
                    });
                }
                match (line.batch, line.body) {
                    (_, Body::Commit(commit)) => {
                        if let Some((first, records)) = batch.take()
                            && first == commit.first
                        {
                            changes.extend(records);
                        }
                        last = n;
                    }
                    (Some(first), body) => {
                        // A batch's lines are together; one whose commit never came is replaced by the next.
                        if batch.as_ref().is_none_or(|(open, _)| *open != first) {
                            batch = Some((first, Vec::new()));
                        }
                        if let (Body::Record(stored), Some((_, records))) = (body, batch.as_mut()) {
                            records.push(Change {
                                n,
                                from: line.from,
                                record: stored.record,
                                supersedes: stored.supersedes,
                            });
                        }
                    }
                    (None, body) => {
                        batch = None;
                        if let Body::Record(stored) = body {
                            changes.push(Change {
                                n,
                                from: line.from,
                                record: stored.record,
                                supersedes: stored.supersedes,
                            });
                        }
                        last = n;
                    }
                }
                if batch.is_none() && changes.len() >= limit {
                    return Ok(Feed::Page {
                        generation: current,
                        changes,
                        last,
                        more: true,
                    });
                }
            }
        }
        // Every line up to the Journal's next number has been read, a batch a crash cut short among them.
        Ok(Feed::Page {
            generation: current,
            changes,
            last: next - 1,
            more: false,
        })
    }

    /// The store's generation and the last number it has given, the watermark of a Full Copy begun now
    /// (replication.md Section 5.2): what the walk does not bring, the feed after it does.
    pub fn watermark(&self) -> anyhow::Result<(u32, u64)> {
        let inner = self.lock()?;
        Ok((inner.state.generation, inner.state.next - 1))
    }

    /// Whether the store's feed can still be read from the number given, of the generation given, without a Cursor
    /// there being answered too far behind: the generation is the store's, and the Journal kept reaches back to it.
    /// A Full Copy whose watermark it no longer reaches has expired (replication.md Section 5.2). Reads the first line
    /// of each hour kept, not the hours.
    pub fn reaches(&self, generation: u32, after: u64) -> anyhow::Result<bool> {
        let inner = self.lock()?;
        if generation != inner.state.generation {
            return Ok(false);
        }
        if after + 1 >= inner.state.next {
            return Ok(true);
        }
        for file in self.journal_files()? {
            if let Some(first) = first_number(&file)? {
                return Ok(first <= after + 1);
            }
        }
        Ok(false)
    }

    /// The Journal's files, those kept after compaction and those not yet compacted, oldest first.
    fn journal_files(&self) -> anyhow::Result<Vec<HourFile>> {
        let mut files = Vec::new();
        for dir in [self.dir.join(JOURNAL).join(KEPT), self.dir.join(JOURNAL)] {
            for entry in fs::read_dir(&dir).with_context(|| format!("Unable to list {}", dir.display()))? {
                let path = entry?.path();
                if path.is_file()
                    && path.extension().is_some_and(|extension| extension == "jsonl")
                    && let Some(hour) = path.file_stem().and_then(|stem| stem.to_str())
                {
                    files.push(HourFile {
                        hour: hour.to_string(),
                        path,
                    });
                }
            }
        }
        files.sort_by(|a, b| a.hour.cmp(&b.hour));
        Ok(files)
    }

    /// The store's Cursor of the Node given, if it has pulled from it.
    pub fn cursor(&self, node: &BruceId) -> anyhow::Result<Option<Cursor>> {
        let _inner = self.lock()?;
        Ok(self.read_cursors()?.into_iter().find(|cursor| cursor.node == *node))
    }

    /// Keeps the Cursor given, in place of the one of its Node.
    pub fn set_cursor(&self, cursor: Cursor) -> anyhow::Result<()> {
        let _inner = self.lock()?;
        let mut cursors = self.read_cursors()?;
        cursors.retain(|held| held.node != cursor.node);
        cursors.push(cursor);
        cursors.sort_by_key(|cursor| cursor.node);
        write_atomically(&self.dir.join(CURSORS), &serde_json::to_vec_pretty(&cursors)?)
    }

    fn read_cursors(&self) -> anyhow::Result<Vec<Cursor>> {
        let path = self.dir.join(CURSORS);
        if !path.exists() && !restore(&path) {
            return Ok(Vec::new());
        }
        serde_json::from_slice(&fs::read(&path)?)
            .with_context(|| format!("{} is not a list of Cursors", path.display()))
    }

    /// The records held aside, in the order they were received.
    pub fn held_aside(&self) -> anyhow::Result<Vec<HeldAside>> {
        let _inner = self.lock()?;
        self.read_held_aside()
    }

    /// Holds a record aside, with the Versions it superseded, if a Full Copy said, or, if it already is, notes the
    /// reason it still cannot be verified.
    pub fn hold_aside(
        &self,
        record: &Item,
        supersedes: &[BruceId],
        from: &BruceId,
        reason: &str,
        now: Time,
    ) -> anyhow::Result<()> {
        let _inner = self.lock()?;
        let mut held = self.read_held_aside()?;
        match held.iter_mut().find(|held| held.record == *record) {
            Some(held) => held.reason = reason.to_string(),
            None => held.push(HeldAside {
                from: *from,
                since: now,
                reported: false,
                reason: reason.to_string(),
                record: record.clone(),
                supersedes: supersedes.to_vec(),
            }),
        }
        write_atomically(&self.dir.join(HELD_ASIDE), &serde_json::to_vec_pretty(&held)?)
    }

    /// Keeps, of the records held aside, only those given, which are still held aside, as their reasons and reports
    /// now say.
    pub fn set_held_aside(&self, held: &[HeldAside]) -> anyhow::Result<()> {
        let _inner = self.lock()?;
        write_atomically(&self.dir.join(HELD_ASIDE), &serde_json::to_vec_pretty(held)?)
    }

    fn read_held_aside(&self) -> anyhow::Result<Vec<HeldAside>> {
        let path = self.dir.join(HELD_ASIDE);
        if !path.exists() && !restore(&path) {
            return Ok(Vec::new());
        }
        serde_json::from_slice(&fs::read(&path)?)
            .with_context(|| format!("{} is not a list of records held aside", path.display()))
    }
}

/// The number of a Journal file's first line which can be read, if any can.
fn first_number(file: &HourFile) -> anyhow::Result<Option<u64>> {
    let reader = BufReader::new(
        File::open(&file.path).with_context(|| format!("Unable to read the Journal's hour {}", file.hour))?,
    );
    for text in reader.lines() {
        if let Ok(line) = Line::parse(&text?) {
            return Ok(Some(line.n));
        }
    }
    Ok(None)
}
