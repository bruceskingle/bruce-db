//! What the browser shows, read from a store once and turned into text: each Sequence, its records, and each record's
//! fields, payload, Notarisations and check.

use std::path::{Path, PathBuf};

use anyhow::Context;
use bruce_db::bruce_id::BruceId;
use bruce_db::index::Index;
use bruce_db::record::{KeyMap, check, read};
use bruce_db::records::{NotaryStatement, StoredRecord, Submission};
use bruce_db::storage::{FileStorage, Flow};

/// A store, as the browser shows it.
pub struct Model {
    /// The directory of Domains it was read from.
    pub root: PathBuf,
    /// The Domain whose store it is, in its Short form.
    pub domain: String,
    pub sequences: Vec<SequenceView>,
    /// How many Keys were found to check records against.
    pub keys: usize,
}

/// One Sequence.
pub struct SequenceView {
    /// The hash key's Kind.
    pub kind: String,
    /// What it is, for people: the index and its owner, or the Sequence's ID.
    pub title: String,
    pub hash_key: String,
    pub records: Vec<RecordView>,
}

/// One record.
pub struct RecordView {
    pub sort_key: String,
    /// A line for the list: the Author and the Version Time.
    pub summary: String,
    /// The record's fields, each a name and its value.
    pub fields: Vec<(String, String)>,
    /// The payload, pretty-printed if it is JSON.
    pub payload: String,
    /// Each Notarisation's fields.
    pub notarisations: Vec<Vec<(String, String)>>,
    /// Whether the record checks, or why not.
    pub check: Result<(), String>,
}

/// An ID in its Short form, as people read IDs, where it has one.
pub fn short(id: &BruceId) -> String {
    id.short().unwrap_or_else(|| id.canonical())
}

/// A hash key's or a Sequence's Bruce ID, described: an index and its owner, or the ID in its Short form.
fn describe_sequence(sequence: &BruceId) -> String {
    match Index::of_sequence(sequence) {
        Some((index, owner)) => format!("{} of {}", index.name(), short(&owner)),
        None => format!("Sequence {}", short(sequence)),
    }
}

/// The directory of Domains a path names: a trial's `store/` within it, or the path itself.
fn store_root(path: &Path) -> PathBuf {
    let store = path.join("store");
    if store.is_dir() { store } else { path.to_path_buf() }
}

impl Model {
    /// Reads the store at path, a trial's directory or a directory of Domains holding one Domain's store.
    pub fn load(path: &Path) -> anyhow::Result<Model> {
        let root = store_root(path);
        let domains = FileStorage::domains(&root)?;
        let Some(domain) = domains.first() else {
            anyhow::bail!("{} holds no Domain's store", root.display());
        };
        let storage = FileStorage::open(&root, domain)?;
        let mut all: Vec<(String, Vec<StoredRecord>)> = Vec::new();
        for hash_key in storage.hash_keys()? {
            let mut records = Vec::new();
            storage.query(&hash_key, "".."\u{10FFFF}", &mut |record| {
                records.push(record);
                Ok(Flow::Continue)
            })?;
            all.push((hash_key, records));
        }
        let keys = KeyMap::from_records(all.iter().flat_map(|(_, records)| records));
        let mut sequences = Vec::new();
        for (hash_key, records) in &all {
            let mut parts = hash_key.splitn(3, '/');
            let (_, kind, sequence) = (
                parts.next(),
                parts.next().unwrap_or_default(),
                parts.next().unwrap_or_default(),
            );
            let title = BruceId::parse_str(sequence)
                .map(|id| describe_sequence(&id))
                .unwrap_or_else(|_| sequence.to_string());
            sequences.push(SequenceView {
                kind: kind.to_string(),
                title,
                hash_key: hash_key.clone(),
                records: records.iter().map(|record| record_view(record, &keys)).collect(),
            });
        }
        sequences.sort_by(|a, b| (&a.kind, &a.title).cmp(&(&b.kind, &b.title)));
        Ok(Model {
            root,
            domain: short(domain),
            sequences,
            keys: keys.0.len(),
        })
    }
}

/// A record, turned into text.
fn record_view(record: &StoredRecord, keys: &KeyMap) -> RecordView {
    let value = record.value();
    let mut fields = vec![
        ("Hash key".to_string(), record.hash_key().clone()),
        ("Sort key".to_string(), record.sort_key().clone()),
        ("Absolute ID".to_string(), value.absolute_id().canonical()),
        ("Object ID".to_string(), short(value.object_id())),
    ];
    let (summary, payload) = match read::<Submission>(value.submission()) {
        Ok(submission) => {
            fields.push(("Sequence".to_string(), describe_sequence(submission.sequence())));
            fields.push(("Security Context".to_string(), short(submission.security_context())));
            fields.push(("Author".to_string(), short(submission.author())));
            if let Some(actor) = submission.actor() {
                fields.push(("Actor".to_string(), short(actor)));
            }
            fields.push(("Version Time".to_string(), submission.version_time().to_string()));
            fields.push(("Content type".to_string(), submission.content_type().clone()));
            if !submission.predecessors().is_empty() {
                let predecessors: Vec<String> = submission.predecessors().iter().map(short).collect();
                fields.push(("Predecessors".to_string(), predecessors.join(", ")));
            }
            let payload = serde_json::from_str::<serde_json::Value>(submission.payload())
                .and_then(|json| serde_json::to_string_pretty(&json))
                .unwrap_or_else(|_| submission.payload().clone());
            (
                format!("by {} at {}", short(submission.author()), submission.version_time()),
                payload,
            )
        }
        Err(error) => (format!("unreadable: {error:#}"), String::new()),
    };
    fields.push(("Signed by Key".to_string(), short(value.signature().key())));
    fields.push(("Content Hash".to_string(), record.metadata().content_hash().canonical()));
    fields.push(("Came through Node".to_string(), short(record.metadata().node_id())));
    let notarisations = record
        .metadata()
        .notarisations()
        .iter()
        .map(|notarisation| match read::<NotaryStatement>(notarisation.statement()) {
            Ok(statement) => vec![
                ("Notary".to_string(), short(statement.notary())),
                ("Domain".to_string(), short(statement.domain())),
                ("Time".to_string(), statement.time().to_string()),
                ("Admitted".to_string(), format!("{:?}", statement.admitted().kind())),
                ("Signed by Key".to_string(), short(notarisation.signature().key())),
            ],
            Err(error) => vec![("Unreadable".to_string(), format!("{error:#}"))],
        })
        .collect();
    // A sort key which is an ID, an index entry's, is shown as people read IDs; `-` and dated keys as they are.
    let sort_key = BruceId::parse_str(record.sort_key())
        .ok()
        .and_then(|id| id.short())
        .unwrap_or_else(|| record.sort_key().clone());
    RecordView {
        sort_key,
        summary,
        fields,
        payload,
        notarisations,
        check: check(record, keys).map(|_| ()).map_err(|error| format!("{error:#}")),
    }
}

/// The path given on the command line, if any.
pub fn path_from_args() -> Option<PathBuf> {
    std::env::args_os().nth(1).map(PathBuf::from)
}

/// The Sequence and the record to show first, as positions in their lists, from the command line's second and third
/// arguments, if given, e.g. for a screenshot.
pub fn picks_from_args() -> (Option<usize>, Option<usize>) {
    let number = |n: usize| std::env::args().nth(n).and_then(|text| text.parse().ok());
    (number(2), number(3))
}

/// Reads a store, or says why it could not, for the window to show.
pub fn load_or_error(path: &Path) -> Result<Model, String> {
    Model::load(path)
        .with_context(|| format!("Unable to open the store at {}", path.display()))
        .map_err(|error| format!("{error:#}"))
}
