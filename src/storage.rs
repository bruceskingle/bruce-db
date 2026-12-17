//! The file backend for records as the new design stores them (backends.md Section 4): a Domain's directory holding a
//! Journal of an hour a file, indexed in memory until it is compacted, and each Sequence's records in files of their
//! own, one for its records with no date and one a day for those whose sort keys start with one.
//!
//! A record is a [`StoredRecord`], whose sort key ends with its Absolute ID, so a store keeps every Version it is
//! given and putting one already held changes nothing, unless it arrives with Notarisations the store has not seen,
//! which are added to it (backends.md Sections 3.3 and 4.5). Every line ends with a checksum; a damaged line is
//! skipped with a warning and noted, and the record is missing until a peer repairs it.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, anyhow, bail, ensure};
use bruce_graphql::bruce_id::BruceId;
use log::warn;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::file::{restore, write_atomically};
use crate::item::{check, crc32, seal};
use crate::records::StoredRecord;

/// The version of this layout, in `format.json`: 3, the first of the new design, after the earlier design's 1 and 2.
pub const LAYOUT: u32 = 3;

/// How long compacted hours are kept for readers catching up (backends.md Section 4.2), three days as recommended.
pub const KEEP_HOURS: time::Duration = time::Duration::days(3);

/// The Journal's directory, and within it the compacted hours kept.
const JOURNAL: &str = "journal";
const KEPT: &str = "kept";

/// What a put did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    /// The Version was not held, and is now.
    New,
    /// The Version was held, and the copy given brought Notarisations it did not have, which were added.
    Merged,
    /// The Version was held with every Notarisation the copy given has, so nothing changed.
    Held,
}

/// Whether a visitor of a query wants more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Stop,
}

/// A line of the Journal or of a Sequence's file: the Journal's number for the record, when this store stored it, the
/// peer it came from, if it did, and the record. The checksum is added after, as the line's last field.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Line {
    n: u64,
    t: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    record: StoredRecord,
}

impl Line {
    /// The line as it is written, with its checksum and without its newline.
    fn to_text(&self) -> anyhow::Result<String> {
        let mut text = serde_json::to_string(self).context("Unable to write a record as a line")?;
        seal(&mut text);
        Ok(text)
    }

    /// Reads a line, checking its checksum first.
    fn parse(text: &str) -> anyhow::Result<Line> {
        check(text)?;
        serde_json::from_str(text).context("The line is not a record")
    }
}

/// The layout's settings and the Journal's state (backends.md Section 4.7).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct State {
    /// How a Sequence's directory is chosen from its hash key.
    split: Split,
    /// The store's generation, which changes on a restore from backup.
    generation: u32,
    /// The Journal's next number.
    next: u64,
}

/// How a store splits its Sequences into directories (backends.md Section 4.1 and Appendix A.1): by a function of the
/// whole hash key, as DynamoDB places an item by a hash of its partition key, so that the spread is even whatever kind
/// of ID a Sequence has and however IDs were allocated. Recorded in `state.json` when the store is made, so that the
/// default can change without breaking a store made before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Split {
    /// The function: `CRC32`, IEEE, as each line's checksum is.
    function: String,
    /// How many of its low bits, a multiple of 5, each 5 written as one character of the Bruce ID alphabet.
    bits: u32,
}

impl Split {
    /// The split a new store is made with: the low ten bits of a CRC32, two characters, 1,024 directories.
    fn default_for_new() -> Split {
        Split {
            function: "CRC32".to_string(),
            bits: 10,
        }
    }

    /// Refuses a split this code does not know, rather than guess at where a store's files are.
    fn check(&self) -> anyhow::Result<()> {
        ensure!(
            self.function == "CRC32",
            "The store is split by {}, which this code does not know",
            self.function
        );
        ensure!(
            self.bits > 0 && self.bits <= 30 && self.bits.is_multiple_of(5),
            "The store is split by {} bits, not a multiple of 5 up to 30",
            self.bits
        );
        Ok(())
    }

    /// The directory name of a key: the function's low bits, written in the Bruce ID alphabet.
    fn name(&self, key: &str) -> String {
        const ALPHABET: &[u8; 32] = b"0123456789ABCDFGHJKLMNPQRSTVWXYZ";
        let value = crc32(&[key.as_bytes()]) & ((1u32 << self.bits) - 1);
        (0..self.bits / 5)
            .rev()
            .map(|place| ALPHABET[((value >> (5 * place)) & 31) as usize] as char)
            .collect()
    }
}

/// `format.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Format {
    layout: u32,
}

/// A record's hash key and sort key.
type Keys = (String, String);

/// Where a record of an hour not yet compacted is: the hour's file, the line's place in it, and its number.
#[derive(Debug, Clone)]
struct Pending {
    hour: String,
    offset: u64,
    length: usize,
    n: u64,
}

/// A line which could not be read, noted in `damaged.json` for repair.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Damage {
    file: String,
    offset: u64,
    error: String,
}

/// What a store keeps in memory, behind its lock.
struct Inner {
    state: State,
    /// The records of the hours not yet compacted, by their hash key and sort key.
    pending: BTreeMap<(String, String), Pending>,
    /// The hour being appended to, and its file.
    hour: Option<(String, File)>,
    damaged: Vec<Damage>,
}

/// The clock a store reads, for the time each record is stored and the Journal's hours: the system's, or a test's.
pub type Clock = Box<dyn Fn() -> OffsetDateTime + Send + Sync>;

/// A Domain's records in files.
pub struct FileStorage {
    /// The Domain's directory, `<root>/<Domain ID>`.
    dir: PathBuf,
    /// The time each record is stored, and so the Journal's hours.
    clock: Clock,
    sync_each_put: std::sync::atomic::AtomicBool,
    inner: Mutex<Inner>,
}

impl FileStorage {
    /// Opens the store of the Domain in root, a directory of Domains, making it if it is not there, with the
    /// system's clock.
    pub fn open(root: &Path, domain: &BruceId) -> anyhow::Result<FileStorage> {
        FileStorage::open_with_clock(root, domain, Box::new(OffsetDateTime::now_utc))
    }

    /// Opens the store with the clock given, see open.
    pub fn open_with_clock(root: &Path, domain: &BruceId, clock: Clock) -> anyhow::Result<FileStorage> {
        let dir = root.join(domain.canonical());
        fs::create_dir_all(dir.join(JOURNAL).join(KEPT))
            .with_context(|| format!("Unable to make the store's directory {}", dir.display()))?;
        let format_path = dir.join("format.json");
        if format_path.exists() {
            let format: Format = serde_json::from_slice(&fs::read(&format_path)?)
                .with_context(|| format!("{} is not a layout's version", format_path.display()))?;
            ensure!(
                format.layout == LAYOUT,
                "The store in {} is of layout {}, which this code does not read; it reads {LAYOUT}",
                dir.display(),
                format.layout
            );
        } else {
            write_atomically(&format_path, &serde_json::to_vec(&Format { layout: LAYOUT })?)?;
        }
        let state_path = dir.join("state.json");
        let state = if state_path.exists() || restore(&state_path) {
            let state: State = serde_json::from_slice(&fs::read(&state_path)?)
                .with_context(|| format!("{} is not a store's state", state_path.display()))?;
            state.split.check()?;
            state
        } else {
            let state = State {
                split: Split::default_for_new(),
                generation: 1,
                next: 1,
            };
            write_atomically(&state_path, &serde_json::to_vec(&state)?)?;
            state
        };
        let storage = FileStorage {
            dir,
            clock,
            sync_each_put: std::sync::atomic::AtomicBool::new(true),
            inner: Mutex::new(Inner {
                state,
                pending: BTreeMap::new(),
                hour: None,
                damaged: Vec::new(),
            }),
        };
        storage.index_journal()?;
        Ok(storage)
    }

    /// Indexes the hours not yet compacted, and moves the Journal's next number past every number in them.
    fn index_journal(&self) -> anyhow::Result<()> {
        let mut inner = self.lock()?;
        for hour in self.hours()? {
            let path = self.hour_path(&hour);
            let mut offset = 0u64;
            let mut reader = BufReader::new(File::open(&path)?);
            let mut text = String::new();
            loop {
                text.clear();
                let read = reader.read_line(&mut text)?;
                if read == 0 {
                    break;
                }
                let line_text = text.trim_end_matches('\n');
                match Line::parse(line_text) {
                    Ok(line) => {
                        inner.state.next = inner.state.next.max(line.n + 1);
                        let keys = (line.record.hash_key().clone(), line.record.sort_key().clone());
                        inner.pending.insert(
                            keys,
                            Pending {
                                hour: hour.clone(),
                                offset,
                                length: line_text.len(),
                                n: line.n,
                            },
                        );
                    }
                    Err(error) => note_damage(&mut inner, &path, offset, &error),
                }
                offset += read as u64;
            }
        }
        Ok(())
    }

    /// Whether each put is synced to the disk before it returns, as it is unless this says otherwise, e.g. for a bulk
    /// load, which calls sync when it ends.
    pub fn set_sync(&self, sync_each_put: bool) {
        self.sync_each_put
            .store(sync_each_put, std::sync::atomic::Ordering::Relaxed);
    }

    /// Syncs what has been put to the disk.
    pub fn sync(&self) -> anyhow::Result<()> {
        let inner = self.lock()?;
        if let Some((_, file)) = &inner.hour {
            file.sync_data()?;
        }
        Ok(())
    }

    /// Stores a record, given with the peer it came from, if it did, unless the same Version is held: then only
    /// Notarisations it brings which the store has not are added (backends.md Section 4.5). A different Version under
    /// the same keys is refused, since a sort key ends with the Absolute ID and a Version never changes.
    pub fn put(&self, record: &StoredRecord, from: Option<&str>) -> anyhow::Result<Stored> {
        ensure!(
            record.hash_key().split('/').count() == 3,
            "{} is not a hash key, <Domain>/<Kind>/<Sequence>",
            record.hash_key()
        );
        ensure!(!record.sort_key().is_empty(), "A record's sort key is empty");
        let mut inner = self.lock()?;
        let held = self.get_locked(&inner, record.hash_key(), record.sort_key())?;
        let (to_write, result) = match held {
            None => (record.clone(), Stored::New),
            Some(held) => {
                ensure!(
                    held.value() == record.value(),
                    "A different Version is held at {} {}",
                    record.hash_key(),
                    record.sort_key()
                );
                let mut notarisations = held.metadata().notarisations().to_vec();
                for notarisation in record.metadata().notarisations() {
                    if !notarisations.contains(notarisation) {
                        notarisations.push(notarisation.clone());
                    }
                }
                if notarisations.len() == held.metadata().notarisations().len() {
                    return Ok(Stored::Held);
                }
                let metadata = held.metadata().to_builder().with_notarisations(notarisations).build()?;
                (held.to_builder().with_metadata(metadata).build()?, Stored::Merged)
            }
        };
        self.append(&mut inner, to_write, from)?;
        Ok(result)
    }

    /// Appends a record to the hour's Journal file, and indexes it.
    fn append(&self, inner: &mut Inner, record: StoredRecord, from: Option<&str>) -> anyhow::Result<()> {
        let now = (self.clock)();
        let hour = hour_name(now)?;
        if inner.hour.as_ref().is_none_or(|(open, _)| *open != hour) {
            let file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.hour_path(&hour))
                .with_context(|| format!("Unable to open the Journal's hour {hour}"))?;
            inner.hour = Some((hour.clone(), file));
        }
        let n = inner.state.next;
        let keys = (record.hash_key().clone(), record.sort_key().clone());
        let text = Line {
            n,
            t: crate::scalars::Time::new(now)
                .ok_or_else(|| anyhow!("The store's clock is not in UTC"))?
                .to_string(),
            from: from.map(str::to_string),
            record,
        }
        .to_text()?;
        let Some((_, file)) = inner.hour.as_mut() else {
            bail!("The Journal's hour is not open");
        };
        let offset = file.seek(SeekFrom::End(0))?;
        file.write_all(text.as_bytes())?;
        file.write_all(b"\n")?;
        if self.sync_each_put.load(std::sync::atomic::Ordering::Relaxed) {
            file.sync_data()?;
        }
        inner.state.next = n + 1;
        inner.pending.insert(
            keys,
            Pending {
                hour,
                offset,
                length: text.len(),
                n,
            },
        );
        Ok(())
    }

    /// The record at a hash key and sort key, if there is one.
    pub fn get(&self, hash_key: &str, sort_key: &str) -> anyhow::Result<Option<StoredRecord>> {
        let inner = self.lock()?;
        self.get_locked(&inner, hash_key, sort_key)
    }

    fn get_locked(&self, inner: &Inner, hash_key: &str, sort_key: &str) -> anyhow::Result<Option<StoredRecord>> {
        if let Some(pending) = inner.pending.get(&(hash_key.to_string(), sort_key.to_string())) {
            return Ok(Some(self.read_pending(pending)?.record));
        }
        let path = self.file_path(&inner.state, hash_key, sort_key)?;
        let mut found = None;
        self.read_file(&path, &mut |line| {
            if line.record.sort_key() == sort_key {
                found = Some(line.record);
                return Ok(Flow::Stop);
            }
            Ok(Flow::Continue)
        })?;
        Ok(found)
    }

    /// The records of a hash key with sort keys in range, in sort key order, one at a time, until visit says Stop.
    pub fn query(
        &self,
        hash_key: &str,
        range: Range<&str>,
        visit: &mut dyn FnMut(StoredRecord) -> anyhow::Result<Flow>,
    ) -> anyhow::Result<()> {
        let inner = self.lock()?;
        let mut records: BTreeMap<String, StoredRecord> = BTreeMap::new();
        let in_range = |key: &str| key >= range.start && key < range.end;
        for path in self.sequence_files(&inner.state, hash_key, &range)? {
            self.read_file(&path, &mut |line| {
                if in_range(line.record.sort_key()) {
                    records.insert(line.record.sort_key().clone(), line.record);
                }
                Ok(Flow::Continue)
            })?;
        }
        let from = (hash_key.to_string(), range.start.to_string());
        for ((key_hash, sort_key), pending) in inner.pending.range(from..) {
            if key_hash != hash_key || !in_range(sort_key) {
                break;
            }
            records.insert(sort_key.clone(), self.read_pending(pending)?.record);
        }
        drop(inner);
        for record in records.into_values() {
            if visit(record)? == Flow::Stop {
                break;
            }
        }
        Ok(())
    }

    /// Compacts the oldest hour which has ended into the Sequences' files, a file at a time, then moves it to the kept
    /// hours, and deletes kept hours older than KEEP_HOURS. Says whether there was an hour to compact.
    pub fn compact(&self) -> anyhow::Result<bool> {
        let now = (self.clock)();
        let current = hour_name(now)?;
        let Some(hour) = self.hours()?.into_iter().find(|hour| *hour < current) else {
            self.delete_old_kept(now)?;
            return Ok(false);
        };
        let mut inner = self.lock()?;
        let mut by_file: BTreeMap<PathBuf, Vec<(Keys, Pending)>> = BTreeMap::new();
        for (keys, pending) in inner.pending.iter().filter(|(_, pending)| pending.hour == hour) {
            let path = self.file_path(&inner.state, &keys.0, &keys.1)?;
            by_file.entry(path).or_default().push((keys.clone(), pending.clone()));
        }
        for (path, entries) in &by_file {
            let mut lines: BTreeMap<String, String> = BTreeMap::new();
            self.read_file_text(path, &mut |sort_key, text| {
                lines.insert(sort_key, text);
            })?;
            for ((_, sort_key), pending) in entries {
                lines.insert(sort_key.clone(), self.read_pending_text(pending)?);
            }
            let mut bytes = Vec::new();
            for text in lines.values() {
                bytes.extend_from_slice(text.as_bytes());
                bytes.push(b'\n');
            }
            write_atomically(path, &bytes)?;
        }
        inner.pending.retain(|_, pending| pending.hour != hour);
        if inner.hour.as_ref().is_some_and(|(open, _)| *open == hour) {
            inner.hour = None;
        }
        let state = inner.state.clone();
        write_atomically(&self.dir.join("state.json"), &serde_json::to_vec(&state)?)?;
        fs::rename(
            self.hour_path(&hour),
            self.dir.join(JOURNAL).join(KEPT).join(format!("{hour}.jsonl")),
        )
        .with_context(|| format!("Unable to keep the compacted hour {hour}"))?;
        drop(inner);
        self.delete_old_kept(now)?;
        Ok(true)
    }

    /// Deletes the kept hours older than KEEP_HOURS.
    fn delete_old_kept(&self, now: OffsetDateTime) -> anyhow::Result<()> {
        let oldest = hour_name(now - KEEP_HOURS)?;
        for entry in fs::read_dir(self.dir.join(JOURNAL).join(KEPT))? {
            let path = entry?.path();
            let hour = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_string();
            if path.extension().is_some_and(|extension| extension == "jsonl") && hour < oldest {
                fs::remove_file(&path).with_context(|| format!("Unable to delete the kept hour {hour}"))?;
            }
        }
        Ok(())
    }

    /// The hash key of every Sequence the store holds, sorted: those in the Sequences' files, each found from the first
    /// record in its directory, since a record carries its own keys, and those only in the Journal so far.
    pub fn hash_keys(&self) -> anyhow::Result<Vec<String>> {
        let inner = self.lock()?;
        let mut keys: std::collections::BTreeSet<String> =
            inner.pending.keys().map(|(hash_key, _)| hash_key.clone()).collect();
        for kind in sorted_entries(&self.dir)? {
            let kind_dir = self.dir.join(&kind);
            if kind == JOURNAL || !kind_dir.is_dir() {
                continue;
            }
            for split in sorted_entries(&kind_dir)? {
                for sequence in sorted_entries(&kind_dir.join(&split))? {
                    let sequence_dir = kind_dir.join(&split).join(&sequence);
                    if let Some(file) = first_file(&sequence_dir)? {
                        self.read_file(&file, &mut |line| {
                            keys.insert(line.record.hash_key().clone());
                            Ok(Flow::Stop)
                        })?;
                    }
                }
            }
        }
        Ok(keys.into_iter().collect())
    }

    /// The Domains whose stores are in root, a directory of Domains.
    pub fn domains(root: &Path) -> anyhow::Result<Vec<BruceId>> {
        let mut domains = Vec::new();
        for name in sorted_entries(root)? {
            if root.join(&name).join("format.json").exists()
                && let Ok(id) = BruceId::parse_str(&name)
            {
                domains.push(id);
            }
        }
        Ok(domains)
    }

    pub fn damaged(&self) -> anyhow::Result<usize> {
        Ok(self.lock()?.damaged.len())
    }

    fn lock(&self) -> anyhow::Result<std::sync::MutexGuard<'_, Inner>> {
        self.inner
            .lock()
            .map_err(|_| anyhow!("The store's lock was poisoned by a panic"))
    }

    /// The hours not yet compacted, oldest first.
    fn hours(&self) -> anyhow::Result<Vec<String>> {
        let mut hours = Vec::new();
        for entry in fs::read_dir(self.dir.join(JOURNAL))? {
            let path = entry?.path();
            if path.is_file()
                && path.extension().is_some_and(|extension| extension == "jsonl")
                && let Some(stem) = path.file_stem().and_then(|stem| stem.to_str())
            {
                hours.push(stem.to_string());
            }
        }
        hours.sort();
        Ok(hours)
    }

    fn hour_path(&self, hour: &str) -> PathBuf {
        self.dir.join(JOURNAL).join(format!("{hour}.jsonl"))
    }

    /// The directory of a hash key's Sequence: `<Kind>/<split>/<Sequence ID>`, the split chosen from the whole hash key.
    fn sequence_dir(&self, state: &State, hash_key: &str) -> anyhow::Result<PathBuf> {
        let mut parts = hash_key.split('/');
        let (Some(_domain), Some(kind), Some(sequence), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            bail!("{hash_key} is not a hash key, <Domain>/<Kind>/<Sequence>");
        };
        ensure!(
            !kind.is_empty() && kind.chars().all(|c| c.is_ascii_lowercase() || c == '.'),
            "{kind} is not a Kind"
        );
        let id = BruceId::parse_str(sequence).map_err(|error| anyhow!("{sequence} is not a Sequence ID: {error}"))?;
        let canonical = id.canonical();
        ensure!(canonical == sequence, "{sequence} is not in the Canonical form");
        Ok(self.dir.join(kind).join(state.split.name(hash_key)).join(canonical))
    }

    /// The file a record goes in: a day's, `yyyy/mm/dd.jsonl`, if its sort key starts with a date, or else `-.jsonl`.
    fn file_path(&self, state: &State, hash_key: &str, sort_key: &str) -> anyhow::Result<PathBuf> {
        let dir = self.sequence_dir(state, hash_key)?;
        Ok(match date_of(sort_key) {
            Some((year, month, day)) => dir.join(year).join(month).join(format!("{day}.jsonl")),
            None => dir.join("-.jsonl"),
        })
    }

    /// A Sequence's files which may hold sort keys in range: its undated file and the days the range can reach.
    fn sequence_files(&self, state: &State, hash_key: &str, range: &Range<&str>) -> anyhow::Result<Vec<PathBuf>> {
        let dir = self.sequence_dir(state, hash_key)?;
        let mut files = vec![dir.join("-.jsonl")];
        for year in sorted_entries(&dir)? {
            for month in sorted_entries(&dir.join(&year))? {
                for day in sorted_entries(&dir.join(&year).join(&month))? {
                    let Some(day) = day.strip_suffix(".jsonl") else {
                        continue;
                    };
                    let date = format!("{year}-{month}-{day}");
                    // The day's keys all start with its date, so they lie from the date to just after it.
                    let after = format!("{date}\u{10FFFF}");
                    if after.as_str() > range.start && date.as_str() < range.end {
                        files.push(dir.join(&year).join(&month).join(format!("{day}.jsonl")));
                    }
                }
            }
        }
        Ok(files)
    }

    /// Reads a file's lines, one at a time, skipping damaged ones with a warning, until visit says Stop.
    fn read_file(&self, path: &Path, visit: &mut dyn FnMut(Line) -> anyhow::Result<Flow>) -> anyhow::Result<()> {
        if !path.exists() && !restore(path) {
            return Ok(());
        }
        let reader = BufReader::new(File::open(path).with_context(|| format!("Unable to open {}", path.display()))?);
        for (number, text) in reader.lines().enumerate() {
            let text = text?;
            match Line::parse(&text) {
                Ok(line) => {
                    if visit(line)? == Flow::Stop {
                        break;
                    }
                }
                Err(error) => warn!("Line {} of {} is skipped: {error:#}", number + 1, path.display()),
            }
        }
        Ok(())
    }

    /// Reads a file's lines as their sort keys and text, skipping damaged ones, for compaction, which writes them back
    /// as they are.
    fn read_file_text(&self, path: &Path, visit: &mut dyn FnMut(String, String)) -> anyhow::Result<()> {
        self.read_file(path, &mut |line| {
            let sort_key = line.record.sort_key().clone();
            visit(sort_key, line.to_text()?);
            Ok(Flow::Continue)
        })
    }

    /// The line of a record not yet compacted.
    fn read_pending(&self, pending: &Pending) -> anyhow::Result<Line> {
        Line::parse(&self.read_pending_text(pending)?)
    }

    fn read_pending_text(&self, pending: &Pending) -> anyhow::Result<String> {
        let mut file = File::open(self.hour_path(&pending.hour))?;
        file.seek(SeekFrom::Start(pending.offset))?;
        let mut bytes = vec![0u8; pending.length];
        file.read_exact(&mut bytes)?;
        let text = String::from_utf8(bytes).map_err(|_| anyhow!("A line of the Journal is not UTF-8"))?;
        Line::parse(&text).with_context(|| format!("Record {} of the Journal's hour {}", pending.n, pending.hour))?;
        Ok(text)
    }
}

/// Notes a line which could not be read, warning of it.
fn note_damage(inner: &mut Inner, path: &Path, offset: u64, error: &anyhow::Error) {
    warn!("The line at {offset} of {} is skipped: {error:#}", path.display());
    inner.damaged.push(Damage {
        file: path.display().to_string(),
        offset,
        error: format!("{error:#}"),
    });
}

/// The Journal's hour a time is in, e.g. `2026-12-10T07`.
fn hour_name(time: OffsetDateTime) -> anyhow::Result<String> {
    let format = time::macros::format_description!("[year]-[month]-[day]T[hour]");
    time.format(&format).context("Unable to name the Journal's hour")
}

/// The year, month and day a sort key starts with, if it starts with a date, `yyyy-mm-dd`.
fn date_of(sort_key: &str) -> Option<(&str, &str, &str)> {
    let bytes = sort_key.as_bytes();
    let digits = |range: Range<usize>| bytes.get(range).is_some_and(|part| part.iter().all(u8::is_ascii_digit));
    (digits(0..4) && bytes.get(4) == Some(&b'-') && digits(5..7) && bytes.get(7) == Some(&b'-') && digits(8..10))
        .then(|| (&sort_key[0..4], &sort_key[5..7], &sort_key[8..10]))
}

/// The first file of a Sequence's directory holding records: its undated file, or else its first day's.
fn first_file(dir: &Path) -> anyhow::Result<Option<PathBuf>> {
    let undated = dir.join("-.jsonl");
    if undated.exists() {
        return Ok(Some(undated));
    }
    for year in sorted_entries(dir)? {
        for month in sorted_entries(&dir.join(&year))? {
            if let Some(day) = sorted_entries(&dir.join(&year).join(&month))?.into_iter().next() {
                return Ok(Some(dir.join(&year).join(&month).join(day)));
            }
        }
    }
    Ok(None)
}

/// The names in a directory, sorted, or none if it is not there.
fn sorted_entries(dir: &Path) -> anyhow::Result<Vec<String>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        if let Some(name) = entry?.file_name().to_str() {
            names.push(name.to_string());
        }
    }
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::founding::{Founding, FoundingIds, found};
    use crate::record::{Ed25519Signer, SUITE_1};
    use crate::scalars::Time;
    use bruce_graphql::bruce_id::BaseId;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicI64, Ordering};

    /// The split of `00000000000000000ZJ70000000/data/X`, worked out independently with zlib's CRC32.
    const PINNED_SPLIT: &str = "GS";

    /// A directory of its own for a test, removed when it is dropped.
    struct TestDir(PathBuf);

    impl TestDir {
        fn new(name: &str) -> TestDir {
            let dir = std::env::temp_dir().join(format!("bruce-db-storage-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            TestDir(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A clock a test sets, in seconds since the epoch.
    fn test_clock(start: &str) -> (Arc<AtomicI64>, Clock) {
        let seconds = Arc::new(AtomicI64::new(Time::parse(start).unwrap().instant().unix_timestamp()));
        let read = seconds.clone();
        (
            seconds,
            Box::new(move || OffsetDateTime::from_unix_timestamp(read.load(Ordering::Relaxed)).unwrap()),
        )
    }

    /// The ten records of a Founding.
    fn founded() -> (FoundingIds, Vec<StoredRecord>) {
        let BruceId::Base(first) = BruceId::from_literal("Z-J70-000-000") else {
            unreachable!()
        };
        let BruceId::Base(sub_block_first) = BruceId::from_literal("Z-J70-010-000") else {
            unreachable!()
        };
        let founding = Founding {
            name: None,
            block: "0000000000000000ZJ70000".to_string(),
            first,
            sub_block: "0000000000000000ZJ7001".to_string(),
            sub_block_first,
            since: None,
            founder_name: "Alice".to_string(),
            device_name: "Alice's laptop".to_string(),
            cipher_suite: SUITE_1,
            now: Time::parse("2026-12-11T10:00:00Z").unwrap(),
        };
        let ids = FoundingIds::new(first, sub_block_first).unwrap();
        let founder = Ed25519Signer::generate(ids.founder_key).unwrap();
        let node = Ed25519Signer::generate(ids.node_key).unwrap();
        (ids, found(&founding, &ids, &founder, &node).unwrap().records)
    }

    fn all(storage: &FileStorage, hash_key: &str) -> Vec<StoredRecord> {
        let mut records = Vec::new();
        storage
            .query(hash_key, "".."\u{10FFFF}", &mut |record| {
                records.push(record);
                Ok(Flow::Continue)
            })
            .unwrap();
        records
    }

    #[test]
    fn records_are_kept_across_reopening_and_compaction() {
        let root = TestDir::new("reopened");
        let (ids, records) = founded();
        let (seconds, clock) = test_clock("2026-12-11T10:00:00Z");
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
        for record in &records {
            assert_eq!(storage.put(record, None).unwrap(), Stored::New);
        }
        assert_eq!(
            storage.put(&records[0], None).unwrap(),
            Stored::Held,
            "the same Version again changes nothing"
        );
        let first = &records[0];
        assert_eq!(
            storage.get(first.hash_key(), first.sort_key()).unwrap().as_ref(),
            Some(first)
        );

        // Reopened, the hour not yet compacted is indexed again.
        drop(storage);
        let (_, clock) = test_clock("2026-12-11T10:30:00Z");
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
        assert_eq!(
            storage.get(first.hash_key(), first.sort_key()).unwrap().as_ref(),
            Some(first)
        );

        // Within the hour nothing is compacted; after it, the hour goes into the Sequences' files and is kept.
        assert!(!storage.compact().unwrap());
        drop(storage);
        seconds.fetch_add(3600, Ordering::Relaxed);
        let (_, clock) = test_clock("2026-12-11T11:05:00Z");
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
        assert!(storage.compact().unwrap());
        assert!(
            root.path()
                .join(ids.domain.canonical())
                .join("journal/kept/2026-12-11T10.jsonl")
                .exists()
        );
        for record in &records {
            assert_eq!(
                storage.get(record.hash_key(), record.sort_key()).unwrap().as_ref(),
                Some(record)
            );
        }
        let mut expected: Vec<String> = records.iter().map(|record| record.hash_key().clone()).collect();
        expected.sort();
        expected.dedup();
        assert_eq!(storage.hash_keys().unwrap(), expected);
        assert_eq!(FileStorage::domains(root.path()).unwrap(), vec![ids.domain]);
        // The Root SC's Memberships index holds the founder's and the Node's, in sort key order.
        let memberships = all(&storage, records[6].hash_key());
        assert_eq!(memberships.len(), 2);
        assert!(memberships[0].sort_key() < memberships[1].sort_key());
    }

    #[test]
    fn a_copy_with_more_notarisations_is_merged_and_a_different_version_refused() {
        let root = TestDir::new("merged");
        let (ids, records) = founded();
        let (_, clock) = test_clock("2026-12-11T10:00:00Z");
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
        let record = &records[0];
        let bare = record
            .to_builder()
            .with_metadata(
                record
                    .metadata()
                    .to_builder()
                    .with_notarisations(Vec::<crate::records::Notarisation>::new())
                    .build()
                    .unwrap(),
            )
            .build()
            .unwrap();
        assert_eq!(storage.put(&bare, None).unwrap(), Stored::New);
        assert_eq!(storage.put(record, Some("peer")).unwrap(), Stored::Merged);
        assert_eq!(
            storage.get(record.hash_key(), record.sort_key()).unwrap().as_ref(),
            Some(record)
        );

        let other = record
            .to_builder()
            .with_value(records[1].value().clone())
            .build()
            .unwrap();
        assert!(storage.put(&other, None).is_err());
    }

    #[test]
    fn a_damaged_line_of_the_journal_is_skipped_and_noted() {
        let root = TestDir::new("damaged");
        let (ids, records) = founded();
        let (_, clock) = test_clock("2026-12-11T10:00:00Z");
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
        storage.put(&records[0], None).unwrap();
        storage.put(&records[1], None).unwrap();
        drop(storage);

        let hour = root
            .path()
            .join(ids.domain.canonical())
            .join("journal/2026-12-11T10.jsonl");
        let text = fs::read_to_string(&hour).unwrap();
        let damaged = text.replacen("\"n\":1", "\"n\":7", 1);
        fs::write(&hour, damaged).unwrap();

        let (_, clock) = test_clock("2026-12-11T10:00:00Z");
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
        assert_eq!(storage.damaged().unwrap(), 1);
        assert!(
            storage
                .get(records[0].hash_key(), records[0].sort_key())
                .unwrap()
                .is_none()
        );
        assert!(
            storage
                .get(records[1].hash_key(), records[1].sort_key())
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn the_split_is_the_low_ten_bits_of_a_crc32_of_the_hash_key() {
        // Pinned, so that a change to the function, which would lose every store's files, cannot go unnoticed.
        // zlib.crc32(b"00000000000000000ZJ70000000/data/X") & 0x3FF, written in the alphabet.
        let split = Split::default_for_new();
        assert_eq!(split.name("00000000000000000ZJ70000000/data/X"), PINNED_SPLIT);
        assert!(
            Split {
                function: "SHA-256".to_string(),
                bits: 10
            }
            .check()
            .is_err()
        );
    }

    /// The cases which broke the split by an ID's characters (backends.md Appendix A.1) spread evenly: every
    /// directory used, and none holding much more than the average of about ten.
    #[test]
    fn hash_keys_of_every_shape_spread_evenly() {
        use crate::index::Index;
        let split = Split::default_for_new();
        let domain = BruceId::from_literal("Z-J70-000-000");
        let BruceId::Base(first) = BruceId::from_literal("Z-J70-100-000") else {
            unreachable!()
        };
        let id = |n: u128| BruceId::Base(BaseId::new(first.high(), first.low() + n).unwrap());
        let key = |kind: &str, sequence: BruceId| format!("{}/{kind}/{}", domain.canonical(), sequence.canonical());
        let memberships = |step: u128| -> Vec<String> {
            (0..10_000)
                .map(|i| {
                    key(
                        "security",
                        Index::SecurityContextMemberships.sequence(&id(i * step)).unwrap(),
                    )
                })
                .collect()
        };
        let type_1 = |step: u128| -> Vec<String> {
            (0..10_000)
                .map(|i| {
                    key(
                        "data",
                        BruceId::Suffixed {
                            base: first,
                            suffix: BaseId::from_u128(1 + i * step),
                        },
                    )
                })
                .collect()
        };
        let three_each: Vec<String> = (0..3_333)
            .flat_map(|i| {
                [
                    Index::PrincipalRecord,
                    Index::PrincipalMemberships,
                    Index::PrincipalDelegations,
                ]
                .map(|index| key("principal", index.sequence(&id(i)).unwrap()))
            })
            .collect();
        for (name, keys) in [
            ("Memberships, owners stepping by 1", memberships(1)),
            ("Memberships, owners stepping by 4", memberships(4)),
            ("Memberships, owners stepping by 32", memberships(32)),
            ("Memberships, owners stepping by 1,024", memberships(1024)),
            ("three indexes of each owner", three_each),
            ("Type 1 IDs stepping by 1", type_1(1)),
            ("Type 1 IDs stepping by 1,024", type_1(1024)),
        ] {
            let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            for key in &keys {
                *counts.entry(split.name(key)).or_default() += 1;
            }
            let most = counts.values().max().copied().unwrap_or_default();
            assert_eq!(counts.len(), 1024, "{name}: only {} directories used", counts.len());
            assert!(most <= 30, "{name}: {most} keys in one directory");
        }
    }

    #[test]
    fn a_dated_sort_key_goes_in_its_days_file() {
        assert_eq!(date_of("2026-12-04T09:15:30Z/1000"), Some(("2026", "12", "04")));
        assert_eq!(date_of("-"), None);
        assert_eq!(date_of("00000000000000000ZJ70000001"), None);
    }
}
