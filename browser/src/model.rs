//! What the browser shows, read from a store once and turned into text: each Sequence, its records, and each record's
//! fields, payload, Notarisations and check.

use std::path::{Path, PathBuf};

use anyhow::Context;
use bruce_db::bruce_id::BruceId;
use bruce_db::directory::{self, Standing, Verification};
use bruce_db::index::Index;
use bruce_db::record::{KeyMap, check, read};
use bruce_db::records::{Item, NotaryStatement, Record};
use bruce_db::scalars::Date;
use bruce_db::storage::{FileStorage, Flow, ROOT};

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
    /// A line for the list: the kind of record, its Author and its signing time.
    pub summary: String,
    /// The record's fields, each a name and its value.
    pub fields: Vec<(String, String)>,
    /// The payload, pretty-printed if it is JSON, with any JSON it holds in a string shown as JSON too.
    pub payload: String,
    /// The payload as stored, character for character, so that what was signed can be seen as it is.
    pub raw_payload: String,
    /// Each Notarisation's fields.
    pub notarisations: Vec<Vec<(String, String)>>,
    /// Whether the record checks, or why not.
    pub check: Result<(), String>,
    /// For an Attestation, what it says and what a verifier finds of it, as names and values.
    pub attestation: Vec<(String, String)>,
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

/// The directory of Domains a path names: a trial's `bruce-db/` within it, or the `store/` of a trial made before it
/// was named so, or the path itself.
fn store_root(path: &Path) -> PathBuf {
    [path.join(ROOT), path.join("store")]
        .into_iter()
        .find(|root| root.is_dir())
        .unwrap_or_else(|| path.to_path_buf())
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
        let mut all: Vec<(String, Vec<Item>)> = Vec::new();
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
                records: records
                    .iter()
                    .map(|record| record_view(record, &keys, &storage))
                    .collect(),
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

/// An Attestation, as names and values: what it says, then what verifying it today finds, and its standing on its
/// issuer's revocation list where this store holds the list, since a list it does not hold says nothing by an absence.
fn attestation_view(record: &Item, keys: &KeyMap, storage: &FileStorage) -> Vec<(String, String)> {
    let Ok((object, attestation)) = directory::read_attestation(record) else {
        return Vec::new();
    };
    let mut fields = directory::describe(&attestation);
    let today = Date::today();
    let verdict = match directory::verify(record, keys, today) {
        Ok(Verification::Checked(verified)) => {
            let mut notes = vec!["verified, by Keys this store holds".to_string()];
            if let Some(actor) = verified.actor {
                notes.push(format!("signed in its issuer's name by {}", short(&actor)));
            }
            if !verified.basis.is_empty() {
                let unknown = verified
                    .basis
                    .iter()
                    .filter(|basis| matches!(basis, Verification::Unknown { .. }))
                    .count();
                notes.push(match unknown {
                    0 => format!("its basis of {} verified too", verified.basis.len()),
                    _ => format!(
                        "{unknown} of its basis of {} signed by Keys this store does not hold",
                        verified.basis.len()
                    ),
                });
            }
            if verified.lapsed {
                notes.push("past the date its issuer gave".to_string());
            }
            if !verified.expired_documents.is_empty() {
                notes.push(format!(
                    "{} document(s) checked now out of date",
                    verified.expired_documents.len()
                ));
            }
            notes.join("; ")
        }
        Ok(Verification::Unknown { keys, .. }) => format!(
            "cannot be checked: signed by {} Key(s) this store does not hold, {}",
            keys.len(),
            keys.iter().map(short).collect::<Vec<_>>().join(", ")
        ),
        Err(error) => format!("does not verify: {error:#}"),
    };
    fields.push(("Verification".to_string(), verdict));
    if let Some(status) = attestation.status() {
        let list = status.list();
        let standing = (|| -> anyhow::Result<String> {
            if storage.get_version(list)?.is_empty() {
                return Ok("its list is not in this store".to_string());
            }
            let object_id = object.object_id();
            Ok(
                match directory::standing(
                    &attestation,
                    object_id,
                    directory::revocation(storage, list, object_id)?.as_ref(),
                ) {
                    Standing::NoList => "no list".to_string(),
                    Standing::Revoked { reason } => {
                        format!("revoked{}", reason.map(|r| format!(": {r}")).unwrap_or_default())
                    }
                    Standing::Good => "good: not on a list its issuer maintains".to_string(),
                    Standing::NotListed => "not listed, on a list kept best effort".to_string(),
                    Standing::UnknownPolicy(policy) => format!(
                        "not listed, under a Policy this browser does not know, {}",
                        short(&policy)
                    ),
                },
            )
        })();
        fields.push((
            "Standing".to_string(),
            standing.unwrap_or_else(|error| format!("unknown: {error:#}")),
        ));
    }
    fields
}

/// JSON with every string inside it which holds a JSON object or array, such as the payload an index entry carries of
/// the record it indexes, replaced by what it holds, so that it is shown as JSON rather than as one quoted line. Other
/// strings, even ones which would parse, e.g. `"123"`, are left as they are.
fn destringify(json: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match json {
        Value::String(text) => {
            let trimmed = text.trim_start();
            if (trimmed.starts_with('{') || trimmed.starts_with('['))
                && let Ok(inner) = serde_json::from_str::<Value>(&text)
            {
                return destringify(inner);
            }
            Value::String(text)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(destringify).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .into_iter()
                .map(|(name, value)| (name, destringify(value)))
                .collect(),
        ),
        other => other,
    }
}

/// A record, turned into text.
fn record_view(record: &Item, keys: &KeyMap, storage: &FileStorage) -> RecordView {
    let value = record.value();
    let mut fields = vec![
        ("Hash key".to_string(), record.hash_key().clone()),
        ("Sort key".to_string(), record.sort_key().clone()),
        ("ID".to_string(), short(value.id())),
    ];
    if let Some(object_id) = value.object_id() {
        fields.push(("Object ID".to_string(), short(object_id)));
    }
    let pretty = |payload: &String| {
        serde_json::from_str::<serde_json::Value>(payload)
            .map(destringify)
            .and_then(|json| serde_json::to_string_pretty(&json))
            .unwrap_or_else(|_| payload.clone())
    };
    let (summary, payload, raw_payload) = match read::<Record>(value.submission()) {
        Ok(submission) => {
            fields.push(("Kind of record".to_string(), submission.typename().to_string()));
            if let Record::Object(object) = &submission {
                fields.push(("Sequence".to_string(), describe_sequence(object.sequence())));
            }
            fields.push(("Security Context".to_string(), short(submission.security_context())));
            fields.push(("Author".to_string(), short(submission.author())));
            fields.push(("Signed at".to_string(), submission.signed_at().to_string()));
            let (payload, raw_payload) = match &submission {
                Record::Object(object) => {
                    if let Some(actor) = object.actor() {
                        fields.push(("Actor".to_string(), short(actor)));
                    }
                    if let Some(sort_key) = object.sort_key() {
                        fields.push(("Application's sort key".to_string(), sort_key.clone()));
                    }
                    fields.push(("Content type".to_string(), object.content_type().clone()));
                    if !object.predecessors().is_empty() {
                        let predecessors: Vec<String> = object.predecessors().iter().map(short).collect();
                        fields.push(("Predecessors".to_string(), predecessors.join(", ")));
                    }
                    (pretty(object.payload()), object.payload().clone())
                }
                Record::Observation(observation) => {
                    fields.push(("Content type".to_string(), observation.content_type().clone()));
                    (pretty(observation.payload()), observation.payload().clone())
                }
                Record::Exception(exception) => {
                    fields.push(("Exception".to_string(), format!("{:?}", exception.kind())));
                    fields.push(("Subject".to_string(), short(exception.subject())));
                    (
                        serde_json::to_string_pretty(&exception).unwrap_or_default(),
                        serde_json::to_string(&exception).unwrap_or_default(),
                    )
                }
            };
            (
                format!(
                    "{} by {} at {}",
                    submission.typename(),
                    short(submission.author()),
                    submission.signed_at()
                ),
                payload,
                raw_payload,
            )
        }
        Err(error) => (format!("unreadable: {error:#}"), String::new(), String::new()),
    };
    fields.push(("Signed by Key".to_string(), short(value.signature().key())));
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
        raw_payload,
        notarisations,
        check: check(record, keys).map(|_| ()).map_err(|error| format!("{error:#}")),
        attestation: if record.hash_key().contains(&format!("/{}/", directory::KIND)) {
            attestation_view(record, keys, storage)
        } else {
            Vec::new()
        },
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

#[cfg(test)]
mod tests {
    use super::*;
    use bruce_db::founding::{Founding, FoundingIds, found};
    use bruce_db::record::{Ed25519Signer, SUITE_1};
    use bruce_db::scalars::Time;

    #[test]
    fn a_founded_domain_shows_its_principals_names_as_attestations() {
        let dir = std::env::temp_dir().join(format!("bruce-db-browser-model-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = BruceId::from_literal("Z-J70-000-000").as_base().unwrap();
        let sub_block_first = BruceId::from_literal("Z-J70-010-000").as_base().unwrap();
        let founding = Founding {
            name: Some("Alice's household".to_string()),
            block: "0000000000000000ZJ70000".to_string(),
            first,
            sub_block: "0000000000000000ZJ7001".to_string(),
            sub_block_first,
            founder_name: "Alice".to_string(),
            device_name: "Alice's laptop".to_string(),
            cipher_suite: SUITE_1,
            now: Time::parse("2026-12-18T10:00:00Z").unwrap(),
        };
        let ids = FoundingIds::new(first, sub_block_first).unwrap();
        let founder = Ed25519Signer::generate(ids.founder_key).unwrap();
        let node = Ed25519Signer::generate(ids.node_key).unwrap();
        let founded = found(&founding, &ids, &founder, &node).unwrap();
        {
            let storage = FileStorage::open(&dir.join(ROOT), &ids.domain).unwrap();
            bruce_db::founding::store_founded(&storage, &founded).unwrap();
        }

        let model = Model::load(&dir).unwrap();
        let directory = model
            .sequences
            .iter()
            .find(|view| view.kind == directory::KIND)
            .unwrap();
        assert_eq!(directory.records.len(), 2);
        for view in &directory.records {
            assert!(view.check.is_ok());
            let field = |name: &str| {
                view.attestation
                    .iter()
                    .find(|(field, _)| field == name)
                    .map(|(_, value)| value)
            };
            assert!(field("displayName").is_some_and(|name| name == "Alice" || name == "Alice's laptop's Node"));
            assert!(
                field("Verification").is_some_and(|verdict| verdict.starts_with("verified, by Keys this store holds"))
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
