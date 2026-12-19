//! Tests' fixtures: Principals with Keys, and records admitted by a Trusted Node, as a store is given them.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use bruce_graphql::bruce_id::BruceId;

use crate::record::{Ed25519Signer, KeyMap, Notary, SUITE_1, Signer, SortKey, submit};
use crate::records::{Item, Key, KeyStatus, KeyUse, Object, Observation, Record};
use crate::scalars::Time;

pub const DOMAIN: BruceId = BruceId::from_literal("Z-J70-000-000");
pub const ALICE: BruceId = BruceId::from_literal("Z-J70-000-001");
pub const NODE: BruceId = BruceId::from_literal("Z-J70-000-002");
pub const BOB: BruceId = BruceId::from_literal("Z-J70-000-003");
pub const SC: BruceId = BruceId::from_literal("Z-J70-000-006");
pub const SEQUENCE: BruceId = BruceId::from_literal("Z-J70-000-007");
const ALICE_KEY: BruceId = BruceId::from_literal("Z-J70-000-008");
const BOB_KEY: BruceId = BruceId::from_literal("Z-J70-000-009");
const NODE_KEY: BruceId = BruceId::from_literal("Z-J70-000-00F");

/// Alice, Bob and their Domain's Trusted Node, each with one signing Key.
pub struct World {
    pub alice: Ed25519Signer,
    pub bob: Ed25519Signer,
    pub node: Ed25519Signer,
    pub keys: KeyMap,
}

impl World {
    pub fn new() -> World {
        let alice = Ed25519Signer::generate(ALICE_KEY).unwrap();
        let bob = Ed25519Signer::generate(BOB_KEY).unwrap();
        let node = Ed25519Signer::generate(NODE_KEY).unwrap();
        let mut keys = HashMap::new();
        for (signer, principal) in [(&alice, ALICE), (&bob, BOB), (&node, NODE)] {
            let key = Key::builder()
                .with_id(*signer.key())
                .with_principal(principal)
                .with_cipher_suite(SUITE_1)
                .with_use(KeyUse::Signing)
                .with_recovery(false)
                .with_public_key(signer.public_key())
                .with_status(KeyStatus::Current)
                .build()
                .unwrap();
            keys.insert(*signer.key(), key);
        }
        World {
            alice,
            bob,
            node,
            keys: KeyMap(keys),
        }
    }

    /// The signer of a Principal's Key.
    pub fn signer(&self, principal: BruceId) -> &Ed25519Signer {
        match principal {
            ALICE => &self.alice,
            BOB => &self.bob,
            _ => &self.node,
        }
    }

    /// A record as the Trusted Node admits it, signed by its Author, an Object's Version at the place `sort` gives.
    pub fn admit(&self, record: &Record, sort: SortKey) -> Item {
        let submit = submit(record, self.signer(*record.author())).unwrap();
        Notary {
            principal: NODE,
            domain: DOMAIN,
            signer: &self.node,
            keys: &self.keys,
            delegations: &crate::delegation::NoDelegations,
        }
        .admit(&submit, "data", &sort, time("2027-01-01T00:00:00Z"))
        .unwrap()
    }
}

pub fn time(text: &str) -> Time {
    Time::parse(text).unwrap()
}

/// A Version of an Object in the test Sequence: its first if `predecessors` is empty, when `id` is its Object ID.
pub fn version(
    id: BruceId,
    object: BruceId,
    predecessors: &[BruceId],
    author: BruceId,
    at: &str,
    text: &str,
) -> Object {
    Object::builder()
        .with_id(id)
        .with_object_id(object)
        .with_predecessors(predecessors.to_vec())
        .with_sequence(SEQUENCE)
        .with_security_context(SC)
        .with_author(author)
        .with_sort_key(at)
        .with_signed_at(time(at))
        .with_content_type("text/plain")
        .with_payload(text)
        .build()
        .unwrap()
}

/// An Observation's record, by its Author, of the value given.
pub fn observation(id: BruceId, author: BruceId, at: &str, value: &str) -> Record {
    Record::Observation(
        Observation::builder()
            .with_id(id)
            .with_security_context(SC)
            .with_author(author)
            .with_signed_at(time(at))
            .with_content_type("application/json")
            .with_payload(value)
            .build()
            .unwrap(),
    )
}

/// A directory of its own for a test, removed when it is dropped.
pub struct TestDir(PathBuf);

impl TestDir {
    pub fn new(name: &str) -> TestDir {
        let dir = std::env::temp_dir().join(format!("bruce-db-storage-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        TestDir(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
