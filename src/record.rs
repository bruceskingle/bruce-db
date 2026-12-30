//! The record, from the writer's submission to the record as stored (records.md Sections 2 to 4): composing and signing
//! a submission, and what a Trusted Node checks and adds when it admits one.
//!
//! A submission is a [`Record`]: a Version of an [`Object`], an [`Observation`], or bruce-db's own [`Exception`], its
//! `__typename` first (records.md Section 2.2). Its ID is allocated by the writer's Node, or built from IDs allocated
//! before, so a Trusted Node confirms the IDs and assigns none. Every signed thing is a [`SignedText`], whose bytes are
//! verified as they are and never serialised again (records.md Section 2.5). A Notary's statement is countersigned with
//! the submission's bytes (records.md Section 3.1), so that it is bound to the bytes it is about with no hash of them.
//! Signing goes through [`Signer`], so that the Key Store, which holds the private keys, is the only thing which sees
//! them; verifying looks the Key up through [`Keys`], the Domain's Key records.
//!
//! [`Object`]: crate::records::Object
//! [`Observation`]: crate::records::Observation
//! [`Exception`]: crate::records::Exception

use anyhow::{Context, anyhow, bail, ensure};
use bruce_graphql::bruce_id::{BaseId, BruceId, Index as IdIndex};
use ed25519_dalek::{Signer as _, SigningKey, Verifier as _, VerifyingKey};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::delegation::{Delegations, in_force};
use crate::records::{
    AdmissionKind, Admitted, Item, Key, KeyStatus, KeyUse, Metadata, Notarisation, NotaryStatement, Record, Signature,
    Submit, Version,
};
use crate::scalars::{Bytes, SignedText, Time};

/// Suite 1, `1-000-002-001`: Ed25519 signatures (protection.md Section 3.2).
pub const SUITE_1: BruceId = BruceId::from_literal("1-000-002-001");

/// How far ahead of the admitting Node's clock a signing time may be, for clocks which are a little apart; anything
/// later is the sign of a clock which is wrong, and is refused (perimeters.md Section 4.1, check 5, the margin it
/// recommends). A signed request to a Node is held to it either way (replication.md Section 3.5).
pub const CLOCK_ALLOWANCE: time::Duration = time::Duration::seconds(60);

/// Composes a signed text from a record: one line of compact JSON, as every library writes by default, with no line
/// break (records.md Section 2.5). This is the only time the record is serialised; its bytes are kept from now on.
pub fn compose<T: Serialize>(record: &T) -> anyhow::Result<SignedText> {
    let text = serde_json::to_string(record).context("Unable to write the record as JSON")?;
    SignedText::parse(&text).map_err(|error| anyhow!("The record does not make a signed text: {error}"))
}

/// Reads a signed text as the type its field names, which is the first of the conditions a signed text must meet;
/// the other, no line break, every [`SignedText`] meets already.
pub fn read<T: DeserializeOwned>(text: &SignedText) -> anyhow::Result<T> {
    serde_json::from_str(text.as_str()).with_context(|| format!("The signed text is not a {}", short_name::<T>()))
}

/// The last part of a type's name, e.g. Record, for messages.
fn short_name<T>() -> &'static str {
    let name = std::any::type_name::<T>();
    name.rsplit("::").next().unwrap_or(name)
}

/// Parts framed for signing or hashing together: each preceded by its length in bytes as eight bytes, most significant
/// first, so that no two lists of parts frame to the same bytes (records.md Section 3.1).
pub fn framed(parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(parts.iter().map(|part| part.len() + 8).sum());
    for part in parts {
        out.extend_from_slice(&(part.len() as u64).to_be_bytes());
        out.extend_from_slice(part);
    }
    out
}

/// What a countersignature covers: the submission's bytes followed by the statement's, each framed by its length
/// (records.md Section 3.1).
pub fn countersigned(submission: &SignedText, statement: &SignedText) -> Vec<u8> {
    framed(&[submission.as_bytes(), statement.as_bytes()])
}

/// Something which signs with one of a Principal's Keys: a Key Store, or, in tests, a key held in memory. Only the
/// signer sees the private key.
pub trait Signer {
    /// The ID of the Key it signs with, which the signature names.
    fn key(&self) -> &BruceId;

    /// Signs the bytes: a signed text's, or what a countersignature covers.
    fn sign(&self, bytes: &[u8]) -> anyhow::Result<Signature>;

    /// The Key's public key, its components in its suite's order, as its Key record lists them.
    fn public_key(&self) -> Vec<crate::scalars::PublicKey>;
}

/// A Node's signer for the records it writes as their Author, which gives each a signing time later than the last it
/// gave with its Key (records.md Section 3.2), so that a Key's later record always wins the standard tie-break against
/// its earlier one, and two different records signed by one Key at one time are always a duplicate, never an accident.
pub trait NodeSigner: Signer + Sync {
    /// The signing time of the next record: `now`, or, if that is not after the last it gave, the last plus a
    /// nanosecond.
    fn signing_time(&self, now: Time) -> anyhow::Result<Time>;
}

/// A signer whose signing times strictly increase, from the first it is asked for: after a restart, the Node's clock,
/// which is later than anything it signed before unless the clock was set back.
pub struct MonotonicSigner<S> {
    inner: S,
    last: std::sync::Mutex<Option<time::OffsetDateTime>>,
}

impl<S: Signer> MonotonicSigner<S> {
    /// The signer given, its signing times from now on strictly increasing.
    pub fn new(inner: S) -> MonotonicSigner<S> {
        MonotonicSigner {
            inner,
            last: std::sync::Mutex::new(None),
        }
    }
}

impl<S: Signer> Signer for MonotonicSigner<S> {
    fn key(&self) -> &BruceId {
        self.inner.key()
    }

    fn sign(&self, bytes: &[u8]) -> anyhow::Result<Signature> {
        self.inner.sign(bytes)
    }

    fn public_key(&self) -> Vec<crate::scalars::PublicKey> {
        self.inner.public_key()
    }
}

impl<S: Signer + Send + Sync> NodeSigner for MonotonicSigner<S> {
    fn signing_time(&self, now: Time) -> anyhow::Result<Time> {
        let mut last = self
            .last
            .lock()
            .map_err(|_| anyhow!("The signer's lock was poisoned by a panic"))?;
        let next = match *last {
            Some(last) if now.instant() <= last => last + time::Duration::nanoseconds(1),
            _ => now.instant(),
        };
        *last = Some(next);
        Time::new(next).context("A signing time is not in UTC")
    }
}

/// An Ed25519 key held in memory, which signs as one Key of Suite 1: for tests, and for the Key Store's own use.
pub struct Ed25519Signer {
    key: BruceId,
    signing_key: SigningKey,
}

impl Ed25519Signer {
    /// A signer for the Key with this ID, from its 32 byte seed, which is all of a Suite 1 private key that is kept
    /// (protection.md Section 4.6).
    pub fn from_seed(key: BruceId, seed: &[u8; 32]) -> Ed25519Signer {
        Ed25519Signer {
            key,
            signing_key: SigningKey::from_bytes(seed),
        }
    }

    /// A signer with a new random key, for tests and trials.
    pub fn generate(key: BruceId) -> anyhow::Result<Ed25519Signer> {
        let mut seed = [0u8; 32];
        getrandom::getrandom(&mut seed).map_err(|error| anyhow!("Unable to get randomness for a key: {error}"))?;
        Ok(Ed25519Signer::from_seed(key, &seed))
    }
}

impl Signer for Ed25519Signer {
    fn key(&self) -> &BruceId {
        &self.key
    }

    fn sign(&self, bytes: &[u8]) -> anyhow::Result<Signature> {
        let value = self.signing_key.sign(bytes);
        Signature::builder()
            .with_key(self.key)
            .with_value(Bytes::new(value.to_bytes().to_vec()))
            .build()
            .context("Unable to make the signature")
    }

    /// One component, the Ed25519 public key.
    fn public_key(&self) -> Vec<crate::scalars::PublicKey> {
        vec![crate::scalars::PublicKey::new(
            self.signing_key.verifying_key().to_bytes().to_vec(),
        )]
    }
}

/// Where in its Sequence an Object's Version goes: after the application's sort key, as in an Application Sequence, or
/// at an entry's own key, as in one of bruce-db's indexes (domains.md Section 6), where `-` is the one record of an SC
/// or a Domain. An Observation's and an Exception's place is given by its ID, whatever is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SortKey {
    /// The Object's own sort key, then its ID (backends.md Section 3.3).
    Application,
    /// The entry's key, such as a member's ID.
    Entry(String),
}

/// The Domain's Key records, by ID, as a Node holds them, for checking signatures.
pub trait Keys {
    /// The Key record with this ID, if the Node has it.
    fn key(&self, id: &BruceId) -> Option<Key>;
}

/// Keys held in memory, by ID: those a Founding writes, or those read from a store, see [`KeyMap::from_records`].
#[derive(Debug, Clone, Default)]
pub struct KeyMap(pub std::collections::HashMap<BruceId, Key>);

impl KeyMap {
    /// The Keys among the records given: every Object's Version in a Principal's public records whose payload is a Key.
    pub fn from_records<'a>(records: impl IntoIterator<Item = &'a Item>) -> KeyMap {
        let mut keys = std::collections::HashMap::new();
        for record in records {
            if !record.hash_key().contains("/principal/") {
                continue;
            }
            let Ok(Record::Object(object)) = read::<Record>(record.value().submission()) else {
                continue;
            };
            if let Ok(key) = serde_json::from_str::<Key>(object.payload()) {
                keys.insert(*key.id(), key);
            }
        }
        KeyMap(keys)
    }
}

impl Keys for KeyMap {
    fn key(&self, id: &BruceId) -> Option<Key> {
        self.0.get(id).cloned()
    }
}

/// Checks a signature over bytes: that the Key it names is known, is a current signing Key of the Principal expected,
/// is of a suite this code implements, and that the signature is good.
pub fn verify(keys: &dyn Keys, bytes: &[u8], signature: &Signature, principal: &BruceId) -> anyhow::Result<()> {
    let key = keys
        .key(signature.key())
        .ok_or_else(|| anyhow!("The Key {} is not known", signature.key()))?;
    ensure!(
        key.principal() == principal,
        "The Key {} is not {}'s but {}'s",
        key.id(),
        principal,
        key.principal()
    );
    ensure!(
        *key.r#use() == KeyUse::Signing,
        "The Key {} is not a signing Key",
        key.id()
    );
    ensure!(
        *key.status() == KeyStatus::Current,
        "The Key {} is not current",
        key.id()
    );
    ensure!(
        *key.cipher_suite() == SUITE_1,
        "The Key {} is of the CipherSuite {}, which this code does not implement",
        key.id(),
        key.cipher_suite()
    );
    let [public_key] = key.public_key() else {
        bail!(
            "The Key {} has {} public key components, not Suite 1's one",
            key.id(),
            key.public_key().len()
        );
    };
    let public_key: [u8; 32] = public_key
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("The Key {}'s public key is not 32 bytes", key.id()))?;
    let verifying_key = VerifyingKey::from_bytes(&public_key).context("The Key's public key is not an Ed25519 key")?;
    let value: [u8; 64] = signature
        .value()
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("The signature by {} is not 64 bytes", key.id()))?;
    verifying_key
        .verify(bytes, &ed25519_dalek::Signature::from_bytes(&value))
        .with_context(|| format!("The signature by {} does not verify", key.id()))
}

/// What a writer sends to a Trusted Node (perimeters.md Section 4.1): the submission composed once and signed by the
/// Author, named by its ID.
pub fn submit(record: &Record, signer: &dyn Signer) -> anyhow::Result<Submit> {
    let text = compose(record)?;
    let signature = signer.sign(text.as_bytes())?;
    Submit::builder()
        .with_id(*record.id())
        .with_submission(text)
        .with_signature(signature)
        .build()
        .context("Unable to make the Submit message")
}

/// Allocates the IDs a writer gives the Versions it writes (records.md Section 2.1): Type 1, the Node's Base ID with an
/// Index it allocates, never reused.
pub trait Allocator {
    /// The next ID.
    fn next(&mut self) -> anyhow::Result<BruceId>;
}

/// Allocates IDs from a counter held in memory: for tests and trials, which do not outlive the process. A Node
/// allocates with [`crate::allocator::NodeAllocator`], whose mark is kept in its store, so that no ID is reused after a
/// restart.
pub struct CountingAllocator {
    base: BaseId,
    next: u128,
}

impl CountingAllocator {
    /// An allocator below the Node's Base ID, starting at the Index given.
    pub fn new(base: BaseId, first: u128) -> CountingAllocator {
        CountingAllocator { base, next: first }
    }
}

impl Allocator for CountingAllocator {
    fn next(&mut self) -> anyhow::Result<BruceId> {
        let index = BaseId::from_u128(self.next);
        self.next += 1;
        Ok(BruceId::new_allocated(self.base, index))
    }
}

/// An Indexed ID's Index, as the Canonical form writes it: the characters after the header and the Base ID, which sort
/// as the Index does.
pub(crate) fn index_text(id: &BruceId) -> String {
    id.canonical()[27..].to_string()
}

/// The Sequence and sort key a record is stored at, and its Kind, which its kind and ID decide (backends.md Section
/// 3.3): an Object's Version where its writer put it; an Observation in its Observation Sequence, the Base ID of its
/// ID, at its Index; an Exception in its handler's Domain Exceptions Sequence, at its digest, then its signing Key and
/// time, since every report and resolution of one Exception is kept.
fn place(
    record: &Record,
    kind: &str,
    sort: &SortKey,
    signature: &Signature,
) -> anyhow::Result<(String, BruceId, String)> {
    let id = record.id();
    match record {
        Record::Object(object) => {
            let first = object.object_id() == id;
            ensure!(
                !first || object.predecessors().is_empty(),
                "The first Version of {id} names Predecessors"
            );
            ensure!(
                first || !object.predecessors().is_empty(),
                "A later Version of {} names no Predecessor",
                object.object_id()
            );
            ensure!(
                id.id_type() != 9,
                "The Object's ID {id} is a Type 9 ID, which only an Exception has"
            );
            let sort = match sort {
                SortKey::Application => {
                    let key = object
                        .sort_key()
                        .ok_or_else(|| anyhow!("The Object's Version {id} has no sort key"))?;
                    format!("{key}/{}", id.canonical())
                }
                SortKey::Entry(key) => key.clone(),
            };
            Ok((kind.to_string(), *object.sequence(), sort))
        }
        Record::Observation(_) => {
            let Some(indexed) = id.as_indexed() else {
                bail!("The Observation's ID {id} is not an Indexed ID");
            };
            ensure!(
                id.id_type() != 9,
                "The Observation's ID {id} is a Type 9 ID, which only an Exception has"
            );
            Ok(("data".to_string(), BruceId::new_base(indexed.base_id()), index_text(id)))
        }
        Record::Exception(_) => {
            let Some(indexed) = id.as_indexed() else {
                bail!("The Exception's ID {id} is not a Type 9 ID");
            };
            ensure!(
                matches!(indexed.index(), IdIndex::Sha256(_)),
                "The Exception's ID {id} is not a Type 9 ID"
            );
            Ok((
                "exceptions".to_string(),
                BruceId::new_base(indexed.base_id()),
                format!(
                    "{}/{}/{}",
                    index_text(id),
                    signature.key().canonical(),
                    record.signed_at()
                ),
            ))
        }
    }
}

/// The standard tie-break (records.md Section 6.1) between two records which contend for one place: `Greater` when `a`
/// wins. The later `signedAt` wins, then the lowest Author, the lowest signing Key, the lower submission bytes and the
/// lower signature bytes, so that every Node holding the same records chooses the same one, whatever order they came
/// in. `Equal` only for two copies of one signed record.
pub fn tie_break(a: &Item, b: &Item) -> anyhow::Result<std::cmp::Ordering> {
    let first: Record = read(a.value().submission())?;
    let second: Record = read(b.value().submission())?;
    let (a, b) = (a.value(), b.value());
    Ok(first
        .signed_at()
        .instant()
        .cmp(&second.signed_at().instant())
        .then_with(|| second.author().cmp(first.author()))
        .then_with(|| b.signature().key().cmp(a.signature().key()))
        .then_with(|| b.submission().as_bytes().cmp(a.submission().as_bytes()))
        .then_with(|| b.signature().value().as_slice().cmp(a.signature().value().as_slice())))
}

/// An Object's Object ID, or `None` for an Observation or an Exception, which carry none.
pub fn object_id(record: &Record) -> Option<BruceId> {
    match record {
        Record::Object(object) => Some(*object.object_id()),
        _ => None,
    }
}

/// The Actor a record names beside its Author, if any: the Device the Author wrote from, or a Principal which signed in
/// the Author's name under a Delegation (domains.md Section 3.4). An Exception names none.
pub fn actor(record: &Record) -> Option<BruceId> {
    match record {
        Record::Object(object) => object.actor().copied(),
        Record::Observation(observation) => observation.actor().copied(),
        Record::Exception(_) => None,
    }
}

/// A Trusted Node, as it admits submissions to its Domain: its Principal, its Domain, the signer of its own Key, and
/// the Domain's Keys and Delegations.
pub struct Notary<'a> {
    /// The Node's system Principal.
    pub principal: BruceId,
    /// The Domain the Node is a Trusted Node of.
    pub domain: BruceId,
    /// Signs the Node's Notarisations with its own Key.
    pub signer: &'a dyn Signer,
    /// The Domain's Keys, for the Authors' and Actors' signatures.
    pub keys: &'a dyn Keys,
    /// The Domain's Delegations, for a write an Actor signed in its Author's name.
    pub delegations: &'a dyn Delegations,
}

impl Notary<'_> {
    /// Admits a write (perimeters.md Section 4.1) at the Node's time `now`: checks the submission, places it, and
    /// notarises it, unless the Author is this Node itself (records.md Section 4.2). An Object's Version is stored
    /// under the Kind given, e.g. `data` for an Application Sequence, at the sort key given; an Observation's and an
    /// Exception's place is their ID's.
    ///
    /// The checks here are those of the record itself: its form, that it is the record the message names, its Author's
    /// signature, or, where its Actor signed, the Actor's and a Delegation from the Author in force for the SC, which
    /// the Notarisation names, and its signing time. Whether the Author may write to the Sequence, whether its ID is
    /// the writer's to issue or already held, and every Binding in force, are the Perimeter's, made before this is
    /// called. An error is the reason to give the writer in a Rejected.
    pub fn admit(&self, submit: &Submit, kind: &str, sort: &SortKey, now: Time) -> anyhow::Result<Item> {
        let text = submit.submission();
        let record: Record = read(text)?;
        ensure!(
            record.id() == submit.id(),
            "The submission's ID is {}, not the {} it was sent with",
            record.id(),
            submit.id()
        );
        // The signature is the Author's, which a Device the Author wrote from holds, unless the Key is the named
        // Actor's, who then needs a Delegation from the Author in force for the SC.
        let signer = self.keys.key(submit.signature().key()).map(|key| *key.principal());
        let delegated = match actor(&record) {
            Some(actor) if signer == Some(actor) && actor != *record.author() => {
                let (delegation, granted) = self
                    .delegations
                    .delegation(record.author(), &actor)
                    .ok_or_else(|| anyhow!("{actor} holds no Delegation from {}", record.author()))?;
                in_force(&granted, record.security_context(), now)?;
                verify(self.keys, text.as_bytes(), submit.signature(), &actor)?;
                Some((actor, delegation))
            }
            _ => {
                verify(self.keys, text.as_bytes(), submit.signature(), record.author())?;
                None
            }
        };
        ensure!(
            record.signed_at().instant() <= now.instant() + CLOCK_ALLOWANCE,
            "The signing time {} is later than this Node's time {now}",
            record.signed_at()
        );
        let (kind, sequence, sort_key) = place(&record, kind, sort, submit.signature())?;
        let id = *record.id();
        let object_id = object_id(&record);

        let own = *record.author() == self.principal && delegated.is_none();
        let mut notarisations = Vec::new();
        if !own {
            let mut admitted = Admitted::builder()
                .with_kind(AdmissionKind::Write)
                .with_author(*record.author());
            if let Some((actor, delegation)) = delegated {
                admitted.set_actor(actor);
                admitted.set_delegation(delegation);
            }
            let admitted = admitted.build().context("Unable to make what was admitted")?;
            let mut statement = NotaryStatement::builder()
                .with_notary(self.principal)
                .with_domain(self.domain)
                .with_time(now)
                .with_id(id)
                .with_admitted(admitted);
            if let Some(object_id) = object_id {
                statement.set_object_id(object_id);
            }
            let statement = compose(&statement.build().context("Unable to make the Notary's statement")?)?;
            let signature = self.signer.sign(&countersigned(text, &statement))?;
            notarisations.push(
                Notarisation::builder()
                    .with_statement(statement)
                    .with_signature(signature)
                    .build()
                    .context("Unable to make the Notarisation")?,
            );
        }

        let mut version = Version::builder()
            .with_id(id)
            .with_submission(text.clone())
            .with_signature(submit.signature().clone());
        if let Some(object_id) = object_id {
            version.set_object_id(object_id);
        }
        let metadata = Metadata::builder()
            .with_node_id(self.principal)
            .with_notarisations(notarisations)
            .build()
            .context("Unable to make the metadata")?;
        Item::builder()
            .with_hash_key(hash_key(&self.domain, &kind, &sequence))
            .with_sort_key(sort_key)
            .with_value(version.build().context("Unable to make the Version")?)
            .with_metadata(metadata)
            .build()
            .context("Unable to make the stored record")
    }
}

/// A record's hash key, `<owning Domain>/<Kind>/<Sequence ID>`, each ID in the Canonical form, the owning Domain being
/// the one whose SC the record is in (records.md Section 8).
pub fn hash_key(domain: &BruceId, kind: &str, sequence: &BruceId) -> String {
    format!("{}/{kind}/{}", domain.canonical(), sequence.canonical())
}

/// Checks a stored record as any Node or reader can, from its bytes and the Keys alone: that it is the record its value
/// names, that the Author signed it, or its Actor where the first Notarisation says the Actor was admitted under a
/// Delegation from the Author, and that each Notarisation is countersigned by its Notary over the submission and its
/// statement, names this record and carries the signature before it. Gives the submission, read.
///
/// A delegated write's authority rests on that Notarisation: the Notary checked the Delegation when it admitted the
/// record, and a reader trusts its word as it trusts the Notary's Key, without holding the Delegation itself.
pub fn check(record: &Item, keys: &dyn Keys) -> anyhow::Result<Record> {
    let value = record.value();
    let text = value.submission();
    let submission: Record = read(text)?;
    ensure!(
        submission.id() == value.id() && object_id(&submission).as_ref() == value.object_id(),
        "The record's identifiers are not its submission's"
    );
    let delegated = match (actor(&submission), record.metadata().notarisations().first()) {
        (Some(actor), Some(first)) => {
            let statement: NotaryStatement = read(first.statement())?;
            let admitted = statement.admitted();
            (admitted.actor() == Some(&actor) && admitted.delegation().is_some()).then_some(actor)
        }
        _ => None,
    };
    let signer = delegated.unwrap_or(*submission.author());
    verify(keys, text.as_bytes(), value.signature(), &signer)?;
    let mut previous: Option<&Signature> = None;
    for notarisation in record.metadata().notarisations() {
        let statement: NotaryStatement = read(notarisation.statement())?;
        verify(
            keys,
            &countersigned(text, notarisation.statement()),
            notarisation.signature(),
            statement.notary(),
        )?;
        ensure!(
            statement.id() == value.id() && statement.object_id() == value.object_id(),
            "A Notarisation by {} names another Version",
            statement.notary()
        );
        let expected = previous.map(|signature| signature.value());
        ensure!(
            statement.previous() == expected,
            "A Notarisation by {} does not carry the signature before it",
            statement.notary()
        );
        previous = Some(notarisation.signature());
    }
    Ok(submission)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::{KeyBuilder, Object, Observation};
    use std::collections::HashMap;

    const DOMAIN: BruceId = BruceId::from_literal("Z-J70-000-000");
    const ALICE: BruceId = BruceId::from_literal("Z-J70-000-001");
    const NODE: BruceId = BruceId::from_literal("Z-J70-000-002");
    const ALICE_KEY: BruceId = BruceId::from_literal("Z-J70-000-008");
    const NODE_KEY: BruceId = BruceId::from_literal("Z-J70-000-00F");
    const SC: BruceId = BruceId::from_literal("Z-J70-000-006");
    const SEQUENCE: BruceId = BruceId::from_literal("Z-J70-000-007");

    fn key_record(signer: &Ed25519Signer, principal: BruceId) -> KeyBuilder {
        Key::builder()
            .with_id(*signer.key())
            .with_principal(principal)
            .with_cipher_suite(SUITE_1)
            .with_use(KeyUse::Signing)
            .with_recovery(false)
            .with_public_key(signer.public_key())
            .with_status(KeyStatus::Current)
    }

    fn time(text: &str) -> Time {
        Time::parse(text).unwrap()
    }

    struct World {
        alice: Ed25519Signer,
        node: Ed25519Signer,
        keys: KeyMap,
        allocator: CountingAllocator,
    }

    fn world() -> World {
        let alice = Ed25519Signer::generate(ALICE_KEY).unwrap();
        let node = Ed25519Signer::generate(NODE_KEY).unwrap();
        let mut keys = HashMap::new();
        keys.insert(ALICE_KEY, key_record(&alice, ALICE).build().unwrap());
        keys.insert(NODE_KEY, key_record(&node, NODE).build().unwrap());
        let Some(base) = NODE.as_base() else { unreachable!() };
        World {
            alice,
            node,
            keys: KeyMap(keys),
            allocator: CountingAllocator::new(base, 1),
        }
    }

    /// A chat message's first Version, its ID the writer's.
    fn message(world: &mut World, author: BruceId) -> Record {
        let id = world.allocator.next().unwrap();
        Record::Object(
            Object::builder()
                .with_id(id)
                .with_object_id(id)
                .with_predecessors(Vec::<BruceId>::new())
                .with_sequence(SEQUENCE)
                .with_security_context(SC)
                .with_author(author)
                .with_sort_key("2026-12-04T09:15:30Z")
                .with_signed_at(time("2026-12-04T09:15:30.112Z"))
                .with_content_type("application/json")
                .with_payload(r#"{"text":"Hi Bob, are you free at 3?"}"#)
                .build()
                .unwrap(),
        )
    }

    fn admit(world: &World, submit: &Submit, now: &str) -> anyhow::Result<Item> {
        Notary {
            principal: NODE,
            domain: DOMAIN,
            signer: &world.node,
            keys: &world.keys,
            delegations: &crate::delegation::NoDelegations,
        }
        .admit(submit, "data", &SortKey::Application, time(now))
    }

    #[test]
    fn a_nodes_signing_times_strictly_increase_whatever_its_clock_says() {
        let signer = MonotonicSigner::new(Ed25519Signer::generate(BruceId::from_literal("Z-J70-000-00F")).unwrap());
        let at = |text: &str| Time::parse(text).unwrap();
        let first = signer.signing_time(at("2027-01-01T00:00:00Z")).unwrap();
        assert_eq!(first, at("2027-01-01T00:00:00Z"), "from the clock, at first");
        let same = signer.signing_time(at("2027-01-01T00:00:00Z")).unwrap();
        assert_eq!(same.instant() - first.instant(), time::Duration::nanoseconds(1));
        let back = signer.signing_time(at("2026-12-31T23:59:00Z")).unwrap();
        assert_eq!(
            back.instant() - same.instant(),
            time::Duration::nanoseconds(1),
            "a clock set back"
        );
        let later = signer.signing_time(at("2027-01-01T00:00:05Z")).unwrap();
        assert_eq!(later, at("2027-01-01T00:00:05Z"), "the clock again once it is ahead");
    }

    #[test]
    fn a_submission_is_admitted_notarised_and_checks() {
        let mut world = world();
        let record = message(&mut world, ALICE);
        let submit = submit(&record, &world.alice).unwrap();
        let stored = admit(&world, &submit, "2026-12-04T09:15:31.204Z").unwrap();
        assert_eq!(stored.value().object_id(), Some(stored.value().id()), "a first Version");
        assert_eq!(stored.metadata().notarisations().len(), 1);
        assert_eq!(*check(&stored, &world.keys).unwrap().author(), ALICE);
        assert!(stored.hash_key().ends_with("/data/00000000000000000ZJ70000007"));
        assert!(stored.sort_key().starts_with("2026-12-04T09:15:30Z/1"));

        // The record as written and read again still checks, since every signed thing is kept as its bytes.
        let text = serde_json::to_string(&stored).unwrap();
        let read: Item = serde_json::from_str(&text).unwrap();
        check(&read, &world.keys).unwrap();
    }

    #[test]
    fn an_observation_is_stored_at_the_place_its_id_gives() {
        let world = world();
        let series = BaseId::from_u128(0x3f138000000a8);
        let id = BruceId::new_seconds(series, 1796303885);
        let observation = Record::Observation(
            Observation::builder()
                .with_id(id)
                .with_security_context(SC)
                .with_author(ALICE)
                .with_signed_at(time("2026-12-03T13:18:05.412Z"))
                .with_content_type("application/json")
                .with_payload(r#"{"percentage":74.5}"#)
                .build()
                .unwrap(),
        );
        let submit = submit(&observation, &world.alice).unwrap();
        let stored = admit(&world, &submit, "2026-12-03T13:18:06Z").unwrap();
        assert!(stored.hash_key().ends_with("/data/00000000000000000ZJ70000058"));
        assert_eq!(stored.sort_key(), "8000001NJ2V0D");
        assert_eq!(stored.value().object_id(), None);
        check(&stored, &world.keys).unwrap();
    }

    #[test]
    fn a_record_its_own_node_wrote_has_no_notarisation() {
        let mut world = world();
        let record = message(&mut world, NODE);
        let submit = submit(&record, &world.node).unwrap();
        let stored = admit(&world, &submit, "2026-12-04T09:15:31Z").unwrap();
        assert!(stored.metadata().notarisations().is_empty());
        check(&stored, &world.keys).unwrap();
    }

    #[test]
    fn a_submission_is_refused_if_its_id_signature_or_time_is_wrong() {
        let mut world = world();
        let record = message(&mut world, ALICE);
        let good = submit(&record, &world.alice).unwrap();

        let other = world.allocator.next().unwrap();
        let wrong_id = good.to_builder().with_id(other).build().unwrap();
        let error = admit(&world, &wrong_id, "2026-12-04T09:15:31Z").unwrap_err();
        assert!(format!("{error:#}").contains("not the"), "{error:#}");

        // Signed by the Node's Key, which is not Alice's.
        let wrong_signer = submit(&record, &world.node).unwrap();
        let error = admit(&world, &wrong_signer, "2026-12-04T09:15:31Z").unwrap_err();
        assert!(format!("{error:#}").contains("is not"), "{error:#}");

        // The text changed after signing.
        let altered = SignedText::parse(&good.submission().as_str().replace("free at 3", "free at 4")).unwrap();
        let altered = good.to_builder().with_submission(altered).build().unwrap();
        let error = admit(&world, &altered, "2026-12-04T09:15:31Z").unwrap_err();
        assert!(format!("{error:#}").contains("does not verify"), "{error:#}");

        // Signed more than the allowance after the Node's clock.
        let error = admit(&world, &good, "2026-12-04T09:10:00Z").unwrap_err();
        assert!(format!("{error:#}").contains("later than"), "{error:#}");
    }

    #[test]
    fn a_notarisation_moved_to_another_record_fails_its_check() {
        let mut world = world();
        let first = message(&mut world, ALICE);
        let second = message(&mut world, ALICE);
        let first = admit(&world, &submit(&first, &world.alice).unwrap(), "2026-12-04T09:15:31Z").unwrap();
        let second = admit(&world, &submit(&second, &world.alice).unwrap(), "2026-12-04T09:15:32Z").unwrap();
        // The first record's Notarisation on the second's value: it names, and was countersigned over, another.
        let moved = second
            .to_builder()
            .with_metadata(first.metadata().clone())
            .build()
            .unwrap();
        assert!(check(&moved, &world.keys).is_err());
    }
}
