//! The record, from the Author's submission to the record as stored (records.md Sections 2 to 4): composing and signing
//! a submission, its Content Hash, and what a Trusted Node checks and adds when it admits one.
//!
//! Every signed thing is a [`SignedText`], whose bytes are hashed and verified as they are and never serialised again
//! (records.md Section 2.5). Signing goes through [`Signer`], so that the Key Store, which holds the private keys, is
//! the only thing which sees them; verifying looks the Key up through [`Keys`], the Domain's Key records.

use anyhow::{Context, anyhow, bail, ensure};
use bruce_graphql::bruce_id::{BaseId, BruceId};
use ed25519_dalek::{Signer as _, SigningKey, Verifier as _, VerifyingKey};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha512};

use crate::records::{
    AdmissionKind, Admitted, Key, KeyStatus, KeyUse, Metadata, Notarisation, NotaryStatement, Signature, StoredRecord,
    Submission, Submit, Version,
};
use crate::scalars::{Bytes, SignedText, Time};

/// Suite 1, `1-000-002-001`: Ed25519 signatures and Type 5, SHA-512, Content Hashes (protection.md Section 3.2).
pub const SUITE_1: BruceId = BruceId::from_literal("1-000-002-001");

/// How far ahead of the admitting Node's clock a Version Time may be, for clocks which are a little apart; anything
/// later is refused, so that no writer wins every record for ever with a Version dated far ahead (records.md Section
/// 3.2).
pub const CLOCK_ALLOWANCE: time::Duration = time::Duration::seconds(60);

/// The Content Hash of a signed text's bytes (records.md Section 2.5): the Hash ID of the Type the CipherSuite names,
/// Type 5, SHA-512, for Suites 1 and 3.
pub fn content_hash(text: &SignedText) -> BruceId {
    BruceId::Sha512(Sha512::digest(text.as_bytes()).into())
}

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

/// The last part of a type's name, e.g. Submission, for messages.
fn short_name<T>() -> &'static str {
    let name = std::any::type_name::<T>();
    name.rsplit("::").next().unwrap_or(name)
}

/// Something which signs with one of a Principal's Keys: a Key Store, or, in tests, a key held in memory. Only the
/// signer sees the private key.
pub trait Signer {
    /// The ID of the Key it signs with, which the signature names.
    fn key(&self) -> &BruceId;

    /// Signs the text's bytes.
    fn sign(&self, text: &SignedText) -> anyhow::Result<Signature>;

    /// The Key's public key, its components in its suite's order, as its Key record lists them.
    fn public_key(&self) -> Vec<crate::scalars::PublicKey>;
}

/// An Ed25519 key held in memory, which signs as one Key of Suite 1: for tests, and until the Key Store is built.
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

    fn sign(&self, text: &SignedText) -> anyhow::Result<Signature> {
        let value = self.signing_key.sign(text.as_bytes());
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

/// Where in its Sequence a record goes: by its Version Time, as in an Application Sequence, or at an entry's own key,
/// as in one of bruce-db's indexes (domains.md Section 6), where `-` is the one record of an SC or a Domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SortKey {
    /// The Version Time, then the Absolute ID.
    ByTime,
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
    /// The Keys among the records given: every record in a Principal's record index whose payload is a Key.
    pub fn from_records<'a>(records: impl IntoIterator<Item = &'a StoredRecord>) -> KeyMap {
        let mut keys = std::collections::HashMap::new();
        for record in records {
            if !record.hash_key().contains("/principal/") {
                continue;
            }
            let Ok(submission) = read::<Submission>(record.value().submission()) else {
                continue;
            };
            if let Ok(key) = serde_json::from_str::<Key>(submission.payload()) {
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

/// Checks a signature over a text: that the Key it names is known, is a current signing Key of the Principal
/// expected, is of a suite this code implements, and that the signature is good.
pub fn verify(keys: &dyn Keys, text: &SignedText, signature: &Signature, principal: &BruceId) -> anyhow::Result<()> {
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
        .verify(text.as_bytes(), &ed25519_dalek::Signature::from_bytes(&value))
        .with_context(|| format!("The signature by {} does not verify", key.id()))
}

/// What the Author's Client sends to a Trusted Node (perimeters.md Section 4.1): the submission composed once and signed
/// by the Author, named by its Content Hash.
pub fn submit(submission: &Submission, signer: &dyn Signer) -> anyhow::Result<Submit> {
    let text = compose(submission)?;
    let signature = signer.sign(&text)?;
    Submit::builder()
        .with_content_hash(content_hash(&text))
        .with_submission(text)
        .with_signature(signature)
        .build()
        .context("Unable to make the Submit message")
}

/// Allocates the Absolute IDs a Trusted Node gives the Versions it admits (records.md Section 2.1): Type 1, the Node's
/// Base ID with a Suffix it allocates, never reused.
pub trait Allocator {
    /// The next Absolute ID.
    fn next(&mut self) -> anyhow::Result<BruceId>;
}

/// Allocates Absolute IDs from a counter held in memory: for tests and trials, which do not outlive the process. A
/// store allocates from its generation and Journal number, so that no ID is reused after a restart.
pub struct CountingAllocator {
    base: BaseId,
    next: u128,
}

impl CountingAllocator {
    /// An allocator below the Node's Base ID, starting at the Suffix given.
    pub fn new(base: BaseId, first: u128) -> CountingAllocator {
        CountingAllocator { base, next: first }
    }
}

impl Allocator for CountingAllocator {
    fn next(&mut self) -> anyhow::Result<BruceId> {
        let suffix = BaseId::from_u128(self.next);
        self.next += 1;
        Ok(BruceId::Suffixed {
            base: self.base,
            suffix,
        })
    }
}

/// A Trusted Node, as it admits submissions to its Domain: its Principal, its Domain, the signer of its own Key, the
/// Domain's Keys and its allocator of Absolute IDs.
pub struct Notary<'a> {
    /// The Node's system Principal.
    pub principal: BruceId,
    /// The Domain the Node is a Trusted Node of.
    pub domain: BruceId,
    /// Signs the Node's Notarisations with its own Key.
    pub signer: &'a dyn Signer,
    /// The Domain's Keys, for the Authors' signatures.
    pub keys: &'a dyn Keys,
    /// Allocates the Absolute IDs it assigns.
    pub allocator: &'a mut dyn Allocator,
}

impl Notary<'_> {
    /// Admits a write (perimeters.md Section 4.1) at the Node's time `now`, as a record of the Kind given, e.g. `data`
    /// for an Application Sequence, at the sort key given: checks the submission, assigns its Absolute ID and, for a first Version of a made
    /// Object, its Object ID, and notarises it, unless the Author is this Node itself (records.md Section 4.2).
    ///
    /// The checks here are those of the record itself: its Content Hash, its form, its Author's signature and its
    /// Version Time. Whether the Author may write to the Sequence, and every Binding in force, are the Perimeter's,
    /// made before this is called. An error is the reason to give the Client in a Rejected.
    pub fn admit(&mut self, submit: &Submit, kind: &str, sort: &SortKey, now: Time) -> anyhow::Result<StoredRecord> {
        let text = submit.submission();
        let hash = content_hash(text);
        ensure!(
            hash == *submit.content_hash(),
            "The submission's Content Hash is {hash}, not the {} it was sent with",
            submit.content_hash()
        );
        let submission: Submission = read(text)?;
        // The signature is checked against the Author's Keys, which a Device the Author wrote from holds. A write signed
        // by a Principal acting under a Delegation is therefore refused until Delegations are checked.
        verify(self.keys, text, submit.signature(), submission.author())?;
        ensure!(
            submission.version_time().instant() <= now.instant() + CLOCK_ALLOWANCE,
            "The Version Time {} is later than this Node's time {now}",
            submission.version_time()
        );

        let absolute_id = self.allocator.next()?;
        let object_id = submission.object_id().copied().unwrap_or(absolute_id);
        let own = *submission.author() == self.principal;
        let mut notarisations = Vec::new();
        if !own {
            let admitted = Admitted::builder()
                .with_kind(AdmissionKind::Write)
                .with_author(*submission.author())
                .build()
                .context("Unable to make what was admitted")?;
            let statement = NotaryStatement::builder()
                .with_notary(self.principal)
                .with_domain(self.domain)
                .with_time(now)
                .with_absolute_id(absolute_id)
                .with_object_id(object_id)
                .with_content_hash(hash)
                .with_admitted(admitted)
                .build()
                .context("Unable to make the Notary's statement")?;
            let statement = compose(&statement)?;
            let signature = self.signer.sign(&statement)?;
            notarisations.push(
                Notarisation::builder()
                    .with_statement(statement)
                    .with_signature(signature)
                    .build()
                    .context("Unable to make the Notarisation")?,
            );
        }

        let version = Version::builder()
            .with_absolute_id(absolute_id)
            .with_object_id(object_id)
            .with_submission(text.clone())
            .with_signature(submit.signature().clone())
            .build()
            .context("Unable to make the Version")?;
        let metadata = Metadata::builder()
            .with_content_hash(hash)
            .with_node_id(self.principal)
            .with_notarisations(notarisations)
            .build()
            .context("Unable to make the metadata")?;
        StoredRecord::builder()
            .with_hash_key(hash_key(&self.domain, kind, submission.sequence()))
            .with_sort_key(match sort {
                SortKey::ByTime => sort_key(submission.version_time(), &absolute_id),
                SortKey::Entry(key) => key.clone(),
            })
            .with_value(version)
            .with_metadata(metadata)
            .build()
            .context("Unable to make the stored record")
    }
}

/// A record's hash key, `<Domain of origin>/<Kind>/<Sequence ID>`, each ID in the Canonical form (records.md Section
/// 8).
pub fn hash_key(domain: &BruceId, kind: &str, sequence: &BruceId) -> String {
    format!("{}/{kind}/{}", domain.canonical(), sequence.canonical())
}

/// A record's sort key, its Version Time, then its Absolute ID in the Canonical form, so that a Sequence is in time
/// order (record-types.md Section 3.5).
pub fn sort_key(version_time: &Time, absolute_id: &BruceId) -> String {
    format!("{version_time}/{}", absolute_id.canonical())
}

/// Checks a stored record as any Node or reader can, from its bytes and the Keys alone: that its Content Hash is that
/// of its submission, that the Author signed it, and that each Notarisation is signed by its Notary, names this
/// Version and carries the signature before it. Gives the submission, read.
pub fn check(record: &StoredRecord, keys: &dyn Keys) -> anyhow::Result<Submission> {
    let value = record.value();
    let text = value.submission();
    let hash = content_hash(text);
    ensure!(
        hash == *record.metadata().content_hash(),
        "The record's Content Hash is {}, but its submission's is {hash}",
        record.metadata().content_hash()
    );
    let submission: Submission = read(text)?;
    verify(keys, text, value.signature(), submission.author())?;
    let mut previous: Option<&Signature> = None;
    for notarisation in record.metadata().notarisations() {
        let statement: NotaryStatement = read(notarisation.statement())?;
        verify(
            keys,
            notarisation.statement(),
            notarisation.signature(),
            statement.notary(),
        )?;
        ensure!(
            *statement.absolute_id() == *value.absolute_id() && *statement.object_id() == *value.object_id(),
            "A Notarisation by {} names another Version",
            statement.notary()
        );
        ensure!(
            *statement.content_hash() == hash,
            "A Notarisation by {} names other content",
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
    use crate::records::KeyBuilder;
    use std::collections::HashMap;

    const DOMAIN: BruceId = BruceId::from_literal("Z-J70-000-000");
    const ALICE: BruceId = BruceId::from_literal("Z-J70-000-001");
    const NODE: BruceId = BruceId::from_literal("Z-J70-000-002");
    const ALICE_KEY: BruceId = BruceId::from_literal("Z-J70-000-008");
    const NODE_KEY: BruceId = BruceId::from_literal("Z-J70-000-00F");
    const SC: BruceId = BruceId::from_literal("Z-J70-000-006");
    const SEQUENCE: BruceId = BruceId::from_literal("Z-J70-000-007");

    /// Keys held in a map, as a Node's would be.
    struct MapKeys(HashMap<BruceId, Key>);

    impl Keys for MapKeys {
        fn key(&self, id: &BruceId) -> Option<Key> {
            self.0.get(id).cloned()
        }
    }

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

    fn submission(author: BruceId) -> Submission {
        Submission::builder()
            .with_sequence(SEQUENCE)
            .with_security_context(SC)
            .with_author(author)
            .with_version_time(time("2026-12-04T09:15:30Z"))
            .with_content_type("application/json")
            .with_payload(r#"{"text":"Hi Bob, are you free at 3?"}"#)
            .build()
            .unwrap()
    }

    struct World {
        alice: Ed25519Signer,
        node: Ed25519Signer,
        keys: MapKeys,
        allocator: CountingAllocator,
    }

    fn world() -> World {
        let alice = Ed25519Signer::generate(ALICE_KEY).unwrap();
        let node = Ed25519Signer::generate(NODE_KEY).unwrap();
        let mut keys = HashMap::new();
        keys.insert(ALICE_KEY, key_record(&alice, ALICE).build().unwrap());
        keys.insert(NODE_KEY, key_record(&node, NODE).build().unwrap());
        let BruceId::Base(base) = NODE else { unreachable!() };
        World {
            alice,
            node,
            keys: MapKeys(keys),
            allocator: CountingAllocator::new(base, 1),
        }
    }

    fn admit(world: &mut World, submit: &Submit, now: &str) -> anyhow::Result<StoredRecord> {
        Notary {
            principal: NODE,
            domain: DOMAIN,
            signer: &world.node,
            keys: &world.keys,
            allocator: &mut world.allocator,
        }
        .admit(submit, "data", &SortKey::ByTime, time(now))
    }

    #[test]
    fn a_submission_is_admitted_notarised_and_checks() {
        let mut world = world();
        let submit = submit(&submission(ALICE), &world.alice).unwrap();
        let record = admit(&mut world, &submit, "2026-12-04T09:15:31.204Z").unwrap();
        assert_eq!(
            record.value().object_id(),
            record.value().absolute_id(),
            "a first Version of a made Object"
        );
        assert_eq!(record.metadata().notarisations().len(), 1);
        assert_eq!(*check(&record, &world.keys).unwrap().author(), ALICE);
        assert!(record.hash_key().ends_with("/data/00000000000000000ZJ70000007"));
        assert!(record.sort_key().starts_with("2026-12-04T09:15:30Z/"));

        // The record as written and read again still checks, since every signed thing is kept as its bytes.
        let text = serde_json::to_string(&record).unwrap();
        let read: StoredRecord = serde_json::from_str(&text).unwrap();
        check(&read, &world.keys).unwrap();
    }

    #[test]
    fn a_record_its_own_node_wrote_has_no_notarisation() {
        let mut world = world();
        let submit = submit(&submission(NODE), &world.node).unwrap();
        let record = admit(&mut world, &submit, "2026-12-04T09:15:31Z").unwrap();
        assert!(record.metadata().notarisations().is_empty());
        check(&record, &world.keys).unwrap();
    }

    #[test]
    fn a_submission_is_refused_if_its_hash_signature_or_time_is_wrong() {
        let mut world = world();
        let good = submit(&submission(ALICE), &world.alice).unwrap();

        let wrong_hash = good
            .to_builder()
            .with_content_hash(content_hash(&SignedText::parse("{}").unwrap()))
            .build()
            .unwrap();
        let error = admit(&mut world, &wrong_hash, "2026-12-04T09:15:31Z").unwrap_err();
        assert!(format!("{error:#}").contains("Content Hash"), "{error:#}");

        // Signed by the Node's Key, which is not Alice's.
        let wrong_signer = submit(&submission(ALICE), &world.node).unwrap();
        let error = admit(&mut world, &wrong_signer, "2026-12-04T09:15:31Z").unwrap_err();
        assert!(format!("{error:#}").contains("is not"), "{error:#}");

        // The text changed after signing, with its hash made to match.
        let altered = SignedText::parse(&good.submission().as_str().replace("free at 3", "free at 4")).unwrap();
        let altered = good
            .to_builder()
            .with_content_hash(content_hash(&altered))
            .with_submission(altered)
            .build()
            .unwrap();
        let error = admit(&mut world, &altered, "2026-12-04T09:15:31Z").unwrap_err();
        assert!(format!("{error:#}").contains("does not verify"), "{error:#}");

        // Dated more than the allowance after the Node's clock.
        let error = admit(&mut world, &good, "2026-12-04T09:10:00Z").unwrap_err();
        assert!(format!("{error:#}").contains("later than"), "{error:#}");
    }

    #[test]
    fn a_stored_record_altered_after_admission_fails_its_check() {
        let mut world = world();
        let submit = submit(&submission(ALICE), &world.alice).unwrap();
        let record = admit(&mut world, &submit, "2026-12-04T09:15:31Z").unwrap();
        let BruceId::Suffixed { base, .. } = *record.value().absolute_id() else {
            unreachable!()
        };
        let moved = record
            .to_builder()
            .with_value(
                record
                    .value()
                    .to_builder()
                    .with_absolute_id(BruceId::Suffixed {
                        base,
                        suffix: BaseId::from_u128(99),
                    })
                    .build()
                    .unwrap(),
            )
            .build()
            .unwrap();
        let error = check(&moved, &world.keys).unwrap_err();
        assert!(format!("{error:#}").contains("names another Version"), "{error:#}");
    }
}
