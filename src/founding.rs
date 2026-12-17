//! Founding (domains.md Section 2.4): making a Domain and its first Owner in one operation, on one Trusted Node.
//!
//! The founder writes every record, as Author, and the founding Node admits and notarises each, in the order the design
//! gives: the founder's Keys first, then the Root SC's record, then the Domain's record naming it, then the founder's
//! Principal with its Membership as Admin of the Root SC, and the Node's own Principal, Key, Membership and record with
//! its sub-Block. Every Domain is founded, a trial or a test by a throwaway founder, so there is no unfounded state.
//!
//! Each record is a System Entity in one of bruce-db's indexes ([`Index`]); its payload is the entity's JSON, and its
//! Object ID is the entity's own ID, or, for a Membership or a Node's record, the Compound ID of the two it is of.

use anyhow::{Context, bail, ensure};
use bruce_graphql::bruce_id::{BaseId, BruceId};
use serde::Serialize;
use std::collections::HashMap;

use crate::index::Index;
use crate::record::{Allocator, CountingAllocator, Keys, Notary, Signer, SortKey, submit};
use crate::records::{
    Device, DeviceStatus, Domain, Key, KeyStatus, KeyUse, MemberKind, Membership, MembershipStatus, Node, Permission,
    Principal, PrincipalType, SecurityContext, StoredRecord, Submission,
};
use crate::scalars::Time;

/// What a Founding makes, as the founder chose it.
#[derive(Debug, Clone)]
pub struct Founding {
    /// The Domain's display name.
    pub name: Option<String>,
    /// The Block the Domain holds, as a Prefix in Canonical characters.
    pub block: String,
    /// The Block's first ID, which is the Domain's; the founder is its second and the Root SC its third.
    pub first: BaseId,
    /// The founding Node's sub-Block, as a Prefix in Canonical characters.
    pub sub_block: String,
    /// The sub-Block's first ID, from which the Node names everything else, in order (see [`FoundingIds`]).
    pub sub_block_first: BaseId,
    /// The start date, earlier than the Founding, from which its records are in force, so that data kept before the
    /// Domain existed can be brought in as its own; absent, the Domain starts at its Founding.
    pub since: Option<Time>,
    /// The founder's name.
    pub founder_name: String,
    /// The name of the founder's Device, the machine the Founding is done on.
    pub device_name: String,
    /// The CipherSuite of the Root SC, which the Domain's own records follow, and of the Keys.
    pub cipher_suite: BruceId,
    /// The founding Node's time, which is every record's Version Time.
    pub now: Time,
}

/// The Registry Domain's Block, the Class 10 range `1-000-000-000` to `1-ZZZ-ZZZ-ZZZ`, as a Prefix: sixteen `0`s then
/// `1` (bruce-id.md Section 6.3).
pub const REGISTRY_BLOCK: &str = "00000000000000001";
/// The Registry Domain, the Block's first ID; its first Owner is `1-000-000-001` and its Root SC `1-000-000-002`.
pub const REGISTRY: BruceId = BruceId::from_literal("1-000-000-000");
/// The Registry's Node's sub-Block, `1-000-01X-XXX`, as a Prefix.
pub const REGISTRY_NODE_SUB_BLOCK: &str = "0000000000000000100001";
/// The sub-Block's first ID, from which the Registry's Node names everything else, in order.
pub const REGISTRY_NODE_FIRST: BruceId = BruceId::from_literal("1-000-010-000");

impl Founding {
    /// The Founding of the Registry Domain (registry.md Section 2), at the time given: its IDs are those bruce-id.md
    /// Section 6.3 assigns it, and its Root SC follows Suite 1.
    pub fn registry(founder_name: &str, device_name: &str, since: Option<Time>, now: Time) -> anyhow::Result<Founding> {
        let (Some(first), Some(sub_block_first)) = (REGISTRY.base_id(), REGISTRY_NODE_FIRST.base_id()) else {
            bail!("The Registry's IDs are not Base IDs");
        };
        Ok(Founding {
            name: Some("Bruce ID Registry".to_string()),
            block: REGISTRY_BLOCK.to_string(),
            first,
            sub_block: REGISTRY_NODE_SUB_BLOCK.to_string(),
            sub_block_first,
            since,
            founder_name: founder_name.to_string(),
            device_name: device_name.to_string(),
            cipher_suite: crate::record::SUITE_1,
            now,
        })
    }
}

/// Every ID a Founding assigns, worked out before anything is written, so that the Keys can be made with their IDs
/// and records which name one another can be written in any order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoundingIds {
    /// The Domain: the Block's first ID.
    pub domain: BruceId,
    /// The founder, the first Owner: the Block's second ID.
    pub owner: BruceId,
    /// The Root SC: the Block's third ID.
    pub root_sc: BruceId,
    /// The founding Node's system Principal: the sub-Block's first ID.
    pub node: BruceId,
    /// The Node's signing Key: the sub-Block's second ID.
    pub node_key: BruceId,
    /// The founder's Device, the machine the Founding is done on: the sub-Block's third ID.
    pub device: BruceId,
    /// The founder's signing Key, on that Device: the sub-Block's fourth ID.
    pub founder_key: BruceId,
}

/// The ID `offset` after `first`.
fn nth(first: BaseId, offset: u128) -> anyhow::Result<BruceId> {
    let low = first.low().checked_add(offset).context("The Block has too few IDs")?;
    let id = BaseId::new(first.high(), low).context("The Block has too few IDs")?;
    Ok(BruceId::Base(id))
}

impl FoundingIds {
    /// The IDs of a Founding of the Block and sub-Block whose first IDs are given.
    pub fn new(first: BaseId, sub_block_first: BaseId) -> anyhow::Result<FoundingIds> {
        Ok(FoundingIds {
            domain: nth(first, 0)?,
            owner: nth(first, 1)?,
            root_sc: nth(first, 2)?,
            node: nth(sub_block_first, 0)?,
            node_key: nth(sub_block_first, 1)?,
            device: nth(sub_block_first, 2)?,
            founder_key: nth(sub_block_first, 3)?,
        })
    }
}

/// What a Founding wrote: the records, in the order they were admitted.
#[derive(Debug, Clone)]
pub struct Founded {
    /// The IDs it assigned.
    pub ids: FoundingIds,
    /// Every record, as stored, notarised by the founding Node.
    pub records: Vec<StoredRecord>,
}

/// The Keys a Founding writes, which are in force for the records it writes after them.
struct FoundingKeys(HashMap<BruceId, Key>);

impl Keys for FoundingKeys {
    fn key(&self, id: &BruceId) -> Option<Key> {
        self.0.get(id).cloned()
    }
}

/// One record a Founding writes: which index, of which owner, at which sort key, in which SC, its Object ID, and the
/// entity's JSON, which is the payload.
struct Entry {
    index: Index,
    owner: BruceId,
    sort: SortKey,
    security_context: BruceId,
    object_id: BruceId,
    payload: String,
}

/// An entity's JSON, a record's payload.
fn json<T: Serialize>(entity: &T) -> anyhow::Result<String> {
    serde_json::to_string(entity).context("Unable to write an entity as JSON")
}

/// Founds a Domain: the founder signs every record with its Key, and the founding Node admits and notarises each with
/// its own. The two signers' Key IDs must be those `ids` gives them.
pub fn found(
    founding: &Founding,
    ids: &FoundingIds,
    founder: &dyn Signer,
    node: &dyn Signer,
) -> anyhow::Result<Founded> {
    ensure!(
        *founder.key() == ids.founder_key,
        "The founder's Key is not {}",
        ids.founder_key
    );
    ensure!(*node.key() == ids.node_key, "The Node's Key is not {}", ids.node_key);
    if let Some(since) = founding.since {
        ensure!(
            since.instant() <= founding.now.instant(),
            "The start date {since} is after the Founding"
        );
    }
    let Some(node_base) = ids.node.base_id() else {
        bail!("The Node's ID {} is not a Base ID", ids.node);
    };

    let key = |id: BruceId, principal: BruceId, device: Option<BruceId>, signer: &dyn Signer| {
        let mut builder = Key::builder()
            .with_id(id)
            .with_principal(principal)
            .with_cipher_suite(founding.cipher_suite)
            .with_use(KeyUse::Signing)
            .with_recovery(false)
            .with_public_key(signer.public_key())
            .with_status(KeyStatus::Current);
        if let Some(device) = device {
            builder.set_device(device);
        }
        builder.build().context("Unable to make a Key record")
    };
    let founder_key = key(ids.founder_key, ids.owner, Some(ids.device), founder)?;
    let node_key = key(ids.node_key, ids.node, None, node)?;
    let keys = FoundingKeys(HashMap::from([
        (ids.founder_key, founder_key.clone()),
        (ids.node_key, node_key.clone()),
    ]));

    let root_sc = SecurityContext::builder()
        .with_id(ids.root_sc)
        .with_domain(ids.domain)
        .with_name("Root")
        .with_cipher_suite(founding.cipher_suite)
        .with_encrypted(false)
        .build()
        .context("Unable to make the Root SC's record")?;
    let mut domain = Domain::builder()
        .with_id(ids.domain)
        .with_blocks([founding.block.clone()])
        .with_root_security_context(ids.root_sc);
    if let Some(name) = &founding.name {
        domain.set_name(name.clone());
    }
    if let Some(since) = founding.since {
        domain.set_since(since);
    }
    let domain = domain.build().context("Unable to make the Domain's record")?;
    let principal = |id: BruceId, kind: PrincipalType, name: &str| {
        Principal::builder()
            .with_id(id)
            .with_domain(ids.domain)
            .with_type(kind)
            .with_name(name)
            .build()
            .context("Unable to make a Principal's record")
    };
    let owner = principal(ids.owner, PrincipalType::User, &founding.founder_name)?;
    let node_principal = principal(
        ids.node,
        PrincipalType::System,
        &format!("{}'s Node", founding.device_name),
    )?;
    let device = Device::builder()
        .with_id(ids.device)
        .with_principal(ids.owner)
        .with_name(founding.device_name.clone())
        .with_enrolling(true)
        .with_node(ids.node)
        .with_status(DeviceStatus::Active)
        .build()
        .context("Unable to make the founder's Device")?;
    let membership = |member: BruceId, permissions: &[Permission]| {
        Membership::builder()
            .with_security_context(ids.root_sc)
            .with_member(member)
            .with_member_kind(MemberKind::Principal)
            .with_permissions(permissions.iter().copied())
            .with_status(MembershipStatus::Active)
            .build()
            .context("Unable to make a Membership")
    };
    // A household's defaults: the founder is an Owner, Admin on the Root SC, and reads and writes everything; the
    // Node serves and replicates the Domain.
    let owner_membership = membership(ids.owner, &[Permission::Admin, Permission::Read, Permission::Write])?;
    let node_membership = membership(ids.node, &[Permission::Serve, Permission::Replicate])?;
    let node_record = Node::builder()
        .with_domain(ids.domain)
        .with_principal(ids.node)
        .with_sub_block(founding.sub_block.clone())
        .with_generation(1)
        .build()
        .context("Unable to make the Node's record")?;

    let compound = |first: &BruceId, second: &BruceId| -> anyhow::Result<BruceId> {
        match (first.base_id(), second.base_id()) {
            (Some(first), Some(second)) => Ok(BruceId::Compound { first, second }),
            _ => bail!("{first} and {second} are not both Base IDs"),
        }
    };

    let mut allocator = CountingAllocator::new(node_base, 1);
    let mut notary = Notary {
        principal: ids.node,
        domain: ids.domain,
        signer: node,
        keys: &keys,
        allocator: &mut allocator as &mut dyn Allocator,
    };
    let mut records = Vec::new();
    let mut write = |entry: Entry| -> anyhow::Result<()> {
        let submission = Submission::builder()
            .with_sequence(entry.index.sequence(&entry.owner)?)
            .with_security_context(entry.security_context)
            .with_author(ids.owner)
            .with_actor(ids.device)
            .with_object_id(entry.object_id)
            .with_version_time(founding.now)
            .with_content_type("application/json")
            .with_payload(entry.payload)
            .build()
            .context("Unable to make a submission")?;
        let submit = submit(&submission, founder)?;
        let record = notary
            .admit(&submit, entry.index.kind(), &entry.sort, founding.now)
            .with_context(|| format!("The founding Node refused the record of {}", entry.object_id))?;
        records.push(record);
        Ok(())
    };

    let by_id = |id: &BruceId| SortKey::Entry(id.canonical());
    let one = || SortKey::Entry("-".to_string());
    let entries: [Entry; 10] = [
        Entry {
            index: Index::PrincipalRecord,
            owner: ids.owner,
            sort: by_id(&ids.founder_key),
            security_context: ids.owner,
            object_id: ids.founder_key,
            payload: json(&founder_key)?,
        },
        Entry {
            index: Index::PrincipalRecord,
            owner: ids.node,
            sort: by_id(&ids.node_key),
            security_context: ids.node,
            object_id: ids.node_key,
            payload: json(&node_key)?,
        },
        Entry {
            index: Index::SecurityContextRecord,
            owner: ids.root_sc,
            sort: one(),
            security_context: ids.root_sc,
            object_id: ids.root_sc,
            payload: json(&root_sc)?,
        },
        Entry {
            index: Index::DomainRecord,
            owner: ids.root_sc,
            sort: one(),
            security_context: ids.root_sc,
            object_id: ids.domain,
            payload: json(&domain)?,
        },
        Entry {
            index: Index::PrincipalRecord,
            owner: ids.owner,
            sort: one(),
            security_context: ids.owner,
            object_id: ids.owner,
            payload: json(&owner)?,
        },
        Entry {
            index: Index::PrincipalRecord,
            owner: ids.owner,
            sort: by_id(&ids.device),
            security_context: ids.owner,
            object_id: ids.device,
            payload: json(&device)?,
        },
        Entry {
            index: Index::SecurityContextMemberships,
            owner: ids.root_sc,
            sort: by_id(&ids.owner),
            security_context: ids.root_sc,
            object_id: compound(&ids.root_sc, &ids.owner)?,
            payload: json(&owner_membership)?,
        },
        Entry {
            index: Index::PrincipalRecord,
            owner: ids.node,
            sort: one(),
            security_context: ids.node,
            object_id: ids.node,
            payload: json(&node_principal)?,
        },
        Entry {
            index: Index::SecurityContextMemberships,
            owner: ids.root_sc,
            sort: by_id(&ids.node),
            security_context: ids.root_sc,
            object_id: compound(&ids.root_sc, &ids.node)?,
            payload: json(&node_membership)?,
        },
        Entry {
            index: Index::DomainNodes,
            owner: ids.root_sc,
            sort: by_id(&ids.node),
            security_context: ids.root_sc,
            object_id: compound(&ids.domain, &ids.node)?,
            payload: json(&node_record)?,
        },
    ];
    for entry in entries {
        write(entry)?;
    }
    Ok(Founded { ids: *ids, records })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::{Ed25519Signer, SUITE_1, check, read};
    use crate::records::Submission;

    fn founding(since: Option<&str>) -> (Founding, FoundingIds) {
        let BruceId::Base(first) = BruceId::from_literal("Z-J70-000-000") else {
            unreachable!()
        };
        let BruceId::Base(sub_block_first) = BruceId::from_literal("Z-J70-010-000") else {
            unreachable!()
        };
        let founding = Founding {
            name: Some("Alice's household".to_string()),
            block: "0000000000000000ZJ70000".to_string(),
            first,
            sub_block: "0000000000000000ZJ7001".to_string(),
            sub_block_first,
            since: since.map(|since| Time::parse(since).unwrap()),
            founder_name: "Alice".to_string(),
            device_name: "Alice's laptop".to_string(),
            cipher_suite: SUITE_1,
            now: Time::parse("2026-12-11T10:00:00Z").unwrap(),
        };
        let ids = FoundingIds::new(first, sub_block_first).unwrap();
        (founding, ids)
    }

    #[test]
    fn a_founding_writes_every_record_notarised_and_each_checks() {
        let (founding, ids) = founding(Some("2024-01-01T00:00:00Z"));
        assert_eq!(ids.owner, BruceId::from_literal("Z-J70-000-001"));
        assert_eq!(ids.root_sc, BruceId::from_literal("Z-J70-000-002"));
        let founder = Ed25519Signer::generate(ids.founder_key).unwrap();
        let node = Ed25519Signer::generate(ids.node_key).unwrap();
        let founded = found(&founding, &ids, &founder, &node).unwrap();
        assert_eq!(founded.records.len(), 10);

        let mut keys = HashMap::new();
        for record in &founded.records {
            let submission: Submission = read(record.value().submission()).unwrap();
            if let Ok(key) = serde_json::from_str::<Key>(submission.payload()) {
                keys.insert(*key.id(), key);
            }
        }
        let keys = FoundingKeys(keys);
        for record in &founded.records {
            assert_eq!(
                record.metadata().notarisations().len(),
                1,
                "the founder's records are notarised"
            );
            let submission = check(record, &keys).unwrap();
            assert_eq!(*submission.author(), ids.owner);
            assert!(record.hash_key().starts_with("00000000000000000ZJ70000000/"));
        }

        let domain = founded
            .records
            .iter()
            .find_map(|record| {
                let submission: Submission = read(record.value().submission()).ok()?;
                (*submission.sequence() == Index::DomainRecord.sequence(&ids.root_sc).unwrap())
                    .then(|| serde_json::from_str::<Domain>(submission.payload()).unwrap())
            })
            .unwrap();
        assert_eq!(
            domain.since().map(|since| since.to_string()).as_deref(),
            Some("2024-01-01T00:00:00Z")
        );
        assert_eq!(*domain.root_security_context(), ids.root_sc);
    }

    #[test]
    fn the_registrys_founding_has_the_ids_bruce_id_assigns_it() {
        let founding =
            Founding::registry("Founder", "Laptop", None, Time::parse("2026-12-12T10:00:00Z").unwrap()).unwrap();
        let ids = FoundingIds::new(founding.first, founding.sub_block_first).unwrap();
        assert_eq!(ids.domain, BruceId::from_literal("1-000-000-000"));
        assert_eq!(ids.owner, BruceId::from_literal("1-000-000-001"));
        assert_eq!(ids.root_sc, BruceId::from_literal("1-000-000-002"));
        assert_eq!(ids.node, BruceId::from_literal("1-000-010-000"));
        assert!(
            ids.domain.canonical()[1..].starts_with(REGISTRY_BLOCK),
            "a Prefix leaves out the Type"
        );
        assert!(ids.founder_key.canonical()[1..].starts_with(REGISTRY_NODE_SUB_BLOCK));
    }

    #[test]
    fn a_founding_refuses_a_start_date_after_it_and_keys_not_its_own() {
        let (founding_later, ids) = founding(Some("2027-01-01T00:00:00Z"));
        let founder = Ed25519Signer::generate(ids.founder_key).unwrap();
        let node = Ed25519Signer::generate(ids.node_key).unwrap();
        assert!(found(&founding_later, &ids, &founder, &node).is_err());

        let (founding, ids) = founding(None);
        let stranger = Ed25519Signer::generate(ids.node_key).unwrap();
        assert!(found(&founding, &ids, &stranger, &node).is_err());
    }
}
