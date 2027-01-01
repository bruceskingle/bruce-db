//! The file backend for records as the new design stores them (backends.md Section 4): a Domain's directory holding a
//! Journal of an hour a file, indexed in memory until it is compacted, and each Sequence's records in files of their
//! own, one for its records with no date and one a day for those whose sort keys start with one.
//!
//! A record is an [`Item`]. Putting one already held changes nothing, unless it arrives with Notarisations the store
//! has not seen, which are added to it (backends.md Sections 3.3 and 4.5). Every line ends with a checksum; a damaged
//! line is skipped with a warning and noted, and the record is missing until a peer repairs it.
//!
//! The store keeps the Record Index (records.md Section 2.7, backends.md Section 3.4), from each Object's Version ID
//! to where its record is, as lines of their own under the Kind `id`, and leaves Observations and Exceptions out of it,
//! whose IDs give their places. A put checks for a duplicate in the one place the record could be, and where records
//! contend for one place, keeps the winner of the standard tie-break (records.md Section 6) and gives the loser back,
//! for the Node to report as a Domain Exception or drop, as the SC's policy says: the store itself signs nothing.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, anyhow, bail, ensure};
use bruce_graphql::bruce_id::BruceId;
use log::warn;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

use crate::files::{restore, write_atomically};
use crate::lines::{check, crc32, seal};
use crate::record::{index_text, read, tie_break};
use crate::records::{Descriptor, ExceptionKind, Item, Object, Record, SequenceType};

mod feed;
pub use feed::{Change, Cursor, Feed, Grown, HeldAside};

/// The version of this layout, in `format.json`: 3, the first of the new design, after the earlier design's 1 and 2.
pub const LAYOUT: u32 = 3;

/// The name of a file store's root, the directory of Domains, by convention (backends.md Section 4).
pub const ROOT: &str = "bruce-db";

/// How long compacted hours are kept for readers catching up (backends.md Section 4.2), three days as recommended.
pub const KEEP_HOURS: time::Duration = time::Duration::days(3);

/// The Journal's directory, and within it the compacted hours kept.
const JOURNAL: &str = "journal";

/// The directory of a store's Blobs (backends.md Section 5): each a file named by its ID, with its checksum beside it.
const BLOBS: &str = "blobs";
const KEPT: &str = "kept";

/// The Kind of the Record Index's hash keys, `<Domain ID>/id/<Base ID>` (backends.md Section 3.4).
const ID_KIND: &str = "id";

/// The file holding the Observation Sequences the store knows, whose IDs, as Base IDs, are Observations' only.
const OBSERVATION_SEQUENCES: &str = "observation-sequences.json";

/// How many records [`FileStorage::query`] reads at a time, so that a query holds no more than this in memory however
/// many records it visits (replication.md Section 2, principle 4).
const QUERY_PAGE: usize = 256;

/// What a put did.
// Each put returns one, so a variant holding a whole record costs nothing worth a box.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Stored {
    /// The record was not held, and is now.
    New,
    /// The record was held, and the copy given brought Notarisations it did not have, which were added.
    Merged,
    /// The record was held with every Notarisation the copy given has, so nothing changed.
    Held,
    /// The same submission signed again, by a randomised signature scheme, whose signature won the tie-break's last
    /// step and replaced the copy held (records.md Section 6.1): the same content, which does not contend.
    Resigned,
    /// The Version names the Version held at its place as a Predecessor, and took its place: the one held is dropped,
    /// as a Node MAY drop a Version a Version it holds names (records.md Section 6.2), and is given back.
    Superseded { dropped: Item },
    /// The Version held at its place names this one as a Predecessor, so this one is not stored.
    Stale,
    /// The Version re-encrypts the one held with its ID, naming its signing time (records.md Section 4.5), and
    /// replaced it.
    Reencrypted { replaced: Item },
    /// Records contend for one place: the winner of the standard tie-break is the one stored.
    Contended(Contest),
    /// An Object's Version with an Indexed ID under an Observation Sequence's ID, which names only Observations
    /// (records.md Section 2.2): not stored, for the Node to report as `VERSION_UNDER_OBSERVATION_SEQUENCE`.
    UnderObservationSequence,
    /// The record is an Observation Sequence's Descriptor, new to the store, and is now held, and the store already
    /// holds at least one Version with an ID under the Sequence's ID, admitted before the Descriptor arrived: for the
    /// Node to report as `VERSION_UNDER_OBSERVATION_SEQUENCE` (exceptions.md Section 6.1). The strays are still held,
    /// and are read a page at a time with [`FileStorage::versions_under`] when the Exception is resolved, not gathered
    /// here, since there may be any number of them. Given in place of what the put would otherwise give, which can only
    /// be that the Descriptor is held.
    Strays,
}

/// Two records which contend for one place, and the one the standard tie-break chose: the store keeps the winner and
/// gives the loser back, for the Node to carry whole in a Domain Exception's report, or drop where the SC's policy is
/// Settle and the records are an Observation's from different Keys (records.md Section 6.4).
#[derive(Debug, Clone, PartialEq)]
pub struct Contest {
    /// What the contention is: `DUPLICATE_ID`, `HEADS` or `OBSERVATION_RECORDS`.
    pub kind: ExceptionKind,
    /// Whether the record given won, and so is now the one stored.
    pub given_won: bool,
    pub winner: Item,
    pub loser: Item,
}

/// Whether a visitor of a query wants more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Stop,
}

/// The checksum kept beside a Blob's bytes.
#[derive(Debug, Serialize, Deserialize)]
struct BlobSum {
    sha256: [u8; 32],
    length: u64,
}

/// A line of the Journal or of a Sequence's file: the Journal's number for it, when this store wrote it, the peer the
/// record came from, if it did, and what it holds. The checksum is added after, as the line's last field.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Line {
    n: u64,
    t: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    /// For a line of a batch: the Journal's number of the batch's first line, which its commit line names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    batch: Option<u64>,
    #[serde(flatten)]
    body: Body,
}

/// What a line holds: a record, a Record Index entry, the mark that what was at a key is gone, which compaction
/// removes with what it marks, or the commit of a batch, without which a batch's lines count for nothing.
// One is held at a time, as a line is read or written, so its records need no box.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Body {
    Record(StoredRecord),
    Entry(Entry),
    Gone(Gone),
    Commit(Commit),
}

/// A record, with the Versions of its Object it superseded.
pub type Superseding = (Item, Vec<BruceId>);

/// A record as a line holds it: the record, and the Versions of its Object it superseded which the store dropped, or
/// which the store it came from had, as a Full Copy gives them (records.md Section 6.2). The list is the store's own:
/// it is written beside the record's fields, not in them, and is not part of the record a reader is given, except by a
/// Full Copy or the feed.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoredRecord {
    #[serde(flatten)]
    pub(crate) record: Item,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) supersedes: Vec<BruceId>,
}

impl StoredRecord {
    /// The line's body for a record and the Versions it superseded.
    fn body(record: Item, supersedes: Vec<BruceId>) -> Body {
        Body::Record(StoredRecord { record, supersedes })
    }
}

/// The commit of a batch (see [`FileStorage::put_batch`]): the Journal's number of its first line. A batch's lines are
/// indexed only once their commit is read, so that a batch cut short by a crash is as if it had never been put.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Commit {
    first: u64,
}

/// The keys of a line which is at no key, a batch's commit.
static NO_KEY: String = String::new();

impl Body {
    /// The hash key and sort key it is at.
    fn keys(&self) -> (&String, &String) {
        match self {
            Body::Record(stored) => (stored.record.hash_key(), stored.record.sort_key()),
            Body::Entry(entry) => (&entry.hash_key, &entry.sort_key),
            Body::Gone(gone) => (&gone.hash_key, &gone.sort_key),
            Body::Commit(_) => (&NO_KEY, &NO_KEY),
        }
    }

    fn into_record(self) -> Option<Item> {
        self.into_stored().map(|stored| stored.record)
    }

    fn into_stored(self) -> Option<StoredRecord> {
        match self {
            Body::Record(stored) => Some(stored),
            _ => None,
        }
    }
}

/// A Record Index entry (backends.md Section 3.4): at hash key `<Domain ID>/id/<Base ID>` and sort key the Version ID,
/// followed by the signing Key's ID for a compound Object's first Versions, which share their ID; it says where the
/// record is. Each Node keeps its own, so it is the store's, never exchanged or signed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    hash_key: String,
    sort_key: String,
    record_hash_key: String,
    record_sort_key: String,
}

/// The mark that what was at a key, a dropped record or its entry, is gone.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Gone {
    hash_key: String,
    sort_key: String,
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
    /// The Observation Sequences the store knows, from their Descriptors, by ID (records.md Section 2.7): few, so held
    /// in memory, and kept in their own file.
    observation_sequences: BTreeSet<BruceId>,
    /// The batch being put, if one is.
    batch: Option<Batch>,
}

/// A batch being put: what undoes it, should any of it fail.
struct Batch {
    /// The Journal's number of its first line.
    first: u64,
    /// The hour it is written in, whatever the clock says meanwhile, and the length of that hour's file before it.
    hour: String,
    length: u64,
    /// Each key its lines were indexed at, with what was indexed there before, in the order written.
    undo: Vec<Undo>,
    /// The Observation Sequences known before it.
    observation_sequences: BTreeSet<BruceId>,
}

/// A line's keys and where it is.
type Indexed = ((String, String), Pending);

/// A key a batch's line was indexed at, and what was indexed there before.
type Undo = ((String, String), Option<Pending>);

/// Why a batch was not put: the record at this position would not have been stored, as this says.
#[derive(Debug, Clone, PartialEq)]
pub struct NotStored {
    pub position: usize,
    pub stored: Stored,
}

/// The clock a store reads, for the time each record is stored and the Journal's hours: the system's, or a test's.
pub type Clock = Box<dyn Fn() -> OffsetDateTime + Send + Sync>;

/// A Domain's records in files.
pub struct FileStorage {
    /// The Domain whose store it is, which its Record Index's hash keys name.
    domain: BruceId,
    /// The Domain's directory, `<root>/<Domain ID>`.
    dir: PathBuf,
    /// The time each record is stored, and so the Journal's hours.
    clock: Clock,
    sync_each_put: std::sync::atomic::AtomicBool,
    inner: Mutex<Inner>,
    /// Raised each time the Journal grows, for readers' requests held until there is something to serve.
    grown: feed::Grown,
}

impl FileStorage {
    /// Opens the store of the Domain in root, a directory of Domains, making it if it is not there, with the
    /// system's clock.
    pub fn open(root: &Path, domain: &BruceId) -> anyhow::Result<FileStorage> {
        FileStorage::open_with_clock(root, domain, Box::new(OffsetDateTime::now_utc))
    }

    /// The store's clock's time: the time a Node gives what it writes now.
    pub fn now(&self) -> anyhow::Result<crate::scalars::Time> {
        crate::scalars::Time::new((self.clock)()).ok_or_else(|| anyhow!("The store's clock is not in UTC"))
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
        let sequences_path = dir.join(OBSERVATION_SEQUENCES);
        let observation_sequences = if sequences_path.exists() || restore(&sequences_path) {
            serde_json::from_slice(&fs::read(&sequences_path)?)
                .with_context(|| format!("{} is not a list of Sequence IDs", sequences_path.display()))?
        } else {
            BTreeSet::new()
        };
        let storage = FileStorage {
            domain: *domain,
            dir,
            clock,
            sync_each_put: std::sync::atomic::AtomicBool::new(true),
            grown: feed::Grown::default(),
            inner: Mutex::new(Inner {
                state,
                pending: BTreeMap::new(),
                hour: None,
                damaged: Vec::new(),
                observation_sequences,
                batch: None,
            }),
        };
        storage.index_journal()?;
        Ok(storage)
    }

    /// Indexes the hours not yet compacted, and moves the Journal's next number past every number in them.
    fn index_journal(&self) -> anyhow::Result<()> {
        let mut inner = self.lock()?;
        // A batch's lines, by its first number, until its commit is read; those of a batch never committed are left.
        let mut batches: BTreeMap<u64, Vec<Indexed>> = BTreeMap::new();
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
                        if let Body::Commit(commit) = &line.body {
                            for (keys, pending) in batches.remove(&commit.first).unwrap_or_default() {
                                inner.pending.insert(keys, pending);
                            }
                        } else {
                            let (hash_key, sort_key) = line.body.keys();
                            let keys = (hash_key.clone(), sort_key.clone());
                            let pending = Pending {
                                hour: hour.clone(),
                                offset,
                                length: line_text.len(),
                                n: line.n,
                            };
                            match line.batch {
                                Some(first) => batches.entry(first).or_default().push((keys, pending)),
                                None => {
                                    inner.pending.insert(keys, pending);
                                }
                            }
                        }
                    }
                    Err(error) => note_damage(&mut inner, &path, offset, &error),
                }
                offset += read as u64;
            }
        }
        for (first, lines) in batches {
            warn!(
                "A batch of {} lines from the Journal's number {first} was never committed, and is left out",
                lines.len()
            );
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

    /// Stores a record, given with the peer it came from, if it did, checking first for a duplicate in the one place
    /// the record could be (records.md Section 2.7): the Record Index for an Object's Version, the place its ID gives
    /// for an Observation or an Exception. A copy of a record held adds only the Notarisations it brings which the
    /// store has not (backends.md Section 4.5); records which contend for one place are settled by the standard
    /// tie-break, and the loser given back (see [`Stored`]).
    pub fn put(&self, record: &Item, from: Option<&str>) -> anyhow::Result<Stored> {
        self.put_superseding(record, &[], from)
    }

    /// Stores a record as [`Self::put`] does, given with the IDs of the Versions of its Object which the store it came
    /// from had dropped as superseded by it, as a Full Copy gives them (replication.md Section 5.2): a Version held at
    /// its place which is among them is superseded by it, as if it were named as a Predecessor.
    pub fn put_superseding(&self, record: &Item, supersedes: &[BruceId], from: Option<&str>) -> anyhow::Result<Stored> {
        ensure!(
            record.hash_key().split('/').count() == 3,
            "{} is not a hash key, <Domain>/<Kind>/<Sequence>",
            record.hash_key()
        );
        ensure!(!record.sort_key().is_empty(), "A record's sort key is empty");
        let submission: Record = read(record.value().submission())?;
        ensure!(
            submission.id() == record.value().id(),
            "The record's ID is not its submission's"
        );
        let mut inner = self.lock()?;
        self.put_locked(&mut inner, record, &submission, supersedes, from)
    }

    /// The Versions of its Object which the Version given superseded, kept beside it at its place: those the store
    /// dropped for it, and those they had superseded.
    pub fn superseded(&self, record: &Item) -> anyhow::Result<Vec<BruceId>> {
        let inner = self.lock()?;
        self.supersedes_locked(&inner, record)
    }

    fn supersedes_locked(&self, inner: &Inner, record: &Item) -> anyhow::Result<Vec<BruceId>> {
        Ok(match self.body_locked(inner, record.hash_key(), record.sort_key())? {
            Some(Body::Record(stored)) if stored.record.value().id() == record.value().id() => stored.supersedes,
            _ => Vec::new(),
        })
    }

    fn put_locked(
        &self,
        inner: &mut Inner,
        record: &Item,
        submission: &Record,
        supersedes: &[BruceId],
        from: Option<&str>,
    ) -> anyhow::Result<Stored> {
        match submission {
            Record::Object(object) => {
                let stored = self.put_version(inner, record, object, supersedes, from)?;
                self.note_descriptor(inner, record, object, stored)
            }
            Record::Observation(_) => self.put_at_place(inner, record, ExceptionKind::ObservationRecords, from),
            // An Exception's sort key holds its signing Key and time, so two at one key are a duplicate.
            Record::Exception(_) => self.put_at_place(inner, record, ExceptionKind::DuplicateId, from),
        }
    }

    /// Stores records admitted together, as one: a record and the IndexEntries which list it (perimeters.md Section
    /// 6.1). Either every record is stored or none is: if one would not be, as a Version which loses a contention or
    /// is stale is not, nothing is, and this says which and why; if the store fails part way, what was written is
    /// undone, in the Journal and in memory. A batch's lines are tagged with its first number and followed by a
    /// commit, and a store reopened after a crash which cut a batch short indexes none of it.
    pub fn put_batch(&self, records: &[Item]) -> anyhow::Result<Result<Vec<Stored>, NotStored>> {
        let mut submissions = Vec::with_capacity(records.len());
        for record in records {
            ensure!(
                record.hash_key().split('/').count() == 3,
                "{} is not a hash key, <Domain>/<Kind>/<Sequence>",
                record.hash_key()
            );
            ensure!(!record.sort_key().is_empty(), "A record's sort key is empty");
            let submission: Record = read(record.value().submission())?;
            ensure!(
                submission.id() == record.value().id(),
                "The record's ID is not its submission's"
            );
            submissions.push(submission);
        }
        let mut inner = self.lock()?;
        let hour = self.open_hour(&mut inner)?;
        let length = match &inner.hour {
            Some((_, file)) => file.metadata()?.len(),
            None => 0,
        };
        inner.batch = Some(Batch {
            first: inner.state.next,
            hour,
            length,
            undo: Vec::new(),
            observation_sequences: inner.observation_sequences.clone(),
        });
        let mut outcomes = Vec::with_capacity(records.len());
        for (position, (record, submission)) in records.iter().zip(&submissions).enumerate() {
            let stored = match self.put_locked(&mut inner, record, submission, &[], None) {
                Ok(stored) => stored,
                Err(error) => {
                    self.undo_batch(&mut inner)?;
                    return Err(error);
                }
            };
            let kept = match &stored {
                Stored::Stale | Stored::UnderObservationSequence => false,
                Stored::Contended(contest) => contest.given_won,
                _ => true,
            };
            if !kept {
                self.undo_batch(&mut inner)?;
                return Ok(Err(NotStored { position, stored }));
            }
            outcomes.push(stored);
        }
        if let Err(error) = self.commit_batch(&mut inner) {
            self.undo_batch(&mut inner)?;
            return Err(error);
        }
        Ok(Ok(outcomes))
    }

    /// Writes a batch's commit line, and syncs it, so that the batch is put.
    fn commit_batch(&self, inner: &mut Inner) -> anyhow::Result<()> {
        let Some(batch) = &inner.batch else {
            bail!("No batch is being put");
        };
        let first = batch.first;
        let n = inner.state.next;
        let text = Line {
            n,
            t: crate::scalars::Time::new((self.clock)())
                .ok_or_else(|| anyhow!("The store's clock is not in UTC"))?
                .to_string(),
            from: None,
            batch: None,
            body: Body::Commit(Commit { first }),
        }
        .to_text()?;
        let Some((_, file)) = inner.hour.as_mut() else {
            bail!("The Journal's hour is not open");
        };
        file.seek(SeekFrom::End(0))?;
        file.write_all(text.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_data()?;
        inner.state.next = n + 1;
        inner.batch = None;
        self.grown.raise();
        Ok(())
    }

    /// Undoes a batch: cuts its lines from the Journal's hour, puts back what its lines had replaced in the index, and
    /// forgets the Observation Sequences it taught the store.
    fn undo_batch(&self, inner: &mut Inner) -> anyhow::Result<()> {
        let Some(batch) = inner.batch.take() else {
            return Ok(());
        };
        if let Some((open, file)) = inner.hour.as_mut()
            && *open == batch.hour
        {
            file.set_len(batch.length)?;
        }
        for (keys, before) in batch.undo.into_iter().rev() {
            match before {
                Some(pending) => {
                    inner.pending.insert(keys, pending);
                }
                None => {
                    inner.pending.remove(&keys);
                }
            }
        }
        inner.state.next = batch.first;
        if inner.observation_sequences != batch.observation_sequences {
            inner.observation_sequences = batch.observation_sequences;
            write_atomically(
                &self.dir.join(OBSERVATION_SEQUENCES),
                &serde_json::to_vec(&inner.observation_sequences)?,
            )?;
        }
        Ok(())
    }

    /// Puts an Observation or an Exception, at the place its ID gives: the duplicate check is the read of that place.
    /// Records from different Keys or times are `contention`; from one Key at one time, a duplicate.
    fn put_at_place(
        &self,
        inner: &mut Inner,
        record: &Item,
        contention: ExceptionKind,
        from: Option<&str>,
    ) -> anyhow::Result<Stored> {
        let Some(held) = self.get_locked(inner, record.hash_key(), record.sort_key())? else {
            self.append(inner, StoredRecord::body(record.clone(), Vec::new()), from)?;
            return Ok(Stored::New);
        };
        if let Some(same) = self.same_submission(inner, &held, record, from)? {
            return Ok(same);
        }
        let one_signer = held.value().signature().key() == record.value().signature().key()
            && signed_at(&held)?.instant() == signed_at(record)?.instant();
        let kind = if one_signer {
            ExceptionKind::DuplicateId
        } else {
            contention
        };
        let contest = contest(kind, record, held)?;
        if contest.given_won {
            self.append(inner, StoredRecord::body(record.clone(), Vec::new()), from)?;
        }
        Ok(Stored::Contended(contest))
    }

    /// What a put of a record with the same submission as the one held does, or `None` if the submissions differ: a
    /// copy of the record merges its Notarisations; a second signature of it keeps the tie-break's winner.
    fn same_submission(
        &self,
        inner: &mut Inner,
        held: &Item,
        record: &Item,
        from: Option<&str>,
    ) -> anyhow::Result<Option<Stored>> {
        if held.value().submission() != record.value().submission() {
            return Ok(None);
        }
        if held.value() == record.value() {
            return Ok(Some(self.merge(inner, held, record, from)?));
        }
        if tie_break(record, held)? == Ordering::Greater {
            let supersedes = self.supersedes_locked(inner, held)?;
            self.replace(inner, held, record, supersedes, from)?;
            return Ok(Some(Stored::Resigned));
        }
        Ok(Some(Stored::Held))
    }

    /// Adds to the record held the Notarisations the copy given brings which it has not.
    fn merge(&self, inner: &mut Inner, held: &Item, record: &Item, from: Option<&str>) -> anyhow::Result<Stored> {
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
        let supersedes = self.supersedes_locked(inner, held)?;
        self.append(
            inner,
            StoredRecord::body(held.to_builder().with_metadata(metadata).build()?, supersedes),
            from,
        )?;
        Ok(Stored::Merged)
    }

    /// Puts an Object's Version: the duplicate check is its Record Index entry, written with it. A Version at a place
    /// which holds another of the same Object, as an index's entry key does, supersedes it, is superseded by it, or
    /// is one of several heads (records.md Section 6.2): it supersedes it if it names it as a Predecessor or is given
    /// as having superseded it, and is superseded if the one held names it or superseded it.
    fn put_version(
        &self,
        inner: &mut Inner,
        record: &Item,
        object: &crate::records::Object,
        supersedes: &[BruceId],
        from: Option<&str>,
    ) -> anyhow::Result<Stored> {
        let id = *record.value().id();
        // Only an Indexed ID is under a Base ID: a Type 0 ID is the Base ID itself, as a Descriptor's is. A stray from
        // a peer was admitted where the Descriptor had not yet arrived, and is held as the peer holds it.
        if from.is_none()
            && let (Some(base), Some(_)) = (id.base_id(), id.index())
            && inner.observation_sequences.contains(&BruceId::new_base(base))
        {
            return Ok(Stored::UnderObservationSequence);
        }
        let key = *record.value().signature().key();
        let entry = self.entry_locked(inner, &id, &key)?;
        let at_place = self.get_locked(inner, record.hash_key(), record.sort_key())?;
        // The record held with this ID: where the Record Index says, or, in a store written before it, at the place.
        let held = match &entry {
            Some(entry) => self
                .get_locked(inner, &entry.record_hash_key, &entry.record_sort_key)?
                .filter(|held| held.value().id() == &id),
            None => at_place.clone().filter(|held| {
                held.value().id() == &id && (id.id_type() != 8 || *held.value().signature().key() == key)
            }),
        };
        if let Some(held) = held {
            if let Some(same) = self.same_submission(inner, &held, record, from)? {
                return Ok(same);
            }
            if let Some(reencrypts) = object.reencrypts()
                && reencrypts.instant() == signed_at(&held)?.instant()
            {
                let kept = self.supersedes_locked(inner, &held)?;
                self.replace(inner, &held, record, kept, from)?;
                return Ok(Stored::Reencrypted { replaced: held });
            }
            let contest = contest(ExceptionKind::DuplicateId, record, held)?;
            if contest.given_won {
                self.replace(inner, &contest.loser, record, supersedes.to_vec(), from)?;
            }
            return Ok(Stored::Contended(contest));
        }
        let Some(other) = at_place else {
            self.append(inner, StoredRecord::body(record.clone(), supersedes.to_vec()), from)?;
            self.append(inner, Body::Entry(self.entry_for(record)?), from)?;
            return Ok(Stored::New);
        };
        let Record::Object(other_object) = read::<Record>(other.value().submission())? else {
            bail!(
                "The place {} {} holds a record which is not an Object's Version",
                record.hash_key(),
                record.sort_key()
            );
        };
        let other_id = other.value().id();
        let other_supersedes = self.supersedes_locked(inner, &other)?;
        if object.predecessors().contains(other_id) || supersedes.contains(other_id) {
            let mut all = supersedes.to_vec();
            for dropped in other_supersedes.iter().chain(std::iter::once(other_id)) {
                if !all.contains(dropped) {
                    all.push(*dropped);
                }
            }
            self.replace(inner, &other, record, all, from)?;
            return Ok(Stored::Superseded { dropped: other });
        }
        if other_object.predecessors().contains(&id) || other_supersedes.contains(&id) {
            return Ok(Stored::Stale);
        }
        ensure!(
            other_object.object_id() == object.object_id(),
            "A Version of another Object, {}, is held at {} {}",
            other_object.object_id(),
            record.hash_key(),
            record.sort_key()
        );
        let contest = contest(ExceptionKind::Heads, record, other)?;
        if contest.given_won {
            self.replace(inner, &contest.loser, record, supersedes.to_vec(), from)?;
        }
        Ok(Stored::Contended(contest))
    }

    /// Stores an Object's Version, or an Observation's or an Exception's record, in place of the one held, moving its
    /// Record Index entry to it, with the Versions it supersedes: the one held is gone from its place, and from the
    /// Record Index, unless the new one takes them over.
    fn replace(
        &self,
        inner: &mut Inner,
        held: &Item,
        record: &Item,
        supersedes: Vec<BruceId>,
        from: Option<&str>,
    ) -> anyhow::Result<()> {
        let indexed = matches!(read::<Record>(record.value().submission())?, Record::Object(_));
        if (held.hash_key(), held.sort_key()) != (record.hash_key(), record.sort_key()) {
            self.append(inner, gone(held.hash_key(), held.sort_key()), from)?;
        }
        self.append(inner, StoredRecord::body(record.clone(), supersedes), from)?;
        if indexed {
            let held_entry = self.entry_for(held)?;
            let entry = self.entry_for(record)?;
            if (held_entry.hash_key.as_str(), held_entry.sort_key.as_str())
                != (entry.hash_key.as_str(), entry.sort_key.as_str())
            {
                self.append(inner, gone(&held_entry.hash_key, &held_entry.sort_key), from)?;
            }
            self.append(inner, Body::Entry(entry), from)?;
        }
        Ok(())
    }

    /// The Record Index's hash key and sort key for a Version ID signed by a Key: `<Domain ID>/id/<Base ID>`, the Base
    /// ID the ID's own, or the ID itself for a Simple ID, and the ID, followed by the Key for a Compound ID.
    fn entry_keys(&self, id: &BruceId, key: &BruceId) -> (String, String) {
        let base = id.base_id().map(BruceId::new_base).unwrap_or(*id);
        let hash_key = crate::record::hash_key(&self.domain, ID_KIND, &base);
        let sort_key = if id.id_type() == 8 {
            format!("{}/{}", id.canonical(), key.canonical())
        } else {
            id.canonical()
        };
        (hash_key, sort_key)
    }

    /// The Record Index entry for a stored Version.
    fn entry_for(&self, record: &Item) -> anyhow::Result<Entry> {
        let (hash_key, sort_key) = self.entry_keys(record.value().id(), record.value().signature().key());
        Ok(Entry {
            hash_key,
            sort_key,
            record_hash_key: record.hash_key().clone(),
            record_sort_key: record.sort_key().clone(),
        })
    }

    /// The Record Index entry for a Version ID signed by a Key, if there is one.
    fn entry_locked(&self, inner: &Inner, id: &BruceId, key: &BruceId) -> anyhow::Result<Option<Entry>> {
        let (hash_key, sort_key) = self.entry_keys(id, key);
        Ok(match self.body_locked(inner, &hash_key, &sort_key)? {
            Some(Body::Entry(entry)) => Some(entry),
            _ => None,
        })
    }

    /// Appends a line to the hour's Journal file, and indexes it.
    fn append(&self, inner: &mut Inner, body: Body, from: Option<&str>) -> anyhow::Result<()> {
        let now = (self.clock)();
        let hour = self.open_hour(inner)?;
        let n = inner.state.next;
        let (hash_key, sort_key) = body.keys();
        let keys = (hash_key.clone(), sort_key.clone());
        let text = Line {
            n,
            t: crate::scalars::Time::new(now)
                .ok_or_else(|| anyhow!("The store's clock is not in UTC"))?
                .to_string(),
            from: from.map(str::to_string),
            batch: inner.batch.as_ref().map(|batch| batch.first),
            body,
        }
        .to_text()?;
        let batched = inner.batch.is_some();
        let Some((_, file)) = inner.hour.as_mut() else {
            bail!("The Journal's hour is not open");
        };
        let offset = file.seek(SeekFrom::End(0))?;
        file.write_all(text.as_bytes())?;
        file.write_all(b"\n")?;
        // A batch is synced once, with its commit.
        if !batched && self.sync_each_put.load(std::sync::atomic::Ordering::Relaxed) {
            file.sync_data()?;
        }
        inner.state.next = n + 1;
        // A batch's lines are served once it commits, which raises it then.
        if !batched {
            self.grown.raise();
        }
        let before = inner.pending.insert(
            keys.clone(),
            Pending {
                hour,
                offset,
                length: text.len(),
                n,
            },
        );
        if let Some(batch) = inner.batch.as_mut() {
            batch.undo.push((keys, before));
        }
        Ok(())
    }

    /// Opens the Journal's hour to append to, and names it: the clock's, or, while a batch is being put, the batch's,
    /// so that a batch is in one file.
    fn open_hour(&self, inner: &mut Inner) -> anyhow::Result<String> {
        let hour = match &inner.batch {
            Some(batch) => batch.hour.clone(),
            None => hour_name((self.clock)())?,
        };
        if inner.hour.as_ref().is_none_or(|(open, _)| *open != hour) {
            let file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.hour_path(&hour))
                .with_context(|| format!("Unable to open the Journal's hour {hour}"))?;
            inner.hour = Some((hour.clone(), file));
        }
        Ok(hour)
    }

    /// The signal raised each time the Journal grows, on which a Node holds a reader's request for changes until there
    /// is something to serve it (replication.md Section 3.5).
    pub fn grown(&self) -> &feed::Grown {
        &self.grown
    }

    /// The Domain whose store this is.
    pub fn domain(&self) -> &BruceId {
        &self.domain
    }

    /// Keeps a Blob's bytes under its ID, allocated by the writer as any ID is (records.md Section 2.4), with the
    /// SHA-256 of its bytes beside them, and gives that digest, which an Attestation's attachment binds. A Blob is
    /// never changed: putting the same bytes again changes nothing, and other bytes under the same ID are refused.
    pub fn put_blob(&self, id: &BruceId, bytes: &[u8]) -> anyhow::Result<[u8; 32]> {
        let inner = self.lock()?;
        let digest: [u8; 32] = Sha256::digest(bytes).into();
        let (path, sum_path) = self.blob_paths(&inner, id);
        if let Some(held) = self.blob_sum(&sum_path)? {
            ensure!(held.sha256 == digest, "The Blob {id} is held with other bytes");
            return Ok(digest);
        }
        let dir = path.parent().context("A Blob's path has a directory")?;
        fs::create_dir_all(dir).with_context(|| format!("Unable to make {}", dir.display()))?;
        write_atomically(&path, bytes)?;
        let sum = BlobSum {
            sha256: digest,
            length: bytes.len() as u64,
        };
        // The checksum is written last, so that a Blob is held only once both are.
        write_atomically(&sum_path, &serde_json::to_vec(&sum)?)?;
        Ok(digest)
    }

    /// A Blob's bytes, if the store holds it, checked against the checksum kept beside them.
    pub fn get_blob(&self, id: &BruceId) -> anyhow::Result<Option<Vec<u8>>> {
        let inner = self.lock()?;
        let (path, sum_path) = self.blob_paths(&inner, id);
        let Some(sum) = self.blob_sum(&sum_path)? else {
            return Ok(None);
        };
        let bytes = fs::read(&path).with_context(|| format!("Unable to read the Blob {id}"))?;
        ensure!(
            bytes.len() as u64 == sum.length && <[u8; 32]>::from(Sha256::digest(&bytes)) == sum.sha256,
            "The Blob {id} does not match its checksum"
        );
        Ok(Some(bytes))
    }

    /// A Blob's file and its checksum's: `blobs/<split>/<ID>`, split as a Sequence's directory is, by a CRC32 of the
    /// ID.
    fn blob_paths(&self, inner: &Inner, id: &BruceId) -> (PathBuf, PathBuf) {
        let canonical = id.canonical();
        let dir = self.dir.join(BLOBS).join(inner.state.split.name(&canonical));
        (dir.join(&canonical), dir.join(format!("{canonical}.json")))
    }

    fn blob_sum(&self, path: &Path) -> anyhow::Result<Option<BlobSum>> {
        if !path.exists() {
            return Ok(None);
        }
        let text = fs::read(path).with_context(|| format!("Unable to read {}", path.display()))?;
        Ok(Some(serde_json::from_slice(&text).with_context(|| {
            format!("{} is not a Blob's checksum", path.display())
        })?))
    }

    /// The record at a hash key and sort key, if there is one.
    pub fn get(&self, hash_key: &str, sort_key: &str) -> anyhow::Result<Option<Item>> {
        let inner = self.lock()?;
        self.get_locked(&inner, hash_key, sort_key)
    }

    fn get_locked(&self, inner: &Inner, hash_key: &str, sort_key: &str) -> anyhow::Result<Option<Item>> {
        Ok(self.body_locked(inner, hash_key, sort_key)?.and_then(Body::into_record))
    }

    /// What is at a hash key and sort key: the Journal's latest line for it, or else the line in its file.
    fn body_locked(&self, inner: &Inner, hash_key: &str, sort_key: &str) -> anyhow::Result<Option<Body>> {
        if let Some(pending) = inner.pending.get(&(hash_key.to_string(), sort_key.to_string())) {
            return Ok(Some(self.read_pending(pending)?.body));
        }
        let path = self.file_path(&inner.state, hash_key, sort_key)?;
        let mut found = None;
        self.read_file(&path, &mut |line| {
            if line.body.keys().1 == sort_key {
                found = Some(line.body);
                return Ok(Flow::Stop);
            }
            Ok(Flow::Continue)
        })?;
        Ok(found)
    }

    /// The records of a hash key with sort keys in range, in sort key order, one at a time, until visit says Stop,
    /// read a page at a time with [`Self::query_page`]. The store is not locked while a page is visited, so a record
    /// put meanwhile is visited if its sort key is after the page's.
    pub fn query(
        &self,
        hash_key: &str,
        range: Range<&str>,
        visit: &mut dyn FnMut(Item) -> anyhow::Result<Flow>,
    ) -> anyhow::Result<()> {
        let mut after = None;
        loop {
            let (page, next) = self.query_page(hash_key, range.clone(), after.as_deref(), QUERY_PAGE)?;
            for record in page {
                if visit(record)? == Flow::Stop {
                    return Ok(());
                }
            }
            let Some(next) = next else {
                return Ok(());
            };
            after = Some(next);
        }
    }

    /// A page of the records of a hash key with sort keys in range, in sort key order, after the cursor given, and the
    /// cursor for the next page if there may be more: any Sequence, an Observation Sequence among them. Only a page is
    /// held in memory, however many records there are, though the file backend reads through the Sequence's file to
    /// find it, as its lines are not in sort key order on disk.
    pub fn query_page(
        &self,
        hash_key: &str,
        range: Range<&str>,
        after: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<(Vec<Item>, Option<String>)> {
        let inner = self.lock()?;
        let (page, next) = self.page_locked(&inner, hash_key, range, after, limit)?;
        Ok((page.into_values().filter_map(Body::into_record).collect(), next))
    }

    /// A page of a hash key's records as [`Self::query_page`] gives it, each with the Versions it superseded, kept
    /// beside it (see [`Self::superseded`]), which a Full Copy serves with it.
    pub fn query_page_superseding(
        &self,
        hash_key: &str,
        range: Range<&str>,
        after: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<(Vec<Superseding>, Option<String>)> {
        let inner = self.lock()?;
        let (page, next) = self.page_locked(&inner, hash_key, range, after, limit)?;
        Ok((
            page.into_values()
                .filter_map(Body::into_stored)
                .map(|stored| (stored.record, stored.supersedes))
                .collect(),
            next,
        ))
    }

    /// A page of what is at a hash key, after the cursor given, and the cursor for the next page if it was full.
    fn page_locked(
        &self,
        inner: &Inner,
        hash_key: &str,
        range: Range<&str>,
        after: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<(BTreeMap<String, Body>, Option<String>)> {
        ensure!(limit > 0, "A page holds at least one record");
        // `\0` sorts before every other character, so the key after the cursor is the cursor followed by it.
        let start = match after {
            Some(after) if after >= range.start => format!("{after}\0"),
            _ => range.start.to_string(),
        };
        let page = self.scan_page_locked(inner, hash_key, &(start.as_str()..range.end), limit)?;
        let next = if page.len() == limit {
            page.keys().next_back().cloned()
        } else {
            None
        };
        Ok((page, next))
    }

    /// What is at a hash key with sort keys in range, by sort key: its files' lines, with the Journal's over them, and
    /// without what the Journal marks gone.
    fn scan_locked(
        &self,
        inner: &Inner,
        hash_key: &str,
        range: &Range<&str>,
    ) -> anyhow::Result<BTreeMap<String, Body>> {
        let mut bodies: BTreeMap<String, Body> = BTreeMap::new();
        let in_range = |key: &str| key >= range.start && key < range.end;
        for path in self.sequence_files(&inner.state, hash_key, range)? {
            self.read_file(&path, &mut |line| {
                let sort_key = line.body.keys().1.clone();
                if in_range(&sort_key) {
                    bodies.insert(sort_key, line.body);
                }
                Ok(Flow::Continue)
            })?;
        }
        let from = (hash_key.to_string(), range.start.to_string());
        for ((key_hash, sort_key), pending) in inner.pending.range(from..) {
            if key_hash != hash_key || !in_range(sort_key) {
                break;
            }
            match self.read_pending(pending)?.body {
                Body::Gone(_) => {
                    bodies.remove(sort_key);
                }
                body => {
                    bodies.insert(sort_key.clone(), body);
                }
            }
        }
        Ok(bodies)
    }

    /// The records an ID names, of whatever kind (records.md Section 2.7): every report and resolution of an
    /// Exception, for a Type 9 ID; otherwise the Observation at the place the ID gives, if its Base ID is an
    /// Observation Sequence's, whose ID space is its Observations', even where a stray Version was given the same ID
    /// (exceptions.md Section 6.1); otherwise the Versions the Record Index finds; and otherwise an Observation of a
    /// Sequence the store does not know.
    pub fn get_by_id(&self, id: &BruceId) -> anyhow::Result<Vec<Item>> {
        let inner = self.lock()?;
        if id.id_type() == 9 {
            return self.exception_locked(&inner, id);
        }
        let known = id.index().is_some()
            && id
                .base_id()
                .is_some_and(|base| inner.observation_sequences.contains(&BruceId::new_base(base)));
        if known && let Some(observation) = self.observation_locked(&inner, id)? {
            return Ok(vec![observation]);
        }
        let versions = self.versions_locked(&inner, id)?;
        if !versions.is_empty() {
            return Ok(versions);
        }
        Ok(self.observation_locked(&inner, id)?.into_iter().collect())
    }

    /// The Versions with this Version ID, found through the Record Index (records.md Section 2.7): one, or for a
    /// compound Object's first Version, one for each Key which signed one. A read which expects a Version, so that a
    /// stray Version under an Observation Sequence's ID is still found until its Exception is resolved.
    pub fn get_version(&self, id: &BruceId) -> anyhow::Result<Vec<Item>> {
        let inner = self.lock()?;
        self.versions_locked(&inner, id)
    }

    /// The Observation with this ID, at the place it gives, with no lookup in the Record Index (records.md Section
    /// 2.7).
    pub fn get_observation(&self, id: &BruceId) -> anyhow::Result<Option<Item>> {
        let inner = self.lock()?;
        self.observation_locked(&inner, id)
    }

    fn versions_locked(&self, inner: &Inner, id: &BruceId) -> anyhow::Result<Vec<Item>> {
        let canonical = id.canonical();
        let (hash_key, _) = self.entry_keys(id, id);
        // The ID's own entry and, for a Compound ID, those after it with a Key: `/` sorts before `0`.
        let end = format!("{canonical}0");
        let mut records = Vec::new();
        for body in self
            .scan_locked(inner, &hash_key, &(canonical.as_str()..end.as_str()))?
            .into_values()
        {
            if let Body::Entry(entry) = body
                && let Some(record) = self.get_locked(inner, &entry.record_hash_key, &entry.record_sort_key)?
                && record.value().id() == id
            {
                records.push(record);
            }
        }
        Ok(records)
    }

    fn observation_locked(&self, inner: &Inner, id: &BruceId) -> anyhow::Result<Option<Item>> {
        let (Some(base), Some(_)) = (id.base_id(), id.index()) else {
            return Ok(None);
        };
        let hash_key = crate::record::hash_key(&self.domain, "data", &BruceId::new_base(base));
        Ok(self
            .get_locked(inner, &hash_key, &index_text(id))?
            .filter(|record| record.value().id() == id))
    }

    /// Every report and resolution of the Exception with this Type 9 ID, at the place it gives.
    fn exception_locked(&self, inner: &Inner, id: &BruceId) -> anyhow::Result<Vec<Item>> {
        let Some(base) = id.base_id() else {
            return Ok(Vec::new());
        };
        let hash_key = crate::record::hash_key(&self.domain, "exceptions", &BruceId::new_base(base));
        let start = format!("{}/", index_text(id));
        let end = format!("{}0", index_text(id));
        Ok(self
            .scan_locked(inner, &hash_key, &(start.as_str()..end.as_str()))?
            .into_values()
            .filter_map(Body::into_record)
            .collect())
    }

    /// A page of the Versions held with Indexed IDs under a Base ID, from the Record Index, in the order of their IDs,
    /// after the cursor given, and the cursor for the next page if there may be more. The Base ID's own Version, if
    /// any, is not among them: [`Self::get_version`] finds it. Under an Observation Sequence's ID they are strays,
    /// admitted before its Descriptor arrived, which the resolver reads this way (exceptions.md Section 6.1).
    pub fn versions_under(
        &self,
        base: &BruceId,
        after: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<(Vec<Item>, Option<String>)> {
        let inner = self.lock()?;
        self.versions_under_locked(&inner, base, after, limit)
    }

    /// Drops a stray which a resolution names as moved (exceptions.md Section 6.1): its record and its Record Index
    /// entry are marked gone. Says whether it was held.
    pub fn drop_stray(&self, stray: &Item) -> anyhow::Result<bool> {
        let mut inner = self.lock()?;
        let entry = self.entry_for(stray)?;
        let held = self.get_locked(&inner, stray.hash_key(), stray.sort_key())?;
        if held.is_none_or(|held| held.value() != stray.value()) {
            return Ok(false);
        }
        self.append(&mut inner, gone(stray.hash_key(), stray.sort_key()), None)?;
        self.append(&mut inner, gone(&entry.hash_key, &entry.sort_key), None)?;
        Ok(true)
    }

    fn versions_under_locked(
        &self,
        inner: &Inner,
        base: &BruceId,
        after: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<(Vec<Item>, Option<String>)> {
        ensure!(base.as_base().is_some(), "{base} is not a Base ID");
        let hash_key = crate::record::hash_key(&self.domain, ID_KIND, base);
        // The Base ID's own, a Type 0 ID, whose header `0` sorts before every Indexed ID's.
        let (page, next) = self.page_locked(inner, &hash_key, "1".."\u{10FFFF}", after, limit)?;
        let mut versions = Vec::new();
        for body in page.into_values() {
            if let Body::Entry(entry) = body
                && let Some(version) = self.get_locked(inner, &entry.record_hash_key, &entry.record_sort_key)?
            {
                versions.push(version);
            }
        }
        Ok((versions, next))
    }

    /// The first `limit` of what [`Self::scan_locked`] would give, holding no more than that in memory: the files'
    /// lines which the Journal does not overlay, then the Journal's own. Compaction writes each file in sort key order
    /// (backends.md Section 4.3), so a file is read only until the page is full and its lines pass the page's last
    /// key, and the Journal only until it alone would fill the page; the day files outside the range are not read.
    fn scan_page_locked(
        &self,
        inner: &Inner,
        hash_key: &str,
        range: &Range<&str>,
        limit: usize,
    ) -> anyhow::Result<BTreeMap<String, Body>> {
        let in_range = |key: &str| key >= range.start && key < range.end;
        // The Journal's lines in the range, up to the `limit`th which is not Gone: no later one can be in the page,
        // nor can a file's line it overlays.
        let mut journal: BTreeMap<String, Body> = BTreeMap::new();
        let mut kept = 0;
        let from = (hash_key.to_string(), range.start.to_string());
        for ((key_hash, sort_key), pending) in inner.pending.range(from..) {
            if key_hash != hash_key || !in_range(sort_key) || kept == limit {
                break;
            }
            let body = self.read_pending(pending)?.body;
            if !matches!(body, Body::Gone(_)) {
                kept += 1;
            }
            journal.insert(sort_key.clone(), body);
        }
        let mut page: BTreeMap<String, Body> = BTreeMap::new();
        for path in self.sequence_files(&inner.state, hash_key, range)? {
            self.read_file(&path, &mut |line| {
                let sort_key = line.body.keys().1.clone();
                if page.len() == limit && page.last_key_value().is_some_and(|(last, _)| sort_key > *last) {
                    return Ok(Flow::Stop);
                }
                if in_range(&sort_key) && !journal.contains_key(&sort_key) {
                    page.insert(sort_key, line.body);
                    if page.len() > limit {
                        page.pop_last();
                    }
                }
                Ok(Flow::Continue)
            })?;
        }
        for (sort_key, body) in journal {
            if !matches!(body, Body::Gone(_)) {
                page.insert(sort_key, body);
            }
        }
        while page.len() > limit {
            page.pop_last();
        }
        Ok(page)
    }

    /// Learns an Observation Sequence from its Descriptor, the first time the store holds it, so that a Version with
    /// an ID under the Sequence's ID is refused from now on when it is newly admitted (records.md Section 2.7), and
    /// says by [`Stored::Strays`] whether it already holds any, with one bounded read. Any other put is given back as
    /// it was.
    fn note_descriptor(
        &self,
        inner: &mut Inner,
        record: &Item,
        object: &Object,
        stored: Stored,
    ) -> anyhow::Result<Stored> {
        let held = matches!(
            stored,
            Stored::New | Stored::Merged | Stored::Held | Stored::Resigned | Stored::Reencrypted { .. }
        );
        let Some(sequence) = self.observation_sequence(record, object) else {
            return Ok(stored);
        };
        if !held || !inner.observation_sequences.insert(sequence) {
            return Ok(stored);
        }
        write_atomically(
            &self.dir.join(OBSERVATION_SEQUENCES),
            &serde_json::to_vec(&inner.observation_sequences)?,
        )?;
        let (strays, _) = self.versions_under_locked(inner, &sequence, None, 1)?;
        Ok(if strays.is_empty() { stored } else { Stored::Strays })
    }

    /// The Sequence's ID, if the record is an Observation Sequence's Descriptor: a Version of the Object whose ID is
    /// its Sequence's, a Type 0 ID, at sort key `-` (records.md Section 5.4), whose payload says it is one.
    fn observation_sequence(&self, record: &Item, object: &Object) -> Option<BruceId> {
        let sequence = *object.object_id();
        let descriptor = object.sequence() == &sequence
            && sequence.as_base().is_some()
            && record.sort_key() == "-"
            && record.hash_key() == &crate::record::hash_key(&self.domain, "data", &sequence);
        let observation = descriptor
            && serde_json::from_str::<Descriptor>(object.payload())
                .is_ok_and(|descriptor| descriptor.sequence_type() == &SequenceType::Observation);
        observation.then_some(sequence)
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
                let text = self.read_pending_text(pending)?;
                match Line::parse(&text)?.body {
                    Body::Gone(_) => {
                        lines.remove(sort_key);
                    }
                    _ => {
                        lines.insert(sort_key.clone(), text);
                    }
                }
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

    /// The hash key of every Sequence the store holds, sorted, without the Record Index's: those in the Sequences'
    /// files, each found from the first record in its directory, since a record carries its own keys, and those only in
    /// the Journal so far.
    pub fn hash_keys(&self) -> anyhow::Result<Vec<String>> {
        let inner = self.lock()?;
        let id_kind = format!("/{ID_KIND}/");
        let mut keys: BTreeSet<String> = inner
            .pending
            .keys()
            .map(|(hash_key, _)| hash_key.clone())
            .filter(|hash_key| !hash_key.contains(&id_kind))
            .collect();
        for kind in sorted_entries(&self.dir)? {
            let kind_dir = self.dir.join(&kind);
            if kind == JOURNAL || kind == ID_KIND || kind == BLOBS || !kind_dir.is_dir() {
                continue;
            }
            for split in sorted_entries(&kind_dir)? {
                for sequence in sorted_entries(&kind_dir.join(&split))? {
                    let sequence_dir = kind_dir.join(&split).join(&sequence);
                    if let Some(file) = first_file(&sequence_dir)? {
                        self.read_file(&file, &mut |line| {
                            keys.insert(line.body.keys().0.clone());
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

    /// The directory of a hash key's Sequence: `<Kind>/<split>/<Sequence ID>`, the split chosen from the whole hash
    /// key.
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
            let sort_key = line.body.keys().1.clone();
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

/// The line marking that what was at a key is gone.
fn gone(hash_key: &str, sort_key: &str) -> Body {
    Body::Gone(Gone {
        hash_key: hash_key.to_string(),
        sort_key: sort_key.to_string(),
    })
}

/// A stored record's signing time, from its submission.
fn signed_at(record: &Item) -> anyhow::Result<crate::scalars::Time> {
    Ok(*read::<Record>(record.value().submission())?.signed_at())
}

/// Two records which contend, settled by the standard tie-break.
fn contest(kind: ExceptionKind, given: &Item, held: Item) -> anyhow::Result<Contest> {
    let given_won = tie_break(given, &held)? == Ordering::Greater;
    let (winner, loser) = if given_won {
        (given.clone(), held)
    } else {
        (held, given.clone())
    };
    Ok(Contest {
        kind,
        given_won,
        winner,
        loser,
    })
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
    use crate::record::Signer;
    use crate::record::{Ed25519Signer, SUITE_1, SortKey};
    use crate::scalars::Time;
    use crate::testing::{ALICE, BOB, DOMAIN, NODE, SC, SEQUENCE, TestDir, World, observation, time, version};
    use bruce_graphql::bruce_id::BaseId;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicI64, Ordering};

    /// The split of `00000000000000000ZJ70000000/data/X`, worked out independently with zlib's CRC32.
    const PINNED_SPLIT: &str = "GS";

    /// A directory of its own for a test, removed when it is dropped.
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
    fn founded() -> (FoundingIds, Vec<Item>) {
        let Some(first) = BruceId::from_literal("Z-J70-000-000").as_base() else {
            unreachable!()
        };
        let Some(sub_block_first) = BruceId::from_literal("Z-J70-010-000").as_base() else {
            unreachable!()
        };
        let founding = Founding {
            name: None,
            block: "0000000000000000ZJ70".to_string(),
            first,
            sub_block: "0000000000000000ZJ7001".to_string(),
            sub_block_first,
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

    fn all(storage: &FileStorage, hash_key: &str) -> Vec<Item> {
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
    fn a_batch_is_stored_whole_or_not_at_all() {
        let root = TestDir::new("batch");
        let (ids, records) = founded();
        let (_, clock) = test_clock("2026-12-11T10:00:00Z");
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
        let place = |record: &Item| (record.hash_key().clone(), record.sort_key().clone());
        let held = |storage: &FileStorage, record: &Item| {
            let (hash_key, sort_key) = place(record);
            storage.get(&hash_key, &sort_key).unwrap().is_some()
        };

        // Two records put as one are both held, and still are when the store is opened again.
        let stored = storage.put_batch(&records[0..2]).unwrap().unwrap();
        assert_eq!(stored, vec![Stored::New, Stored::New]);
        drop(storage);
        let (_, clock) = test_clock("2026-12-11T10:01:00Z");
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
        assert!(held(&storage, &records[0]) && held(&storage, &records[1]));

        // Records already held, put again in a batch, are held, which counts as stored.
        let journal = storage.dir.join(JOURNAL).join("2026-12-11T10.jsonl");
        let again = storage
            .put_batch(&[records[2].clone(), records[0].clone()])
            .unwrap()
            .unwrap();
        assert_eq!(again, vec![Stored::New, Stored::Held]);

        // A batch cut short by a crash, its commit line never written, is left out when the store is opened again.
        let next = records[3].clone();
        storage.put_batch(std::slice::from_ref(&next)).unwrap().unwrap();
        drop(storage);
        let text = fs::read_to_string(&journal).unwrap();
        let without_commit: Vec<&str> = text.lines().collect();
        let cut = without_commit[..without_commit.len() - 1].join("\n") + "\n";
        fs::write(&journal, cut).unwrap();
        let (_, clock) = test_clock("2026-12-11T10:03:00Z");
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
        assert!(
            !held(&storage, &next),
            "the batch without its commit counts for nothing"
        );
        assert!(held(&storage, &records[2]));
    }

    #[test]
    fn a_batch_which_fails_part_way_is_undone() {
        let root = TestDir::new("batch-undone");
        let (ids, records) = founded();
        let (_, clock) = test_clock("2026-12-11T10:00:00Z");
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
        storage.put(&records[0], None).unwrap();
        let journal = storage.dir.join(JOURNAL).join("2026-12-11T10.jsonl");

        // A record whose Version the store already holds a later Version of is stale, so the batch with it is undone,
        // the record before it included, in the Journal and in memory.
        let held = &records[0];
        let Record::Object(object) = read::<Record>(held.value().submission()).unwrap() else {
            panic!("the Founding's records are Objects")
        };
        let later_id = BruceId::from_literal("Z-J70-010-0Z0");
        let later = object
            .clone()
            .into_builder()
            .with_id(later_id)
            .with_predecessors(vec![*object.id()])
            .build()
            .unwrap();
        let submission = crate::record::compose(&Record::Object(later)).unwrap();
        let mut value = held.value().clone().into_builder();
        value.set_id(later_id);
        value.set_submission(submission);
        let later = held
            .clone()
            .into_builder()
            .with_value(value.build().unwrap())
            .build()
            .unwrap();
        assert!(matches!(storage.put(&later, None).unwrap(), Stored::Superseded { .. }));
        let before = fs::read(&journal).unwrap();
        let outcome = storage.put_batch(&[records[1].clone(), held.clone()]).unwrap();
        assert_eq!(
            outcome,
            Err(NotStored {
                position: 1,
                stored: Stored::Stale
            })
        );
        assert_eq!(fs::read(&journal).unwrap(), before, "the Journal is as it was");
        let (hash_key, sort_key) = (records[1].hash_key().clone(), records[1].sort_key().clone());
        assert!(
            storage.get(&hash_key, &sort_key).unwrap().is_none(),
            "the first record is not held either"
        );
        assert_eq!(
            storage.put(&records[1], None).unwrap(),
            Stored::New,
            "and can be put afresh"
        );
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
        let memberships_key = crate::record::hash_key(
            &ids.domain,
            "security",
            &crate::index::Index::SecurityContextMemberships
                .sequence(&ids.root_sc)
                .unwrap(),
        );
        let memberships = all(&storage, &memberships_key);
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
    /// A later Version of the held record's Object, with the ID and Predecessors given, unsigned, as the store does
    /// not check signatures.
    fn version_of(held: &Item, id: BruceId, predecessors: Vec<BruceId>) -> Item {
        let Record::Object(object) = read::<Record>(held.value().submission()).unwrap() else {
            panic!("an Object's Version")
        };
        let later = object
            .into_builder()
            .with_id(id)
            .with_predecessors(predecessors)
            .build()
            .unwrap();
        let mut value = held.value().clone().into_builder();
        value.set_id(id);
        value.set_submission(crate::record::compose(&Record::Object(later)).unwrap());
        held.clone()
            .into_builder()
            .with_value(value.build().unwrap())
            .build()
            .unwrap()
    }

    #[test]
    fn a_version_keeps_what_it_superseded_so_a_store_which_never_saw_the_versions_between_settles_it() {
        let (ids, records) = founded();
        let open = |name: &str| {
            let root = TestDir::new(name);
            let (_, clock) = test_clock("2026-12-11T10:00:00Z");
            let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
            (root, storage)
        };
        let v1 = records[0].clone();
        let (v2_id, v3_id) = (
            BruceId::from_literal("Z-J70-010-0Z0"),
            BruceId::from_literal("Z-J70-010-0Z1"),
        );
        let v2 = version_of(&v1, v2_id, vec![*v1.value().id()]);
        let v3 = version_of(&v1, v3_id, vec![v2_id]);

        // A store which saw every Version drops each for the next, and keeps their IDs with the last.
        let (_a, a) = open("superseded-a");
        a.put(&v1, None).unwrap();
        assert!(matches!(a.put(&v2, None).unwrap(), Stored::Superseded { .. }));
        assert!(matches!(a.put(&v3, None).unwrap(), Stored::Superseded { .. }));
        assert_eq!(a.superseded(&v3).unwrap(), vec![*v1.value().id(), v2_id]);
        // The first, sent again, is stale, though the last does not name it.
        assert_eq!(a.put(&v1, None).unwrap(), Stored::Stale);

        // A store which holds only the first, given the last with what it superseded, as a Full Copy gives it.
        let (_b, b) = open("superseded-b");
        b.put(&v1, None).unwrap();
        let supersedes = a.superseded(&v3).unwrap();
        assert!(matches!(
            b.put_superseding(&v3, &supersedes, Some("peer")).unwrap(),
            Stored::Superseded { .. }
        ));
        assert_eq!(b.superseded(&v3).unwrap(), supersedes, "kept, to serve on");
        assert_eq!(b.put(&v2, None).unwrap(), Stored::Stale);

        // Without it, the two are heads.
        let (_c, c) = open("superseded-c");
        c.put(&v1, None).unwrap();
        assert!(matches!(
            c.put(&v3, Some("peer")).unwrap(),
            Stored::Contended(Contest {
                kind: ExceptionKind::Heads,
                ..
            })
        ));
    }

    #[test]
    fn hash_keys_of_every_shape_spread_evenly() {
        use crate::index::Index;
        let split = Split::default_for_new();
        let domain = BruceId::from_literal("Z-J70-000-000");
        let Some(first) = BruceId::from_literal("Z-J70-100-000").as_base() else {
            unreachable!()
        };
        let id = |n: u128| BruceId::new_base(BaseId::new(first.high(), first.low() + n).unwrap());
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
                .map(|i| key("data", BruceId::new_allocated(first, BaseId::from_u128(1 + i * step))))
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

    /// A store of the test Domain, with a clock the test moves.
    fn store(root: &TestDir, at: &str) -> (Arc<AtomicI64>, FileStorage) {
        let (seconds, clock) = test_clock(at);
        (
            seconds,
            FileStorage::open_with_clock(root.path(), &DOMAIN, clock).unwrap(),
        )
    }

    /// An ID the test Node allocated.
    fn allocated(n: u128) -> BruceId {
        BruceId::new_allocated(NODE.as_base().unwrap(), BaseId::from_u128(n))
    }

    fn object(record: crate::records::Object) -> Record {
        Record::Object(record)
    }

    #[test]
    fn a_version_is_found_by_its_id_and_a_duplicate_settled_by_the_tie_break() {
        let root = TestDir::new("duplicate");
        let world = World::new();
        let (seconds, storage) = store(&root, "2026-12-11T10:00:00Z");
        let id = allocated(1);
        let first = world.admit(
            &object(version(id, id, &[], ALICE, "2026-12-11T09:00:00Z", "first")),
            SortKey::Application,
        );
        assert_eq!(storage.put(&first, None).unwrap(), Stored::New);
        assert_eq!(storage.get_by_id(&id).unwrap(), vec![first.clone()]);

        // The ID issued twice: the later signing time wins, wherever its record is.
        let second = world.admit(
            &object(version(id, id, &[], BOB, "2026-12-11T09:30:00Z", "second")),
            SortKey::Application,
        );
        let Stored::Contended(contest) = storage.put(&second, None).unwrap() else {
            panic!("a duplicate contends");
        };
        assert_eq!(contest.kind, ExceptionKind::DuplicateId);
        assert!(contest.given_won);
        assert_eq!(contest.loser, first);
        assert_eq!(storage.get_by_id(&id).unwrap(), vec![second.clone()]);
        // The loser arriving again changes nothing, as it would on a Node which got them the other way round.
        let Stored::Contended(contest) = storage.put(&first, None).unwrap() else {
            panic!("a duplicate contends");
        };
        assert!(!contest.given_won);
        assert_eq!(all(&storage, first.hash_key()), vec![second.clone()]);

        // The same after compaction and reopening: the loser's place and the moved entry are folded in.
        drop(storage);
        seconds.fetch_add(3600, Ordering::Relaxed);
        let (_, storage) = store(&root, "2026-12-11T11:05:00Z");
        assert!(storage.compact().unwrap());
        assert_eq!(storage.get_by_id(&id).unwrap(), vec![second.clone()]);
        assert_eq!(all(&storage, first.hash_key()), vec![second]);
        assert_eq!(
            storage.hash_keys().unwrap(),
            vec![first.hash_key().clone()],
            "the Record Index is not listed"
        );
    }

    #[test]
    fn a_version_reencrypting_the_one_held_replaces_it() {
        let root = TestDir::new("reencrypted");
        let world = World::new();
        let (_, storage) = store(&root, "2026-12-11T10:00:00Z");
        let id = allocated(1);
        let refused = version(id, id, &[], ALICE, "2026-12-11T09:00:00Z", "under the old SC Key");
        let refused = world.admit(&object(refused), SortKey::Application);
        storage.put(&refused, None).unwrap();
        let again = version(id, id, &[], ALICE, "2026-12-11T09:05:00Z", "under the new SC Key")
            .to_builder()
            .with_sort_key("2026-12-11T09:00:00Z")
            .with_reencrypts(time("2026-12-11T09:00:00Z"))
            .build()
            .unwrap();
        let again = world.admit(&object(again), SortKey::Application);
        assert_eq!(
            storage.put(&again, None).unwrap(),
            Stored::Reencrypted { replaced: refused }
        );
        assert_eq!(storage.get_by_id(&id).unwrap(), vec![again]);
    }

    #[test]
    fn an_observation_keeps_the_tie_break_winner_whatever_the_order() {
        let root = TestDir::new("observation");
        let world = World::new();
        let series = SEQUENCE.as_base().unwrap();
        let id = BruceId::new_seconds(series, 1796303885);
        let alice = world.admit(
            &observation(id, ALICE, "2026-12-03T13:18:05Z", "74.5"),
            SortKey::Application,
        );
        let bob = world.admit(
            &observation(id, BOB, "2026-12-03T13:18:06Z", "74.6"),
            SortKey::Application,
        );
        for (n, (name, order)) in [("in order", [&alice, &bob]), ("reversed", [&bob, &alice])]
            .into_iter()
            .enumerate()
        {
            let dir = TestDir::new(&format!("observation-{n}"));
            let (_, storage) = store(&dir, "2026-12-11T10:00:00Z");
            assert_eq!(storage.put(order[0], None).unwrap(), Stored::New);
            let Stored::Contended(contest) = storage.put(order[1], None).unwrap() else {
                panic!("{name}: an Observation's records from two Keys contend");
            };
            assert_eq!(contest.kind, ExceptionKind::ObservationRecords, "{name}");
            assert_eq!(contest.winner, bob, "{name}: the later report wins");
            assert_eq!(
                storage.get_by_id(&id).unwrap(),
                vec![bob.clone()],
                "{name}: found with no entry"
            );
        }

        // One Key at one time with different values is a duplicate, whatever the policy.
        let (_, storage) = store(&root, "2026-12-11T10:00:00Z");
        storage.put(&alice, None).unwrap();
        let twin = world.admit(
            &observation(id, ALICE, "2026-12-03T13:18:05Z", "99.9"),
            SortKey::Application,
        );
        let Stored::Contended(contest) = storage.put(&twin, None).unwrap() else {
            panic!("a duplicate contends");
        };
        assert_eq!(contest.kind, ExceptionKind::DuplicateId);
    }

    #[test]
    fn a_version_at_an_entry_supersedes_is_stale_or_is_another_head() {
        let root = TestDir::new("heads");
        let world = World::new();
        let (_, storage) = store(&root, "2026-12-11T10:00:00Z");
        let entry = SortKey::Entry("member".to_string());
        let object_id = allocated(1);
        let first = world.admit(
            &object(version(
                object_id,
                object_id,
                &[],
                ALICE,
                "2026-12-11T09:00:00Z",
                "Read",
            )),
            entry.clone(),
        );
        let second = world.admit(
            &object(version(
                allocated(2),
                object_id,
                &[object_id],
                ALICE,
                "2026-12-11T09:10:00Z",
                "Write",
            )),
            entry.clone(),
        );
        storage.put(&first, None).unwrap();
        assert_eq!(
            storage.put(&second, None).unwrap(),
            Stored::Superseded { dropped: first.clone() }
        );
        assert!(
            storage.get_by_id(&object_id).unwrap().is_empty(),
            "the dropped Version's entry is gone"
        );
        assert_eq!(storage.put(&first, None).unwrap(), Stored::Stale);

        // A Version made from the first, concurrently with the second, is another head.
        let third = world.admit(
            &object(version(
                allocated(3),
                object_id,
                &[object_id],
                BOB,
                "2026-12-11T09:05:00Z",
                "Admin",
            )),
            entry,
        );
        let Stored::Contended(contest) = storage.put(&third, None).unwrap() else {
            panic!("concurrent Versions contend");
        };
        assert_eq!(contest.kind, ExceptionKind::Heads);
        assert_eq!(contest.winner, second, "the later signing time wins");
        assert_eq!(storage.get(second.hash_key(), "member").unwrap(), Some(second));
    }

    /// An Observation Sequence's Descriptor, its Version at sort key `-` in its own Sequence.
    fn descriptor(world: &World, series: BruceId) -> Item {
        let payload = crate::records::Descriptor::builder()
            .with_security_context(SC)
            .with_sequence_type(crate::records::SequenceType::Observation)
            .build()
            .unwrap();
        let record = crate::records::Object::builder()
            .with_id(series)
            .with_object_id(series)
            .with_predecessors(Vec::<BruceId>::new())
            .with_sequence(series)
            .with_security_context(SC)
            .with_author(ALICE)
            .with_signed_at(time("2026-12-11T09:30:00Z"))
            .with_content_type("application/json")
            .with_payload(serde_json::to_string(&payload).unwrap())
            .build()
            .unwrap();
        world.admit(&object(record), SortKey::Entry("-".to_string()))
    }

    #[test]
    fn a_version_under_an_observation_sequence_is_found_and_then_refused() {
        let root = TestDir::new("under-observation");
        let world = World::new();
        let (_, storage) = store(&root, "2026-12-11T10:00:00Z");
        let series = BruceId::from_literal("Z-J70-000-00G");
        let under = |n| BruceId::new_allocated(series.as_base().unwrap(), BaseId::from_u128(n));
        let stray = |n: u128, at: &str| {
            world.admit(
                &object(version(under(n), under(n), &[], ALICE, at, "stray")),
                SortKey::Application,
            )
        };
        let strays: Vec<Item> = (1..=5).map(|n| stray(n, "2026-12-11T09:00:00Z")).collect();
        for stray in &strays {
            assert_eq!(storage.put(stray, None).unwrap(), Stored::New);
        }
        let clash = world.admit(
            &observation(under(1), ALICE, "2026-12-11T09:00:00Z", "1.5"),
            SortKey::Application,
        );
        assert_eq!(
            storage.put(&clash, None).unwrap(),
            Stored::New,
            "an Observation is stored whatever is known"
        );
        assert_eq!(
            storage.get_by_id(&under(1)).unwrap(),
            vec![strays[0].clone()],
            "unknown, the Version is first"
        );

        // The Descriptor's arrival says that there are strays, once, and the store knows the Sequence from then on.
        let descriptor = descriptor(&world, series);
        assert_eq!(storage.put(&descriptor, None).unwrap(), Stored::Strays);
        assert_eq!(
            storage.put(&descriptor, None).unwrap(),
            Stored::Held,
            "the strays are told of once"
        );
        assert_eq!(storage.get_by_id(&series).unwrap(), vec![descriptor]);

        drop(storage);
        let (_, storage) = store(&root, "2026-12-11T10:10:00Z");
        assert_eq!(
            storage.get_by_id(&under(1)).unwrap(),
            vec![clash.clone()],
            "its ID space is its Observations'"
        );
        assert_eq!(
            storage.get_version(&under(1)).unwrap(),
            vec![strays[0].clone()],
            "the stray is still a Version"
        );
        assert_eq!(storage.get_observation(&under(1)).unwrap(), Some(clash));

        // Newly admitted, a stray is refused; from a peer, which admitted it before it knew, it is held.
        assert_eq!(
            storage.put(&stray(6, "2026-12-11T09:10:00Z"), None).unwrap(),
            Stored::UnderObservationSequence
        );
        assert!(storage.get_by_id(&under(6)).unwrap().is_empty());
        let from_peer = stray(7, "2026-12-11T09:10:00Z");
        assert_eq!(storage.put(&from_peer, Some("peer")).unwrap(), Stored::New);

        // Compacted into the Sequences' files, the strays are read from them, and dropped through the Journal.
        drop(storage);
        let (_, storage) = store(&root, "2026-12-11T11:10:00Z");
        assert!(storage.compact().unwrap());

        // The resolver reads them a page at a time, and the Node drops each a resolution names.
        let mut found = Vec::new();
        let mut after = None;
        loop {
            let (page, next) = storage.versions_under(&series, after.as_deref(), 2).unwrap();
            assert!(page.len() <= 2);
            found.extend(page);
            let Some(next) = next else { break };
            after = Some(next);
        }
        let mut expected = strays.clone();
        expected.push(from_peer);
        assert_eq!(found, expected);
        for stray in &expected {
            assert!(storage.drop_stray(stray).unwrap());
        }
        assert!(!storage.drop_stray(&expected[0]).unwrap(), "a stray is dropped once");
        assert_eq!(storage.versions_under(&series, None, 1).unwrap(), (Vec::new(), None));
        assert!(storage.get_version(&under(1)).unwrap().is_empty());
        assert_eq!(storage.get_by_id(&series).unwrap().len(), 1, "the Descriptor stays");
    }

    #[test]
    fn a_sequence_is_read_a_page_at_a_time_from_its_files_and_the_journal() {
        let root = TestDir::new("pages");
        let world = World::new();
        let series = BruceId::from_literal("Z-J70-000-00H");
        let reading = |n: u128| {
            let id = BruceId::new_allocated(series.as_base().unwrap(), BaseId::from_u128(n));
            world.admit(
                &observation(id, ALICE, "2026-12-11T09:00:00Z", "1.5"),
                SortKey::Application,
            )
        };
        let (_, storage) = store(&root, "2026-12-11T10:00:00Z");
        let mut all: Vec<Item> = (1..=300).map(reading).collect();
        for record in &all[..200] {
            assert_eq!(storage.put(record, None).unwrap(), Stored::New);
        }
        drop(storage);
        // The first 200 in the Sequence's file, the rest in the Journal.
        let (_, storage) = store(&root, "2026-12-11T11:10:00Z");
        assert!(storage.compact().unwrap());
        for record in &all[200..] {
            assert_eq!(storage.put(record, None).unwrap(), Stored::New);
        }
        all.sort_by(|a, b| a.sort_key().cmp(b.sort_key()));
        let hash_key = all[0].hash_key().clone();

        let mut paged = Vec::new();
        let mut after = None;
        loop {
            let (page, next) = storage
                .query_page(&hash_key, "".."\u{10FFFF}", after.as_deref(), 7)
                .unwrap();
            assert!(page.len() <= 7);
            paged.extend(page);
            let Some(next) = next else { break };
            after = Some(next);
        }
        assert_eq!(
            paged, all,
            "every page, in sort key order, from files and Journal alike"
        );

        // A range, and the query which reads it a page at a time, past QUERY_PAGE records.
        let (from, to) = (all[10].sort_key().clone(), all[20].sort_key().clone());
        let (page, next) = storage
            .query_page(&hash_key, from.as_str()..to.as_str(), None, 100)
            .unwrap();
        assert_eq!((page, next), (all[10..20].to_vec(), None));
        let mut visited = Vec::new();
        storage
            .query(&hash_key, "".."\u{10FFFF}", &mut |record| {
                visited.push(record);
                Ok(Flow::Continue)
            })
            .unwrap();
        assert_eq!(visited, all);
    }

    #[test]
    fn every_record_of_an_exception_is_kept_and_found_by_its_id() {
        use crate::exceptions::{Content, exception_record};
        use crate::records::{Evidence, ExceptionResolution};
        let root = TestDir::new("exceptions");
        let world = World::new();
        let (_, storage) = store(&root, "2026-12-11T10:00:00Z");
        let handler = BruceId::from_literal("Z-J70-000-00S");
        let subject = allocated(1);
        let covers = Evidence::builder()
            .with_id(subject)
            .with_key(*world.alice.key())
            .with_signed_at(time("2026-12-11T09:00:00Z"))
            .build()
            .unwrap();
        let resolution = |author, at: &str, decision: &str| {
            let content = Content::Resolution(
                ExceptionResolution::builder()
                    .with_covers([covers.clone()])
                    .with_decision(decision)
                    .build()
                    .unwrap(),
            );
            let record = exception_record(
                SC,
                &handler,
                author,
                time(at),
                ExceptionKind::DuplicateId,
                subject,
                content,
            )
            .unwrap();
            world.admit(&record, SortKey::Application)
        };
        let alice = resolution(ALICE, "2026-12-11T09:10:00Z", "keep");
        let bob = resolution(BOB, "2026-12-11T09:20:00Z", "drop");
        assert_eq!(storage.put(&alice, None).unwrap(), Stored::New);
        assert_eq!(
            storage.put(&bob, None).unwrap(),
            Stored::New,
            "a second record of the Exception is kept beside it"
        );
        let found = storage.get_by_id(alice.value().id()).unwrap();
        assert_eq!(found, vec![alice.clone(), bob]);

        // Alice's Key at her signing time again, saying something else, is a duplicate.
        let twin = resolution(ALICE, "2026-12-11T09:10:00Z", "drop");
        let Stored::Contended(contest) = storage.put(&twin, None).unwrap() else {
            panic!("a duplicate contends");
        };
        assert_eq!(contest.kind, ExceptionKind::DuplicateId);
    }

    #[test]
    fn a_dated_sort_key_goes_in_its_days_file() {
        assert_eq!(date_of("2026-12-04T09:15:30Z/1000"), Some(("2026", "12", "04")));
        assert_eq!(date_of("-"), None);
        assert_eq!(date_of("00000000000000000ZJ70000001"), None);
    }

    #[test]
    fn a_blob_is_kept_with_its_checksum_and_never_changed() {
        let root = TestDir::new("blobs");
        let (_, storage) = store(&root, "2026-12-18T10:00:00Z");
        let id = BruceId::from_literal("Z-J70-000-00W");
        assert_eq!(storage.get_blob(&id).unwrap(), None);
        let digest = storage.put_blob(&id, b"a passport's photograph page").unwrap();
        assert_eq!(
            digest,
            <[u8; 32]>::from(Sha256::digest(b"a passport's photograph page"))
        );
        assert_eq!(storage.put_blob(&id, b"a passport's photograph page").unwrap(), digest);
        assert!(
            storage.put_blob(&id, b"other bytes").is_err(),
            "a Blob is never changed"
        );
        assert_eq!(
            storage.get_blob(&id).unwrap().as_deref(),
            Some(&b"a passport's photograph page"[..])
        );
        assert!(storage.hash_keys().unwrap().is_empty(), "Blobs are not Sequences");

        // Bytes changed on disk no longer match the checksum beside them.
        let (path, _) = storage.blob_paths(&storage.lock().unwrap(), &id);
        fs::write(&path, b"a passport's photograph pagf").unwrap();
        assert!(storage.get_blob(&id).is_err());
    }

    /// A store opened at the time given, in a directory of its own, with the clock that sets its time.
    fn feed_store(name: &str, start: &str) -> (TestDir, FoundingIds, Vec<Item>, Arc<AtomicI64>, FileStorage) {
        let root = TestDir::new(name);
        let (ids, records) = founded();
        let (seconds, clock) = test_clock(start);
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
        (root, ids, records, seconds, storage)
    }

    /// A page's changes and where the reader's Cursor goes, failing if the answer is not a page.
    fn page(feed: Feed) -> (Vec<Change>, u64, bool) {
        let Feed::Page {
            changes, last, more, ..
        } = feed
        else {
            panic!("not a page: {feed:?}")
        };
        (changes, last, more)
    }

    /// Every change after the number given, read a page of `limit` at a time, and the last number.
    fn read_all(storage: &FileStorage, after: u64, limit: usize) -> (Vec<Change>, u64) {
        let generation = storage.generation().unwrap();
        let (mut all, mut cursor) = (Vec::new(), after);
        loop {
            let (changes, last, more) = page(storage.changes(generation, cursor, limit).unwrap());
            all.extend(changes);
            cursor = last;
            if !more {
                return (all, cursor);
            }
        }
    }

    #[test]
    fn the_feed_serves_the_journal_in_order_a_page_at_a_time() {
        let (_root, _, records, _, storage) = feed_store("feed-order", "2026-12-11T10:00:00Z");
        for record in &records[0..5] {
            storage.put(record, None).unwrap();
        }
        storage.put(&records[5], Some("Z-J70-010-200")).unwrap();
        let generation = storage.generation().unwrap();

        let (changes, last, more) = page(storage.changes(generation, 0, 100).unwrap());
        let served: Vec<&Item> = changes.iter().map(|change| &change.record).collect();
        assert_eq!(
            served,
            records[0..6].iter().collect::<Vec<_>>(),
            "every record, in order"
        );
        assert!(!more);
        assert_eq!(
            last,
            storage.lock().unwrap().state.next - 1,
            "past the Record Index's lines too"
        );
        assert_eq!(
            changes[5].from.as_deref(),
            Some("Z-J70-010-200"),
            "with the peer it came from"
        );
        assert!(changes.windows(2).all(|pair| pair[0].n < pair[1].n));

        // Read two at a time, the same records, none twice.
        let (paged, paged_last) = read_all(&storage, 0, 2);
        assert_eq!(paged, changes);
        assert_eq!(paged_last, last);

        // Nothing after the last, and from part way, only what follows.
        assert_eq!(
            page(storage.changes(generation, last, 100).unwrap()),
            (Vec::new(), last, false)
        );
        let (rest, _, _) = page(storage.changes(generation, changes[2].n, 100).unwrap());
        assert_eq!(rest, changes[3..]);

        // A Cursor of another generation is served from the start.
        let (again, _, _) = page(storage.changes(generation + 1, last, 100).unwrap());
        assert_eq!(again, changes);
    }

    #[test]
    fn the_feed_serves_a_batch_whole_and_never_one_a_crash_cut_short() {
        let (root, ids, records, _, storage) = feed_store("feed-batch", "2026-12-11T10:00:00Z");
        storage.put(&records[0], None).unwrap();
        let generation = storage.generation().unwrap();
        let (_, cursor, _) = page(storage.changes(generation, 0, 100).unwrap());
        storage.put_batch(&records[1..4]).unwrap().unwrap();
        let (changes, _, _) = page(storage.changes(generation, cursor, 1).unwrap());
        assert_eq!(changes.len(), 3, "a page's limit never cuts a batch");

        // A batch whose commit was never written is passed over, and what follows it is served.
        let journal = storage.dir.join(JOURNAL).join("2026-12-11T10.jsonl");
        storage.put_batch(&records[4..5]).unwrap().unwrap();
        drop(storage);
        let text = fs::read_to_string(&journal).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        fs::write(&journal, lines[..lines.len() - 1].join("\n") + "\n").unwrap();
        let (_, clock) = test_clock("2026-12-11T10:05:00Z");
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
        storage.put(&records[5], None).unwrap();
        let (changes, last, _) = page(storage.changes(generation, cursor, 100).unwrap());
        let served: Vec<&Item> = changes.iter().map(|change| &change.record).collect();
        assert_eq!(
            served,
            vec![&records[1], &records[2], &records[3], &records[5]],
            "not the batch cut short"
        );
        assert_eq!(last, storage.lock().unwrap().state.next - 1);
    }

    #[test]
    fn the_feed_serves_compacted_hours_kept_and_says_when_a_cursor_is_too_far_behind() {
        let (_root, _, records, seconds, storage) = feed_store("feed-kept", "2026-12-11T10:00:00Z");
        for record in &records[0..3] {
            storage.put(record, None).unwrap();
        }
        seconds.store(
            Time::parse("2026-12-11T11:05:00Z").unwrap().instant().unix_timestamp(),
            Ordering::Relaxed,
        );
        assert!(storage.compact().unwrap(), "the hour 10 is compacted and kept");
        storage.put(&records[3], None).unwrap();
        let (changes, last) = read_all(&storage, 0, 100);
        assert_eq!(changes.len(), 4, "from the hour kept and the hour not yet compacted");

        // Once the kept hours are deleted, a Cursor before them is too far behind, and one at the end is not.
        seconds.store(
            Time::parse("2026-12-15T11:05:00Z").unwrap().instant().unix_timestamp(),
            Ordering::Relaxed,
        );
        while storage.compact().unwrap() {}
        let generation = storage.generation().unwrap();
        assert_eq!(
            storage.changes(generation, 0, 100).unwrap(),
            Feed::TooFarBehind {
                generation,
                oldest: last + 1
            }
        );
        assert_eq!(
            page(storage.changes(generation, last, 100).unwrap()),
            (Vec::new(), last, false)
        );
    }

    #[test]
    fn a_damaged_line_in_the_journal_is_a_gap_which_a_cursor_cannot_pass() {
        let (root, ids, records, _, storage) = feed_store("feed-damaged", "2026-12-11T10:00:00Z");
        for record in &records[0..3] {
            storage.put(record, None).unwrap();
        }
        let generation = storage.generation().unwrap();
        drop(storage);
        // The second record's line, the third of the Journal, after the first record's and its Record Index entry.
        let journal = root
            .path()
            .join(ids.domain.canonical())
            .join(JOURNAL)
            .join("2026-12-11T10.jsonl");
        let text = fs::read_to_string(&journal).unwrap();
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        lines[2] = lines[2].replacen("\"n\":3", "\"n\":9", 1);
        fs::write(&journal, lines.join("\n") + "\n").unwrap();
        let (_, clock) = test_clock("2026-12-11T10:05:00Z");
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();

        let (changes, last, more) = page(storage.changes(generation, 0, 100).unwrap());
        assert_eq!(changes.len(), 1, "what is before the gap is served");
        assert!(more);
        assert!(matches!(
            storage.changes(generation, last, 100).unwrap(),
            Feed::TooFarBehind { .. }
        ));
    }

    #[test]
    fn cursors_and_records_held_aside_are_kept_across_a_restart() {
        let (root, ids, records, _, storage) = feed_store("feed-cursors", "2026-12-11T10:00:00Z");
        let peer = BruceId::from_literal("Z-J70-010-200");
        assert_eq!(storage.cursor(&peer).unwrap(), None);
        let cursor = Cursor {
            node: peer,
            generation: 1,
            number: 42,
        };
        storage.set_cursor(cursor).unwrap();
        let now = Time::parse("2026-12-11T10:00:00Z").unwrap();
        storage
            .hold_aside(&records[0], &[], &peer, "its Key has not arrived", now)
            .unwrap();
        storage.hold_aside(&records[0], &[], &peer, "still not", now).unwrap();
        drop(storage);
        let (_, clock) = test_clock("2026-12-11T10:05:00Z");
        let storage = FileStorage::open_with_clock(root.path(), &ids.domain, clock).unwrap();
        assert_eq!(storage.cursor(&peer).unwrap(), Some(cursor));
        let held = storage.held_aside().unwrap();
        assert_eq!(held.len(), 1, "held once");
        assert_eq!(held[0].reason, "still not");
        storage.set_held_aside(&[]).unwrap();
        assert!(storage.held_aside().unwrap().is_empty());
    }
}
