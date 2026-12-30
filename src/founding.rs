//! Founding (domains.md Section 2.4): making a Domain and its first Owner in one operation, on one Trusted Node.
//!
//! The founder writes every record, as Author, and the founding Node admits and notarises each, in the order the design
//! gives: the founder's Keys first, then the Root SC's and the Public SC's records, then the Domain's record naming
//! them, then the founder's Principal with its Membership as Admin of the Root SC and its own SC (domains.md Section
//! 3.3), and the Node's own Principal, Key, SC, Membership and record with its sub-Block. Every Principal's public
//! records, its record, Keys and Devices, are in the Public SC (domains.md Section 4.9), and its name is said there in
//! the Public SC's directory: the founder's in its DirectoryInfo, and the Node's by the founder (domains.md Section
//! 3.6). Every Domain is founded, a trial or a test by a throwaway founder, so there is no unfounded state. Beside each
//! record an index lists by an IndexEntry (domains.md Section 6), the Node writes the entry straight after it, as the
//! Perimeter does later, so that a founded Domain's indexes are as complete as any other's.
//!
//! Each record is the first Version of an Object, a System Entity in one of bruce-db's indexes ([`Index`]); its payload
//! is the entity's JSON, and its ID, which is its Object ID, is the entity's own, or, for a Membership or a Node's
//! record, the Compound ID of the two it is of. Each is in force from the time it is admitted, as every record is: a
//! Founding has no start date (domains.md Section 2.4).

use anyhow::{Context, anyhow, bail, ensure};
use bruce_graphql::bruce_id::{BaseId, BruceId};
use serde::Serialize;
use std::collections::HashMap;

use crate::allocator::{NodeAllocator, RESERVATION, Range, nth};
use crate::directory::{self, claim, policy};
use crate::index::Index;
use crate::record::{Keys, Notary, Signer, SortKey, submit};
use crate::records::{
    Attachment, Attestation, Claim, ConflictResolutionPolicy, DataSetType, Descriptor, Device, DeviceStatus,
    DocumentChecked, Domain, IndexEntry, Item, Key, KeyStatus, KeyUse, MemberKind, Membership, MembershipStatus, Node,
    Object, Permission, Principal, PrincipalType, Record, SecurityContext, SequenceType, SubBlockGrant, SubBlockStatus,
};
use crate::scalars::Time;
use crate::storage::FileStorage;

/// The label of the DirectoryInfo a Founding writes in the Public SC.
pub const PUBLIC_LABEL: &str = "public";

/// What a Founding makes, as the founder chose it.
#[derive(Debug, Clone)]
pub struct Founding {
    /// The Domain's display name.
    pub name: Option<String>,
    /// The Block the Domain holds, as a Prefix in Canonical characters.
    pub block: String,
    /// The Block's first ID, which is the Domain's; the founder is its second, the Root SC its third, the Public SC its
    /// fourth and the Root SC's Domain Exceptions Sequence its fifth.
    pub first: BaseId,
    /// The founding Node's sub-Block, as a Prefix in Canonical characters.
    pub sub_block: String,
    /// The sub-Block's first ID, from which the Node names everything else, in order (see [`FoundingIds`]).
    pub sub_block_first: BaseId,
    /// The founder's name.
    pub founder_name: String,
    /// The name of the founder's Device, the machine the Founding is done on.
    pub device_name: String,
    /// The CipherSuite of the Root SC, which the Domain's own records follow, and of the Keys.
    pub cipher_suite: BruceId,
    /// The founding Node's time, from which each record's signing time counts up by a nanosecond, since one Key's
    /// signing times strictly increase (records.md Section 3.2).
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
    pub fn registry(founder_name: &str, device_name: &str, now: Time) -> anyhow::Result<Founding> {
        let (Some(first), Some(sub_block_first)) = (REGISTRY.as_base(), REGISTRY_NODE_FIRST.as_base()) else {
            bail!("The Registry's IDs are not Base IDs");
        };
        Ok(Founding {
            name: Some("Bruce ID Registry".to_string()),
            block: REGISTRY_BLOCK.to_string(),
            first,
            sub_block: REGISTRY_NODE_SUB_BLOCK.to_string(),
            sub_block_first,
            founder_name: founder_name.to_string(),
            device_name: device_name.to_string(),
            cipher_suite: crate::record::SUITE_1,
            now,
        })
    }
}

/// The length of a Node's sub-Block's Prefix in a Domain founded by [`Founding::private`], leaving four characters,
/// about a million IDs, as the Test Block's examples do, of which the Node asks for another when half are spent.
const PRIVATE_SUB_BLOCK_LENGTH: usize = 22;

impl Founding {
    /// The Founding of a Domain under a Private range of its own (bruce-id.md Section 6.2): `Z` and 40 random bits,
    /// eight characters, as its Block, its founding Node's sub-Block the Block's second of its size, the first being
    /// kept for the Domain's own IDs (domains.md Section 2.2), at the time given, following Suite 1.
    pub fn private(name: &str, founder_name: &str, device_name: &str, now: Time) -> anyhow::Result<Founding> {
        let mut random = [0u8; 8];
        getrandom::getrandom(&mut random).map_err(|error| anyhow!("Unable to get randomness for a Block: {error}"))?;
        let alphabet = crate::owned::CANONICAL;
        let block: String = std::iter::once('Z')
            .chain(random.iter().map(|byte| alphabet[usize::from(byte % 32)] as char))
            .collect();
        let sub_block = format!("{block:0<width$}1", width = PRIVATE_SUB_BLOCK_LENGTH - 1);
        let base = |prefix: &str| -> anyhow::Result<BaseId> {
            Range::from_prefix(prefix)?
                .nth(0)?
                .as_base()
                .with_context(|| format!("{prefix} is not a Base ID's Prefix"))
        };
        Ok(Founding {
            name: Some(name.to_string()),
            first: base(&block)?,
            sub_block_first: base(&sub_block)?,
            block,
            sub_block,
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
    /// The Public SC, which every Principal of the Domain reads: the Block's fourth ID (domains.md Section 4.9).
    pub public_sc: BruceId,
    /// The Root SC's Domain Exceptions Sequence: the Block's fifth ID (exceptions.md Section 3.1).
    pub root_exceptions: BruceId,
    /// The founder's own SC (domains.md Section 3.3): the Block's sixth ID.
    pub owner_sc: BruceId,
    /// The Directory SC, which holds the Domain-wide indexes, so that whoever must read them needs no Permission on
    /// the Root SC, which by Rule 1 would reach everything (domains.md Section 6): the Block's seventh ID.
    pub directory_sc: BruceId,
    /// The Nodes SC, of which every Node of the Domain is a member, holding the Domain's sub-Blocks: the Block's eighth
    /// ID.
    pub nodes_sc: BruceId,
    /// The Exceptions SC, which handles the Exceptions of every SC which does not handle its own, in place of the Root
    /// SC (exceptions.md Section 3.1): the Block's ninth ID.
    pub exceptions_sc: BruceId,
    /// The Exceptions SC's Domain Exceptions Sequence: the Block's tenth ID.
    pub domain_exceptions: BruceId,
    /// The Domain's sub-Blocks, the Owned Sequence of its sub-Block grants, in the Nodes SC (domains.md Section 2.2):
    /// the Block's 11th ID.
    pub sub_blocks: BruceId,
    /// The Proposals Sequence by which Nodes ask for sub-Blocks: the Block's 12th ID.
    pub sub_block_proposals: BruceId,
    /// The founding Node's system Principal: the sub-Block's first ID.
    pub node: BruceId,
    /// The Node's signing Key: the sub-Block's second ID.
    pub node_key: BruceId,
    /// The founder's Device, the machine the Founding is done on: the sub-Block's third ID.
    pub device: BruceId,
    /// The founder's signing Key, on that Device: the sub-Block's fourth ID.
    pub founder_key: BruceId,
    /// The founder's DirectoryInfo in the Public SC, giving its name: the sub-Block's fifth ID.
    pub founder_directory_info: BruceId,
    /// The founder's Attestation naming the Node, in the Public SC: the sub-Block's sixth ID.
    pub node_directory_info: BruceId,
    /// The Node's own SC, which holds the high-water mark of the IDs it issues: the sub-Block's seventh ID.
    pub node_sc: BruceId,
    /// The grant of the Node's sub-Block, the first Version in the Domain's sub-Blocks: the sub-Block's eighth ID.
    pub first_grant: BruceId,
    /// The IndexEntries the Node writes beside the records they list (domains.md Section 6), in the order they are
    /// written: the sub-Block's ninth to 24th IDs.
    pub index_entries: [BruceId; INDEX_ENTRIES],
    /// The Node's ID mark (bruce-id.md Section 8), the last ID of its first reservation, which the Founding writes with
    /// its records: the sub-Block's [`RESERVATION`]th ID.
    pub id_mark: BruceId,
    /// The mark of the Indexes the Node allocates under its own Base ID, the IDs of later Versions (records.md Section
    /// 2.6), which the Founding reserves first, so that a running Node always finds its mark: the last of the first
    /// reservation, the Type 1 ID of the Node's Base ID and Index [`RESERVATION`] less one.
    pub index_mark: BruceId,
}

/// How many IndexEntries a Founding writes: its seven SCs, the Root, Public, Exceptions, Directory and Nodes SCs and the
/// two Principals' own, in the Domain's SCs; the founder and the Node in the Domain's Principals; the sub-Blocks' two
/// Sequences in the Nodes SC's Sequences; and the reverse entries of the founder's and the Node's Memberships, in the
/// Root SC and their own SCs, and the Node's in the Nodes SC.
pub const INDEX_ENTRIES: usize = 16;

impl FoundingIds {
    /// The IDs of a Founding of the Block and sub-Block whose first IDs are given.
    pub fn new(first: BaseId, sub_block_first: BaseId) -> anyhow::Result<FoundingIds> {
        let mut index_entries = [BruceId::from_literal("0-000-000-000"); INDEX_ENTRIES];
        for (offset, id) in (8..).zip(index_entries.iter_mut()) {
            *id = nth(sub_block_first, offset)?;
        }
        Ok(FoundingIds {
            domain: nth(first, 0)?,
            owner: nth(first, 1)?,
            root_sc: nth(first, 2)?,
            public_sc: nth(first, 3)?,
            root_exceptions: nth(first, 4)?,
            owner_sc: nth(first, 5)?,
            directory_sc: nth(first, 6)?,
            nodes_sc: nth(first, 7)?,
            exceptions_sc: nth(first, 8)?,
            domain_exceptions: nth(first, 9)?,
            sub_blocks: nth(first, 10)?,
            sub_block_proposals: nth(first, 11)?,
            node: nth(sub_block_first, 0)?,
            node_key: nth(sub_block_first, 1)?,
            device: nth(sub_block_first, 2)?,
            founder_key: nth(sub_block_first, 3)?,
            founder_directory_info: nth(sub_block_first, 4)?,
            node_directory_info: nth(sub_block_first, 5)?,
            node_sc: nth(sub_block_first, 6)?,
            first_grant: nth(sub_block_first, 7)?,
            index_entries,
            id_mark: nth(sub_block_first, RESERVATION - 1)?,
            index_mark: BruceId::new_allocated(sub_block_first, BaseId::from_u128(RESERVATION - 1)),
        })
    }
}

impl FoundingIds {
    /// The Objects a Founding writes, by Object ID, but for the Node's ID marks, which change as it issues IDs and
    /// which no other Node needs: what a Node joining the Domain is first given, at their current Versions, as the
    /// trust from which it checks the rest (domains.md Section 2.7).
    pub fn objects(&self) -> anyhow::Result<Vec<BruceId>> {
        let compound = |first: &BruceId, second: &BruceId| -> anyhow::Result<BruceId> {
            match (first.as_base(), second.as_base()) {
                (Some(first), Some(second)) => Ok(BruceId::new_compound(first, second)),
                _ => bail!("{first} and {second} are not both Base IDs"),
            }
        };
        let mut objects = vec![
            self.domain,
            self.owner,
            self.root_sc,
            self.public_sc,
            self.owner_sc,
            self.directory_sc,
            self.nodes_sc,
            self.exceptions_sc,
            self.sub_blocks,
            self.sub_block_proposals,
            self.node,
            self.node_key,
            self.device,
            self.founder_key,
            self.founder_directory_info,
            self.node_directory_info,
            self.node_sc,
            self.first_grant,
            compound(&self.owner_sc, &self.owner)?,
            compound(&self.root_sc, &self.owner)?,
            compound(&self.node_sc, &self.node)?,
            compound(&self.nodes_sc, &self.node)?,
            compound(&self.root_sc, &self.node)?,
            compound(&self.domain, &self.node)?,
        ];
        objects.extend(self.index_entries);
        Ok(objects)
    }
}

/// What a Founding wrote: the records, in the order they were admitted.
#[derive(Debug, Clone)]
pub struct Founded {
    /// The IDs it assigned.
    pub ids: FoundingIds,
    /// Every record, as stored, notarised by the founding Node.
    pub records: Vec<Item>,
}

/// Stores a Founding's records, as one batch, whole or not at all, so that no record is stored without the Node's ID
/// marks which cover its IDs.
pub fn store_founded(storage: &FileStorage, founded: &Founded) -> anyhow::Result<()> {
    if let Err(not_stored) = storage.put_batch(&founded.records)? {
        bail!(
            "The Founding's records were not stored: record {} was not, as {:?}",
            not_stored.position,
            not_stored.stored
        );
    }
    Ok(())
}

/// The Keys a Founding writes, which are in force for the records it writes after them.
struct FoundingKeys(HashMap<BruceId, Key>);

impl Keys for FoundingKeys {
    fn key(&self, id: &BruceId) -> Option<Key> {
        self.0.get(id).cloned()
    }
}

/// One record a Founding writes: in which Sequence, under which hash key Kind, at which sort key, in which SC, its ID,
/// which is its Object ID, and the entity's JSON, which is the payload.
struct Entry {
    sequence: BruceId,
    kind: &'static str,
    sort: SortKey,
    security_context: BruceId,
    object_id: BruceId,
    payload: String,
    listed: Option<Listing>,
}

/// Where the Node lists a record by an IndexEntry beside it (domains.md Section 6), as the Perimeter would: the index,
/// its owner, the SC the entry is in, the entry's sort key and its ID.
struct Listing {
    index: Index,
    owner: BruceId,
    security_context: BruceId,
    sort: String,
    id: BruceId,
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

    // The Node issues its IDs from its sub-Block, in order, never twice: the Founding's are constants, which it
    // claims, in order, so that the mark of the first reservation, written with the Founding's records, covers them.
    let range = Range::sub_block(&founding.sub_block, founding.sub_block_first)?;
    let mut allocator = NodeAllocator::fresh(ids.node, range, Vec::new());
    let issued = [
        ids.node,
        ids.node_key,
        ids.device,
        ids.founder_key,
        ids.founder_directory_info,
        ids.node_directory_info,
        ids.node_sc,
        ids.first_grant,
    ];
    for id in issued.into_iter().chain(ids.index_entries) {
        allocator.claim(id)?;
    }
    let marks = std::mem::take(allocator.writer_mut());
    let [mark] = marks.as_slice() else {
        bail!("The Founding reserved {} batches of IDs, not one", marks.len());
    };
    ensure!(
        mark.id == ids.id_mark,
        "The Node's ID mark is {}, not {}",
        mark.id,
        ids.id_mark
    );
    // The Node's Indexes, of which the Founding issues none, have their first mark written with it too.
    let mut indexes = NodeAllocator::fresh(ids.node, Range::indexes(&ids.node)?, Vec::new());
    indexes.reserve()?;
    let index_marks = std::mem::take(indexes.writer_mut());
    let [index_mark] = index_marks.as_slice() else {
        bail!(
            "The Founding reserved {} batches of Indexes, not one",
            index_marks.len()
        );
    };
    ensure!(
        index_mark.id == ids.index_mark,
        "The Node's Indexes' mark is {}, not {}",
        index_mark.id,
        ids.index_mark
    );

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

    // The Root SC handles its own Exceptions, as it always does, and the Public SC leaves its to the Exceptions SC; both
    // settle Observations by the standard tie-break.
    let root_sc = SecurityContext::builder()
        .with_id(ids.root_sc)
        .with_domain(ids.domain)
        .with_name("Root")
        .with_cipher_suite(founding.cipher_suite)
        .with_encrypted(false)
        .with_conflict_resolution(ConflictResolutionPolicy::Settle)
        .with_handles_exceptions(true)
        .with_domain_exceptions(ids.root_exceptions)
        .build()
        .context("Unable to make the Root SC's record")?;
    let public_sc = SecurityContext::builder()
        .with_id(ids.public_sc)
        .with_domain(ids.domain)
        .with_name("Public")
        .with_cipher_suite(founding.cipher_suite)
        .with_encrypted(false)
        .with_conflict_resolution(ConflictResolutionPolicy::Settle)
        .with_parent(ids.root_sc)
        .with_handles_exceptions(false)
        .with_exceptions_parent(ids.exceptions_sc)
        .build()
        .context("Unable to make the Public SC's record")?;
    // The SCs which keep what is Domain-wide out of the Root SC, so that nobody need be given a Permission on it, which
    // by Rule 1 reaches every SC, to read or write one of them (domains.md Section 6): the Exceptions SC, which handles
    // the Exceptions of the SCs that leave theirs to it; the Directory SC, with the Domain-wide indexes; and the Nodes
    // SC, with the Domain's sub-Blocks, of which every Node is a member.
    let child_sc = |id: BruceId, name: &str| {
        SecurityContext::builder()
            .with_id(id)
            .with_domain(ids.domain)
            .with_name(name)
            .with_cipher_suite(founding.cipher_suite)
            .with_encrypted(false)
            .with_conflict_resolution(ConflictResolutionPolicy::Settle)
            .with_parent(ids.root_sc)
    };
    let exceptions_sc = child_sc(ids.exceptions_sc, "Exceptions")
        .with_handles_exceptions(true)
        .with_domain_exceptions(ids.domain_exceptions)
        .build()
        .context("Unable to make the Exceptions SC's record")?;
    let directory_sc = child_sc(ids.directory_sc, "Directory")
        .with_handles_exceptions(false)
        .with_exceptions_parent(ids.exceptions_sc)
        .build()
        .context("Unable to make the Directory SC's record")?;
    let nodes_sc = child_sc(ids.nodes_sc, "Nodes")
        .with_handles_exceptions(false)
        .with_exceptions_parent(ids.exceptions_sc)
        .build()
        .context("Unable to make the Nodes SC's record")?;
    // The Domain's sub-Blocks, an Owned Sequence of the founding Node, which is its sequencer, the one Node which admits
    // its Versions, so that no sub-Block is granted twice; and the Proposals Sequence by which other Nodes ask it for
    // one (domains.md Section 2.2; records.md Section 7).
    let sub_blocks = Descriptor::builder()
        .with_security_context(ids.nodes_sc)
        .with_sequence_type(SequenceType::Application)
        .with_data_set_type(DataSetType::OrderedList)
        .with_owning_principal(ids.node)
        .with_sequencer(ids.node)
        .build()
        .context("Unable to make the sub-Blocks' Descriptor")?;
    let sub_block_proposals = Descriptor::builder()
        .with_security_context(ids.nodes_sc)
        .with_sequence_type(SequenceType::Application)
        .with_data_set_type(DataSetType::List)
        .with_proposes_to(ids.sub_blocks)
        .build()
        .context("Unable to make the sub-Block Proposals' Descriptor")?;
    let mut domain = Domain::builder()
        .with_id(ids.domain)
        .with_blocks([founding.block.clone()])
        .with_root_security_context(ids.root_sc)
        .with_public_security_context(ids.public_sc)
        .with_directory_security_context(ids.directory_sc)
        .with_nodes_security_context(ids.nodes_sc)
        .with_sub_blocks(ids.sub_blocks)
        .with_sub_block_proposals(ids.sub_block_proposals);
    if let Some(name) = &founding.name {
        domain.set_name(name.clone());
    }
    let domain = domain.build().context("Unable to make the Domain's record")?;
    let principal = |id: BruceId, kind: PrincipalType, own_sc: BruceId| {
        Principal::builder()
            .with_id(id)
            .with_domain(ids.domain)
            .with_type(kind)
            .with_security_context(own_sc)
            .build()
            .context("Unable to make a Principal's record")
    };
    let owner = principal(ids.owner, PrincipalType::User, ids.owner_sc)?;
    let node_principal = principal(ids.node, PrincipalType::System, ids.node_sc)?;
    // Each Principal's own SC (domains.md Section 3.3), an ordinary one under the Root SC, in the clear, since the
    // Perimeter writes the Principal's Memberships' reverse entries there; it leaves its Exceptions to the Exceptions
    // SC.
    let own_sc = |id: BruceId, principal: BruceId, what: &str| {
        SecurityContext::builder()
            .with_id(id)
            .with_principal(principal)
            .with_domain(ids.domain)
            .with_cipher_suite(founding.cipher_suite)
            .with_encrypted(false)
            .with_conflict_resolution(ConflictResolutionPolicy::Settle)
            .with_parent(ids.root_sc)
            .with_handles_exceptions(false)
            .with_exceptions_parent(ids.exceptions_sc)
            .build()
            .with_context(|| format!("Unable to make {what}'s own SC's record"))
    };
    let owner_sc = own_sc(ids.owner_sc, ids.owner, "the founder")?;
    let node_sc = own_sc(ids.node_sc, ids.node, "the Node")?;
    // A Principal's name is what is said of it in the Public SC's directory (domains.md Section 3.6): the founder's
    // own, and the founder's of the Node, which the founder runs.
    let named = |subject: BruceId, name: String, cited: Option<BruceId>| {
        let mut attestation = Attestation::builder()
            .with_subject(subject)
            .with_label(PUBLIC_LABEL)
            .with_claims([Claim::builder().with_name(claim::DISPLAY_NAME).with_value(name)])
            .with_documents(Vec::<DocumentChecked>::new())
            .with_attachments(Vec::<Attachment>::new())
            .with_basis(Vec::<Item>::new());
        if let Some(cited) = cited {
            attestation.set_policy(cited);
        }
        attestation.build().context("Unable to make a DirectoryInfo")
    };
    let founder_name = named(ids.owner, founding.founder_name.clone(), None)?;
    let node_name = named(
        ids.node,
        format!("{}'s Node", founding.device_name),
        Some(policy::THE_ISSUERS_RECORDS),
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
    let membership = |security_context: BruceId, member: BruceId, permissions: &[Permission]| {
        Membership::builder()
            .with_security_context(security_context)
            .with_member(member)
            .with_member_kind(MemberKind::Principal)
            .with_permissions(permissions.iter().copied())
            .with_status(MembershipStatus::Active)
            .build()
            .context("Unable to make a Membership")
    };
    // A household's defaults: the founder is an Owner, Admin on the Root SC, and reads and writes everything; the
    // Node serves and replicates the Domain.
    let owner_membership = membership(
        ids.root_sc,
        ids.owner,
        &[Permission::Admin, Permission::Read, Permission::Write],
    )?;
    let node_membership = membership(ids.root_sc, ids.node, &[Permission::Serve, Permission::Replicate])?;
    // Each Principal holds Admin, Read and Write in its own SC by an ordinary Membership, so that the SCs it makes
    // under it are its own.
    let own = [Permission::Admin, Permission::Read, Permission::Write];
    let owner_own = membership(ids.owner_sc, ids.owner, &own)?;
    let node_own = membership(ids.node_sc, ids.node, &own)?;
    // Every Node is a member of the Nodes SC, reading the grants and writing its requests for sub-Blocks.
    let node_in_nodes = membership(ids.nodes_sc, ids.node, &[Permission::Read, Permission::Write])?;
    let node_record = Node::builder()
        .with_domain(ids.domain)
        .with_principal(ids.node)
        .with_generation(1)
        .build()
        .context("Unable to make the Node's record")?;

    let compound = |first: &BruceId, second: &BruceId| -> anyhow::Result<BruceId> {
        match (first.as_base(), second.as_base()) {
            (Some(first), Some(second)) => Ok(BruceId::new_compound(first, second)),
            _ => bail!("{first} and {second} are not both Base IDs"),
        }
    };

    let notary = Notary {
        principal: ids.node,
        domain: ids.domain,
        signer: node,
        keys: &keys,
        delegations: &crate::delegation::NoDelegations,
    };
    let mut records = Vec::new();
    let mut nanoseconds = 0;
    let mut write = |entry: Entry| -> anyhow::Result<()> {
        let signed_at = Time::new(founding.now.instant() + time::Duration::nanoseconds(nanoseconds))
            .context("The Founding's time is not in UTC")?;
        nanoseconds += 1;
        let payload = entry.payload.clone();
        let record = Record::Object(
            Object::builder()
                .with_id(entry.object_id)
                .with_object_id(entry.object_id)
                .with_predecessors(Vec::<BruceId>::new())
                .with_sequence(entry.sequence)
                .with_security_context(entry.security_context)
                .with_author(ids.owner)
                .with_actor(ids.device)
                .with_signed_at(signed_at)
                .with_content_type("application/json")
                .with_payload(entry.payload.clone())
                .build()
                .context("Unable to make a submission")?,
        );
        let submitted = submit(&record, founder)?;
        let record = notary
            .admit(&submitted, entry.kind, &entry.sort, signed_at)
            .with_context(|| format!("The founding Node refused the record of {}", entry.object_id))?;
        let indexed = *record.value().id();
        records.push(record);
        let Some(listing) = entry.listed else {
            return Ok(());
        };
        // The Node writes the IndexEntry, as its Author, straight after the record it lists.
        let signed_at = Time::new(founding.now.instant() + time::Duration::nanoseconds(nanoseconds))
            .context("The Founding's time is not in UTC")?;
        nanoseconds += 1;
        let index_entry = IndexEntry::builder()
            .with_indexed(indexed)
            .with_object_id(entry.object_id)
            .with_payload(payload)
            .build()
            .context("Unable to make an IndexEntry")?;
        let index_entry = Record::Object(
            Object::builder()
                .with_id(listing.id)
                .with_object_id(listing.id)
                .with_predecessors(Vec::<BruceId>::new())
                .with_sequence(listing.index.sequence(&listing.owner)?)
                .with_security_context(listing.security_context)
                .with_author(ids.node)
                .with_signed_at(signed_at)
                .with_content_type("application/json")
                .with_payload(json(&index_entry)?)
                .build()
                .context("Unable to make an IndexEntry's record")?,
        );
        let submitted = submit(&index_entry, node)?;
        let index_entry = notary
            .admit(
                &submitted,
                listing.index.kind(),
                &SortKey::Entry(listing.sort),
                signed_at,
            )
            .with_context(|| format!("The founding Node refused the IndexEntry {}", listing.id))?;
        records.push(index_entry);
        Ok(())
    };

    // The IndexEntries, each with the next of the IDs set aside for them.
    let mut next_entry = ids.index_entries.into_iter();
    let mut listing = |index: Index, owner: BruceId, security_context: BruceId, listed: &BruceId| {
        next_entry.next().map(|id| Listing {
            index,
            owner,
            security_context,
            sort: listed.canonical(),
            id,
        })
    };

    let by_id = |id: &BruceId| SortKey::Entry(id.canonical());
    let one = || SortKey::Entry("-".to_string());
    let entries: [Entry; 23] = [
        Entry {
            sequence: Index::PrincipalRecord.sequence(&ids.owner)?,
            kind: Index::PrincipalRecord.kind(),
            sort: by_id(&ids.founder_key),
            security_context: ids.public_sc,
            object_id: ids.founder_key,
            payload: json(&founder_key)?,
            listed: None,
        },
        Entry {
            sequence: Index::PrincipalRecord.sequence(&ids.node)?,
            kind: Index::PrincipalRecord.kind(),
            sort: by_id(&ids.node_key),
            security_context: ids.public_sc,
            object_id: ids.node_key,
            payload: json(&node_key)?,
            listed: None,
        },
        Entry {
            sequence: Index::SecurityContextRecord.sequence(&ids.root_sc)?,
            kind: Index::SecurityContextRecord.kind(),
            sort: one(),
            security_context: ids.root_sc,
            object_id: ids.root_sc,
            payload: json(&root_sc)?,
            listed: listing(
                Index::DomainSecurityContexts,
                ids.directory_sc,
                ids.directory_sc,
                &ids.root_sc,
            ),
        },
        Entry {
            sequence: Index::SecurityContextRecord.sequence(&ids.public_sc)?,
            kind: Index::SecurityContextRecord.kind(),
            sort: one(),
            security_context: ids.public_sc,
            object_id: ids.public_sc,
            payload: json(&public_sc)?,
            listed: listing(
                Index::DomainSecurityContexts,
                ids.directory_sc,
                ids.directory_sc,
                &ids.public_sc,
            ),
        },
        Entry {
            sequence: Index::SecurityContextRecord.sequence(&ids.exceptions_sc)?,
            kind: Index::SecurityContextRecord.kind(),
            sort: one(),
            security_context: ids.exceptions_sc,
            object_id: ids.exceptions_sc,
            payload: json(&exceptions_sc)?,
            listed: listing(
                Index::DomainSecurityContexts,
                ids.directory_sc,
                ids.directory_sc,
                &ids.exceptions_sc,
            ),
        },
        Entry {
            sequence: Index::SecurityContextRecord.sequence(&ids.directory_sc)?,
            kind: Index::SecurityContextRecord.kind(),
            sort: one(),
            security_context: ids.directory_sc,
            object_id: ids.directory_sc,
            payload: json(&directory_sc)?,
            listed: listing(
                Index::DomainSecurityContexts,
                ids.directory_sc,
                ids.directory_sc,
                &ids.directory_sc,
            ),
        },
        Entry {
            sequence: Index::SecurityContextRecord.sequence(&ids.nodes_sc)?,
            kind: Index::SecurityContextRecord.kind(),
            sort: one(),
            security_context: ids.nodes_sc,
            object_id: ids.nodes_sc,
            payload: json(&nodes_sc)?,
            listed: listing(
                Index::DomainSecurityContexts,
                ids.directory_sc,
                ids.directory_sc,
                &ids.nodes_sc,
            ),
        },
        Entry {
            sequence: ids.sub_blocks,
            kind: "data",
            sort: one(),
            security_context: ids.nodes_sc,
            object_id: ids.sub_blocks,
            payload: json(&sub_blocks)?,
            listed: listing(
                Index::SecurityContextSequences,
                ids.nodes_sc,
                ids.nodes_sc,
                &ids.sub_blocks,
            ),
        },
        Entry {
            sequence: ids.sub_block_proposals,
            kind: "data",
            sort: one(),
            security_context: ids.nodes_sc,
            object_id: ids.sub_block_proposals,
            payload: json(&sub_block_proposals)?,
            listed: listing(
                Index::SecurityContextSequences,
                ids.nodes_sc,
                ids.nodes_sc,
                &ids.sub_block_proposals,
            ),
        },
        Entry {
            sequence: Index::DomainRecord.sequence(&ids.root_sc)?,
            kind: Index::DomainRecord.kind(),
            sort: one(),
            security_context: ids.root_sc,
            object_id: ids.domain,
            payload: json(&domain)?,
            listed: None,
        },
        Entry {
            sequence: Index::PrincipalRecord.sequence(&ids.owner)?,
            kind: Index::PrincipalRecord.kind(),
            sort: one(),
            security_context: ids.public_sc,
            object_id: ids.owner,
            payload: json(&owner)?,
            listed: listing(Index::DomainPrincipals, ids.directory_sc, ids.directory_sc, &ids.owner),
        },
        Entry {
            sequence: Index::SecurityContextRecord.sequence(&ids.owner_sc)?,
            kind: Index::SecurityContextRecord.kind(),
            sort: one(),
            security_context: ids.owner_sc,
            object_id: ids.owner_sc,
            payload: json(&owner_sc)?,
            listed: listing(
                Index::DomainSecurityContexts,
                ids.directory_sc,
                ids.directory_sc,
                &ids.owner_sc,
            ),
        },
        Entry {
            sequence: Index::SecurityContextMemberships.sequence(&ids.owner_sc)?,
            kind: Index::SecurityContextMemberships.kind(),
            sort: by_id(&ids.owner),
            security_context: ids.owner_sc,
            object_id: compound(&ids.owner_sc, &ids.owner)?,
            payload: json(&owner_own)?,
            listed: listing(Index::PrincipalMemberships, ids.owner, ids.owner_sc, &ids.owner_sc),
        },
        Entry {
            sequence: Index::PrincipalRecord.sequence(&ids.owner)?,
            kind: Index::PrincipalRecord.kind(),
            sort: by_id(&ids.device),
            security_context: ids.public_sc,
            object_id: ids.device,
            payload: json(&device)?,
            listed: None,
        },
        Entry {
            sequence: Index::SecurityContextMemberships.sequence(&ids.root_sc)?,
            kind: Index::SecurityContextMemberships.kind(),
            sort: by_id(&ids.owner),
            security_context: ids.root_sc,
            object_id: compound(&ids.root_sc, &ids.owner)?,
            payload: json(&owner_membership)?,
            listed: listing(Index::PrincipalMemberships, ids.owner, ids.owner_sc, &ids.root_sc),
        },
        Entry {
            sequence: Index::PrincipalRecord.sequence(&ids.node)?,
            kind: Index::PrincipalRecord.kind(),
            sort: one(),
            security_context: ids.public_sc,
            object_id: ids.node,
            payload: json(&node_principal)?,
            listed: listing(Index::DomainPrincipals, ids.directory_sc, ids.directory_sc, &ids.node),
        },
        Entry {
            sequence: Index::SecurityContextRecord.sequence(&ids.node_sc)?,
            kind: Index::SecurityContextRecord.kind(),
            sort: one(),
            security_context: ids.node_sc,
            object_id: ids.node_sc,
            payload: json(&node_sc)?,
            listed: listing(
                Index::DomainSecurityContexts,
                ids.directory_sc,
                ids.directory_sc,
                &ids.node_sc,
            ),
        },
        Entry {
            sequence: Index::SecurityContextMemberships.sequence(&ids.node_sc)?,
            kind: Index::SecurityContextMemberships.kind(),
            sort: by_id(&ids.node),
            security_context: ids.node_sc,
            object_id: compound(&ids.node_sc, &ids.node)?,
            payload: json(&node_own)?,
            listed: listing(Index::PrincipalMemberships, ids.node, ids.node_sc, &ids.node_sc),
        },
        Entry {
            sequence: Index::SecurityContextMemberships.sequence(&ids.nodes_sc)?,
            kind: Index::SecurityContextMemberships.kind(),
            sort: by_id(&ids.node),
            security_context: ids.nodes_sc,
            object_id: compound(&ids.nodes_sc, &ids.node)?,
            payload: json(&node_in_nodes)?,
            listed: listing(Index::PrincipalMemberships, ids.node, ids.node_sc, &ids.nodes_sc),
        },
        Entry {
            sequence: Index::SecurityContextMemberships.sequence(&ids.root_sc)?,
            kind: Index::SecurityContextMemberships.kind(),
            sort: by_id(&ids.node),
            security_context: ids.root_sc,
            object_id: compound(&ids.root_sc, &ids.node)?,
            payload: json(&node_membership)?,
            listed: listing(Index::PrincipalMemberships, ids.node, ids.node_sc, &ids.root_sc),
        },
        Entry {
            sequence: Index::SecurityContextDirectory.sequence(&ids.public_sc)?,
            kind: Index::SecurityContextDirectory.kind(),
            sort: SortKey::Entry(directory::sort_key(&ids.owner, &ids.owner, PUBLIC_LABEL)?),
            security_context: ids.public_sc,
            object_id: ids.founder_directory_info,
            payload: json(&founder_name)?,
            listed: None,
        },
        Entry {
            sequence: Index::SecurityContextDirectory.sequence(&ids.public_sc)?,
            kind: Index::SecurityContextDirectory.kind(),
            sort: SortKey::Entry(directory::sort_key(&ids.node, &ids.owner, PUBLIC_LABEL)?),
            security_context: ids.public_sc,
            object_id: ids.node_directory_info,
            payload: json(&node_name)?,
            listed: None,
        },
        Entry {
            sequence: Index::DomainNodes.sequence(&ids.directory_sc)?,
            kind: Index::DomainNodes.kind(),
            sort: by_id(&ids.node),
            security_context: ids.directory_sc,
            object_id: compound(&ids.domain, &ids.node)?,
            payload: json(&node_record)?,
            listed: None,
        },
    ];
    for entry in entries {
        write(entry)?;
    }

    // The grant of the Node's sub-Block, the first decision in the Domain's sub-Blocks, which the Node, its Owning
    // Principal, writes at the Sequence's first position.
    let signed_at = Time::new(founding.now.instant() + time::Duration::nanoseconds(nanoseconds))
        .context("The Founding's time is not in UTC")?;
    nanoseconds += 1;
    let grant = SubBlockGrant::builder()
        .with_node(ids.node)
        .with_sub_block(founding.sub_block.clone())
        .with_status(SubBlockStatus::Granted)
        .build()
        .context("Unable to make the Node's sub-Block grant")?;
    let grant = Record::Object(
        Object::builder()
            .with_id(ids.first_grant)
            .with_object_id(ids.first_grant)
            .with_predecessors(Vec::<BruceId>::new())
            .with_sequence(ids.sub_blocks)
            .with_security_context(ids.nodes_sc)
            .with_author(ids.node)
            .with_sort_key(crate::owned::position_key(1))
            .with_signed_at(signed_at)
            .with_content_type("application/json")
            .with_payload(json(&grant)?)
            .build()
            .context("Unable to make the Node's sub-Block grant's record")?,
    );
    let record = notary
        .admit(&submit(&grant, node)?, "data", &SortKey::Application, signed_at)
        .context("The founding Node refused its sub-Block grant")?;
    records.push(record);

    // Last, the Node's ID marks, in its own SC: the sub-Block's, which covers every ID the Founding issued from it, and
    // its Indexes'.
    for mark in [mark, index_mark] {
        let signed_at = Time::new(founding.now.instant() + time::Duration::nanoseconds(nanoseconds))
            .context("The Founding's time is not in UTC")?;
        nanoseconds += 1;
        let (kind, sort) = mark.place();
        let record = notary
            .admit(
                &submit(&mark.record(&ids.node_sc, signed_at)?, node)?,
                kind,
                &sort,
                signed_at,
            )
            .with_context(|| format!("The founding Node refused its ID mark {}", mark.id))?;
        records.push(record);
    }
    Ok(Founded { ids: *ids, records })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::{Ed25519Signer, SUITE_1, check, read};

    fn founding() -> (Founding, FoundingIds) {
        let Some(first) = BruceId::from_literal("Z-J70-000-000").as_base() else {
            unreachable!()
        };
        let Some(sub_block_first) = BruceId::from_literal("Z-J70-010-000").as_base() else {
            unreachable!()
        };
        let founding = Founding {
            name: Some("Alice's household".to_string()),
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
        (founding, ids)
    }

    #[test]
    fn a_private_founding_takes_a_random_block_and_the_sub_block_after_its_first() {
        let now = Time::parse("2026-12-30T10:00:00Z").unwrap();
        let founding = Founding::private("Chat", "Alice", "Alice's laptop", now).unwrap();
        assert_eq!(founding.block.len(), 9);
        assert!(founding.block.starts_with('Z'));
        assert_ne!(
            founding.block,
            Founding::private("Chat", "Alice", "Alice's laptop", now).unwrap().block,
            "40 random bits"
        );
        let ids = FoundingIds::new(founding.first, founding.sub_block_first).unwrap();
        assert_eq!(ids.domain.canonical()[1..], format!("{:0<26}", founding.block));
        assert!(ids.node.canonical()[1..].starts_with(&founding.sub_block));
        let founder = Ed25519Signer::generate(ids.founder_key).unwrap();
        let node = Ed25519Signer::generate(ids.node_key).unwrap();
        let founded = found(&founding, &ids, &founder, &node).unwrap();
        let keys = crate::record::KeyMap::from_records(&founded.records);
        for record in &founded.records {
            check(record, &keys).unwrap();
        }
    }

    #[test]
    fn a_founding_writes_every_record_notarised_and_each_checks() {
        let (founding, ids) = founding();
        assert_eq!(ids.owner, BruceId::from_literal("Z-J70-000-001"));
        assert_eq!(ids.root_sc, BruceId::from_literal("Z-J70-000-002"));
        assert_eq!(ids.public_sc, BruceId::from_literal("Z-J70-000-003"));
        let founder = Ed25519Signer::generate(ids.founder_key).unwrap();
        let node = Ed25519Signer::generate(ids.node_key).unwrap();
        let founded = found(&founding, &ids, &founder, &node).unwrap();
        assert_eq!(
            founded.records.len(),
            23 + INDEX_ENTRIES + 3,
            "the founder's, the IndexEntries, and the Node's grant and marks"
        );
        // Every record but the Node's two ID marks is one of the Objects a joining Node is first given.
        let objects = ids.objects().unwrap();
        let written: Vec<BruceId> = founded
            .records
            .iter()
            .filter_map(|record| record.value().object_id().copied())
            .filter(|id| *id != ids.id_mark && *id != ids.index_mark)
            .collect();
        assert_eq!(written.len(), founded.records.len() - 2);
        assert!(written.iter().all(|id| objects.contains(id)), "{written:?}");
        assert_eq!(objects.len(), written.len());
        let keys = crate::record::KeyMap::from_records(&founded.records);
        assert_eq!(
            keys.0.len(),
            2,
            "the founder's and the Node's Keys, in their public records"
        );
        for record in &founded.records {
            let own = ids.index_entries.contains(record.value().id())
                || [ids.first_grant, ids.id_mark, ids.index_mark].contains(record.value().id());
            assert_eq!(
                record.metadata().notarisations().len(),
                usize::from(!own),
                "the founder's records are notarised, and the Node's own are signed by it alone"
            );
            let submission = check(record, &keys).unwrap();
            assert_eq!(
                *submission.author() == ids.owner,
                !own,
                "the founder writes every record but the Node's IndexEntries and ID mark"
            );
            assert_eq!(record.value().object_id(), Some(record.value().id()), "a first Version");
            assert!(record.hash_key().starts_with("00000000000000000ZJ70000000/"));
        }

        let domain = founded
            .records
            .iter()
            .find_map(|record| {
                let Ok(Record::Object(object)) = read::<Record>(record.value().submission()) else {
                    return None;
                };
                (*object.sequence() == Index::DomainRecord.sequence(&ids.root_sc).unwrap())
                    .then(|| serde_json::from_str::<Domain>(object.payload()).unwrap())
            })
            .unwrap();
        assert_eq!(*domain.root_security_context(), ids.root_sc);
        assert_eq!(*domain.public_security_context(), ids.public_sc);

        // Every IndexEntry is the Node's, at its place, and lists the record written just before it.
        let entries: Vec<(usize, Object, IndexEntry)> = founded
            .records
            .iter()
            .enumerate()
            .filter_map(|(n, record)| {
                let Ok(Record::Object(object)) = read::<Record>(record.value().submission()) else {
                    return None;
                };
                ids.index_entries.contains(object.id()).then(|| {
                    let entry = serde_json::from_str(object.payload()).unwrap();
                    (n, object, entry)
                })
            })
            .collect();
        let written: Vec<BruceId> = entries.iter().map(|(_, object, _)| *object.id()).collect();
        assert_eq!(written, ids.index_entries, "written in the order of their IDs");
        for (n, object, entry) in &entries {
            assert_eq!(*object.author(), ids.node);
            assert_eq!(entry.indexed(), founded.records[n - 1].value().id());
        }
        let place = |index: Index, owner: &BruceId, sort: &BruceId| {
            founded
                .records
                .iter()
                .find(|record| {
                    *record.hash_key()
                        == crate::record::hash_key(&ids.domain, index.kind(), &index.sequence(owner).unwrap())
                        && *record.sort_key() == sort.canonical()
                })
                .unwrap_or_else(|| panic!("no entry at {sort} in {index:?}"))
        };
        // The Domain-wide indexes are in the Directory SC, and nothing Domain-wide but the Domain's own record in the
        // Root SC.
        let scs = [
            ids.root_sc,
            ids.public_sc,
            ids.exceptions_sc,
            ids.directory_sc,
            ids.nodes_sc,
            ids.owner_sc,
            ids.node_sc,
        ];
        for sc in scs {
            let entry = place(Index::DomainSecurityContexts, &ids.directory_sc, &sc);
            assert_eq!(*entry.value().object_id().unwrap(), *entry.value().id());
        }
        for principal in [ids.owner, ids.node] {
            place(Index::DomainPrincipals, &ids.directory_sc, &principal);
        }
        place(Index::DomainNodes, &ids.directory_sc, &ids.node);
        place(Index::SecurityContextMemberships, &ids.nodes_sc, &ids.node);
        place(Index::PrincipalMemberships, &ids.node, &ids.nodes_sc);
        for (principal, own) in [(ids.owner, ids.owner_sc), (ids.node, ids.node_sc)] {
            for sc in [ids.root_sc, own] {
                place(Index::PrincipalMemberships, &principal, &sc);
            }
        }
    }

    #[test]
    fn the_registrys_founding_has_the_ids_bruce_id_assigns_it() {
        let founding = Founding::registry("Founder", "Laptop", Time::parse("2026-12-12T10:00:00Z").unwrap()).unwrap();
        let ids = FoundingIds::new(founding.first, founding.sub_block_first).unwrap();
        assert_eq!(ids.domain, BruceId::from_literal("1-000-000-000"));
        assert_eq!(ids.owner, BruceId::from_literal("1-000-000-001"));
        assert_eq!(ids.root_sc, BruceId::from_literal("1-000-000-002"));
        assert_eq!(ids.public_sc, BruceId::from_literal("1-000-000-003"));
        assert_eq!(ids.root_exceptions, BruceId::from_literal("1-000-000-004"));
        assert_eq!(ids.node, BruceId::from_literal("1-000-010-000"));
        assert!(
            ids.domain.canonical()[1..].starts_with(REGISTRY_BLOCK),
            "a Prefix leaves out the Type"
        );
        assert!(ids.founder_key.canonical()[1..].starts_with(REGISTRY_NODE_SUB_BLOCK));
        assert_eq!(ids.directory_sc, BruceId::from_literal("1-000-000-006"));
        assert_eq!(ids.nodes_sc, BruceId::from_literal("1-000-000-007"));
        assert_eq!(ids.exceptions_sc, BruceId::from_literal("1-000-000-008"));
        assert_eq!(ids.domain_exceptions, BruceId::from_literal("1-000-000-009"));
        assert_eq!(ids.sub_blocks, BruceId::from_literal("1-000-000-00A"));
        assert_eq!(ids.sub_block_proposals, BruceId::from_literal("1-000-000-00B"));
        assert_eq!(ids.first_grant, BruceId::from_literal("1-000-010-007"));
        assert_eq!(ids.index_entries[0], BruceId::from_literal("1-000-010-008"));
        assert_eq!(
            ids.index_entries[INDEX_ENTRIES - 1],
            BruceId::from_literal("1-000-010-00Q")
        );
        assert_eq!(ids.id_mark, BruceId::from_literal("1-000-010-03Z"));
    }

    #[test]
    fn a_founding_refuses_keys_not_its_own() {
        let (founding, ids) = founding();
        let node = Ed25519Signer::generate(ids.node_key).unwrap();
        let stranger = Ed25519Signer::generate(ids.node_key).unwrap();
        assert!(found(&founding, &ids, &stranger, &node).is_err());
    }
}
