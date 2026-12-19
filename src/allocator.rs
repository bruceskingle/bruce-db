//! Issuing a Node's IDs (bruce-id.md Section 8): the Base IDs of its sub-Block, and the Type 1 IDs it allocates under
//! its own Base ID, each from a counter whose high-water mark is a record in the Node's own SC, so that it replicates
//! and survives a rebuild of the store.
//!
//! The Node reserves IDs in batches of [`RESERVATION`], writing the new mark, an [`IdMark`] in the Node's ID marks
//! (domains.md Section 6), before it issues any ID of the batch, then issues them from memory. After a crash or a
//! restart it issues from the mark, and the rest of the batch is skipped. Each reservation's last ID is the ID of the
//! mark's Version which records it, and is issued to nothing else, so that the mark needs no IDs from anywhere else.
//!
//! A Founding names its Node's first IDs as constants ([`crate::founding::FoundingIds`]) and claims each, in order,
//! with [`NodeAllocator::claim`], which panics if it is not the next: only a fault in the code can cause that, and it
//! must be found at once, before anything is stored.

use anyhow::{Context, bail, ensure};
use bruce_graphql::bruce_id::{BaseId, BruceId, Index as IdIndex};

use crate::index::Index;
use crate::record::{Allocator, NodeSigner, Notary, SortKey, hash_key, read, submit};
use crate::records::{IdMark, Key, Object, Record};
use crate::scalars::Time;
use crate::storage::{FileStorage, Stored};

/// How many IDs a Node reserves at a time, the last of them the ID of the mark which records the reservation: 128, `40`
/// in the Canonical form, so that each reservation starts at a round ID, and its mark's ends in `Z`.
pub const RESERVATION: u128 = 128;

/// The number of characters in a Base ID's Canonical form after its Type, which a Prefix is the start of.
const BASE_CHARACTERS: usize = 26;

/// A new Version of a Node's ID mark, to be written before any ID it reserves is issued.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// The Version's ID, the last ID of the reservation.
    pub id: BruceId,
    /// The mark's Object ID: its first Version's ID.
    pub object_id: BruceId,
    /// The Version it follows, none for the first.
    pub predecessor: Option<BruceId>,
    /// The mark itself.
    pub mark: IdMark,
}

impl Mark {
    /// The mark as the Node writes it, as its Author, in its ID marks in its own SC, signed at the time given.
    pub fn record(&self, node_sc: &BruceId, signed_at: Time) -> anyhow::Result<Record> {
        Ok(Record::Object(
            Object::builder()
                .with_id(self.id)
                .with_object_id(self.object_id)
                .with_predecessors(self.predecessor.into_iter().collect::<Vec<_>>())
                .with_sequence(Index::NodeIdMarks.sequence(self.mark.node())?)
                .with_security_context(*node_sc)
                .with_author(*self.mark.node())
                .with_signed_at(signed_at)
                .with_content_type("application/json")
                .with_payload(serde_json::to_string(&self.mark).context("Unable to write an ID mark as JSON")?)
                .build()
                .context("Unable to make an ID mark's record")?,
        ))
    }

    /// Where the mark is kept: its index's Kind and its sort key, the Block's Prefix.
    pub fn place(&self) -> (&'static str, SortKey) {
        (Index::NodeIdMarks.kind(), SortKey::Entry(self.mark.block().clone()))
    }
}

/// Where a Node's marks are written: its store, or, at a Founding, the Founding's own records.
pub trait MarkWriter {
    /// Writes the mark, durably, before the IDs it reserves are issued.
    fn write(&mut self, mark: Mark) -> anyhow::Result<()>;
}

/// At a Founding, the marks are kept to be written with the Founding's records, in the same batch, so that no ID it
/// issues is stored without the mark which reserved it.
impl MarkWriter for Vec<Mark> {
    fn write(&mut self, mark: Mark) -> anyhow::Result<()> {
        self.push(mark);
        Ok(())
    }
}

/// A running Node's marks, written to its store, signed by the Node.
pub struct StoreMarks<'a> {
    storage: &'a FileStorage,
    node_sc: BruceId,
    signer: &'a dyn NodeSigner,
}

impl<'a> StoreMarks<'a> {
    /// The marks of the Node whose own SC and signer are given, in its store.
    pub fn new(storage: &'a FileStorage, node_sc: BruceId, signer: &'a dyn NodeSigner) -> StoreMarks<'a> {
        StoreMarks {
            storage,
            node_sc,
            signer,
        }
    }
}

impl MarkWriter for StoreMarks<'_> {
    fn write(&mut self, mark: Mark) -> anyhow::Result<()> {
        let node = *mark.mark.node();
        let domain = *self.storage.domain();
        // The Node's Key, from its public records, against which its own signature is checked.
        let held = self
            .storage
            .get(
                &hash_key(
                    &domain,
                    Index::PrincipalRecord.kind(),
                    &Index::PrincipalRecord.sequence(&node)?,
                ),
                &self.signer.key().canonical(),
            )?
            .with_context(|| format!("The store holds no Key {} of the Node {node}", self.signer.key()))?;
        let Record::Object(object) = read::<Record>(held.value().submission())? else {
            bail!("{} is not a Key's record", self.signer.key());
        };
        let key: Key = serde_json::from_str(object.payload()).context("The Node's Key does not parse")?;
        let keys = crate::record::KeyMap(std::collections::HashMap::from([(*self.signer.key(), key)]));
        let now = self.storage.now()?;
        let signed_at = self.signer.signing_time(now)?;
        let (kind, sort) = mark.place();
        let item = Notary {
            principal: node,
            domain,
            signer: self.signer,
            keys: &keys,
            delegations: &crate::delegation::NoDelegations,
        }
        .admit(
            &submit(&mark.record(&self.node_sc, signed_at)?, self.signer)?,
            kind,
            &sort,
            now,
        )?;
        match self.storage.put(&item, None)? {
            Stored::New | Stored::Superseded { .. } => Ok(()),
            stored => bail!("The ID mark {} was not stored: {stored:?}", mark.id),
        }
    }
}

/// What a Node issues IDs from: Base IDs from its sub-Block, or Type 1 IDs, the Indexes it allocates under its own
/// Base ID, which the IDs of later Versions are (records.md Section 2.6), so that its sub-Block is spent only on what
/// it makes.
#[derive(Debug, Clone, PartialEq)]
pub struct Range {
    /// The Prefix the mark is kept at: the sub-Block's, or, for Indexes, the Base ID's every character.
    block: String,
    kind: RangeKind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum RangeKind {
    /// Base IDs from a sub-Block, counted from its first ID, of which it holds `size`.
    SubBlock { first: BaseId, size: u128 },
    /// Type 1 IDs under a Base ID, counted from Index 0.
    Indexes { base: BaseId },
}

impl Range {
    /// The sub-Block of this Prefix, whose first ID is given, which must start with it.
    pub fn sub_block(block: &str, first: BaseId) -> anyhow::Result<Range> {
        ensure!(
            block.len() <= BASE_CHARACTERS,
            "{block} is longer than a Base ID, so it is not a Prefix"
        );
        ensure!(
            BruceId::new_base(first).canonical()[1..].starts_with(block),
            "{} is not in the sub-Block {block}",
            BruceId::new_base(first)
        );
        let size = 32u128
            .checked_pow((BASE_CHARACTERS - block.len()) as u32)
            .with_context(|| format!("The sub-Block {block} is too large to count"))?;
        Ok(Range {
            block: block.to_string(),
            kind: RangeKind::SubBlock { first, size },
        })
    }

    /// The sub-Block of this Prefix, from its first ID, the Prefix followed by zeros.
    pub fn from_prefix(block: &str) -> anyhow::Result<Range> {
        let zeros = BASE_CHARACTERS
            .checked_sub(block.len())
            .with_context(|| format!("{block} is longer than a Base ID, so it is not a Prefix"))?;
        let first = BruceId::parse_str(&format!("0{block}{}", "0".repeat(zeros)))
            .map_err(|error| anyhow::anyhow!("{block} is not a Prefix: {error:?}"))?;
        let first = first
            .as_base()
            .with_context(|| format!("{block} is not a Base ID's Prefix"))?;
        Range::sub_block(block, first)
    }

    /// The Indexes under the Base ID given, the Node's own.
    pub fn indexes(base: &BruceId) -> anyhow::Result<Range> {
        let Some(base) = base.as_base() else {
            bail!("{base} is not a Base ID, so nothing is issued under it");
        };
        Ok(Range {
            block: BruceId::new_base(base).canonical()[1..].to_string(),
            kind: RangeKind::Indexes { base },
        })
    }

    /// The Prefix at which the range's mark is kept.
    pub fn block(&self) -> &str {
        &self.block
    }

    /// How many IDs it holds.
    pub fn size(&self) -> u128 {
        match self.kind {
            RangeKind::SubBlock { size, .. } => size,
            RangeKind::Indexes { .. } => u128::MAX,
        }
    }

    /// Its ID `offset` from the start.
    pub fn nth(&self, offset: u128) -> anyhow::Result<BruceId> {
        match self.kind {
            RangeKind::SubBlock { first, .. } => nth(first, offset),
            RangeKind::Indexes { base } => Ok(BruceId::new_allocated(base, BaseId::from_u128(offset))),
        }
    }

    /// How far from the start `id` is.
    fn offset(&self, id: &BruceId) -> anyhow::Result<u128> {
        match self.kind {
            RangeKind::SubBlock { first, .. } => {
                let Some(base) = id.as_base() else {
                    bail!("{id} is not a Base ID");
                };
                ensure!(
                    base.high() == first.high() && base.low() >= first.low(),
                    "{id} is not after {}",
                    BruceId::new_base(first)
                );
                Ok(base.low() - first.low())
            }
            RangeKind::Indexes { base } => match (id.base_id(), id.index()) {
                (Some(under), Some(IdIndex::Allocated(index))) if under == base && index.high() == 0 => Ok(index.low()),
                _ => bail!("{id} is not a Type 1 ID under {}", BruceId::new_base(base)),
            },
        }
    }
}

/// Issues a Node's IDs from one range, in order, never twice.
pub struct NodeAllocator<W: MarkWriter> {
    node: BruceId,
    range: Range,
    /// The offset of the next ID to issue.
    next: u128,
    /// The offset of the first ID not reserved; the one before it is the current reservation's mark's, which is
    /// issued to nothing else.
    end: u128,
    /// The mark's Object ID and its head, once one is written.
    head: Option<(BruceId, BruceId)>,
    writer: W,
}

impl<W: MarkWriter> NodeAllocator<W> {
    /// The allocator of a range from which nothing has been issued, such as a Founding's.
    pub fn fresh(node: BruceId, range: Range, writer: W) -> NodeAllocator<W> {
        NodeAllocator {
            node,
            range,
            next: 0,
            end: 0,
            head: None,
            writer,
        }
    }

    /// The allocator of a range whose mark the store holds, issuing from where the mark says. A range with no mark is
    /// an error, never taken as fresh, since the Node cannot tell what it issued before.
    pub fn open(storage: &FileStorage, node: BruceId, range: Range, writer: W) -> anyhow::Result<NodeAllocator<W>> {
        let block = range.block();
        let hash = hash_key(
            storage.domain(),
            Index::NodeIdMarks.kind(),
            &Index::NodeIdMarks.sequence(&node)?,
        );
        let held = storage.get(&hash, block)?.with_context(|| {
            format!("The store holds no ID mark of {node} for {block}, so it cannot tell which IDs were issued")
        })?;
        let Record::Object(object) = read::<Record>(held.value().submission())? else {
            bail!("The ID mark of {node} for {block} is not an Object's Version");
        };
        let mark: IdMark = serde_json::from_str(object.payload()).context("The ID mark does not parse")?;
        ensure!(
            *mark.node() == node && mark.block() == block,
            "The ID mark at {block} is not of {node} for {block}"
        );
        let next = range.offset(mark.reserved_to())?;
        Ok(NodeAllocator {
            node,
            range,
            next,
            end: next,
            head: Some((*object.object_id(), *object.id())),
            writer,
        })
    }

    /// The allocator of a range, from its mark if the store holds one, or else as fresh: a range with no mark has had
    /// nothing issued from it, since a mark is written before any ID it reserves is issued.
    pub fn resume(storage: &FileStorage, node: BruceId, range: Range, writer: W) -> anyhow::Result<NodeAllocator<W>> {
        let hash = hash_key(
            storage.domain(),
            Index::NodeIdMarks.kind(),
            &Index::NodeIdMarks.sequence(&node)?,
        );
        if storage.get(&hash, range.block())?.is_some() {
            NodeAllocator::open(storage, node, range, writer)
        } else {
            Ok(NodeAllocator::fresh(node, range, writer))
        }
    }

    /// How many of the range's IDs are spent: issued, or skipped after a restart.
    pub fn spent(&self) -> u128 {
        self.next
    }

    /// Whether the range has an ID left to issue.
    pub fn has_room(&self) -> bool {
        self.next + 1 < self.end || self.next.max(self.end) + 1 < self.range.size()
    }

    /// The writer of the marks, from which a Founding takes those it must write.
    pub fn writer_mut(&mut self) -> &mut W {
        &mut self.writer
    }

    /// Issues the next ID, which must be `expected`; for a Founding, whose IDs are constants which the code relies
    /// on.
    ///
    /// # Panics
    ///
    /// If the next ID is not `expected`, which only a fault in the code can cause: the constants are out of order, or
    /// the allocator did not start at the sub-Block's first ID.
    pub fn claim(&mut self, expected: BruceId) -> anyhow::Result<()> {
        let issued = self.next()?;
        assert_eq!(
            issued, expected,
            "The allocator issued {issued} where the code expected {expected}"
        );
        Ok(())
    }

    /// Reserves the next batch, after the current one and its mark, writing its mark before any of it is issued. A
    /// Founding reserves its Node's first Indexes so, so that their mark is written with it.
    pub fn reserve(&mut self) -> anyhow::Result<()> {
        self.next = self.next.max(self.end);
        let end = self.next.saturating_add(RESERVATION).min(self.range.size());
        ensure!(
            end > self.next + 1,
            "The range {} is used up; the Node needs another",
            self.range.block()
        );
        let id = self.range.nth(end - 1)?;
        let mark = Mark {
            id,
            object_id: self.head.map_or(id, |(object, _)| object),
            predecessor: self.head.map(|(_, head)| head),
            mark: IdMark::builder()
                .with_node(self.node)
                .with_block(self.range.block().to_string())
                .with_reserved_to(self.range.nth(end)?)
                .build()
                .context("Unable to make an ID mark")?,
        };
        let object = mark.object_id;
        self.writer.write(mark)?;
        self.head = Some((object, id));
        self.end = end;
        Ok(())
    }
}

impl<W: MarkWriter> Allocator for NodeAllocator<W> {
    fn next(&mut self) -> anyhow::Result<BruceId> {
        if self.next + 1 >= self.end {
            self.reserve()?;
        }
        let id = self.range.nth(self.next)?;
        self.next += 1;
        Ok(id)
    }
}

/// Issues a Node's Base IDs from every sub-Block granted to it, in the order they were granted, moving to the next as
/// each is used up, and saying when half of what it holds is spent, which is when the Node asks for another
/// ([`crate::node::Node::tend`]), so that a grant has the other half's time to reach every Node
/// before anything is issued from it (domains.md Section 2.2).
pub struct SubBlockAllocator<'a> {
    storage: &'a FileStorage,
    node: BruceId,
    node_sc: BruceId,
    signer: &'a dyn NodeSigner,
    /// The Domain's sub-Blocks, the Owned Sequence of the grants.
    sub_blocks: BruceId,
    /// The Node's sub-Blocks, in the order granted, as last read.
    held: Vec<String>,
    /// Which of them is issuing, or, when none is, the first which has not been tried.
    current: usize,
    /// The allocator of the sub-Block issuing, none when every one the Node holds is used up, until another is
    /// granted.
    allocator: Option<NodeAllocator<StoreMarks<'a>>>,
}

impl<'a> SubBlockAllocator<'a> {
    /// The allocator of the Node's sub-Blocks, as the Domain's sub-Blocks grant them, issuing from the first with room,
    /// or from none, if every one is used up, so that a Node which restarts while it waits for a grant can still run
    /// and ask for one.
    pub fn open(
        storage: &'a FileStorage,
        node: BruceId,
        node_sc: BruceId,
        signer: &'a dyn NodeSigner,
        sub_blocks: BruceId,
    ) -> anyhow::Result<SubBlockAllocator<'a>> {
        let held = Self::read(storage, &node, &sub_blocks)?;
        let mut current = 0;
        let mut allocator = None;
        while let Some(prefix) = held.get(current) {
            let range = Range::from_prefix(prefix)?;
            let resumed = NodeAllocator::resume(storage, node, range, StoreMarks::new(storage, node_sc, signer))?;
            if resumed.has_room() {
                allocator = Some(resumed);
                break;
            }
            current += 1;
        }
        Ok(SubBlockAllocator {
            storage,
            node,
            node_sc,
            signer,
            sub_blocks,
            held,
            current,
            allocator,
        })
    }

    /// The Node's sub-Blocks, in the order granted.
    fn read(storage: &FileStorage, node: &BruceId, sub_blocks: &BruceId) -> anyhow::Result<Vec<String>> {
        Ok(crate::owned::of_node(
            &crate::owned::held(&crate::owned::grants(storage, sub_blocks)?),
            node,
        ))
    }

    /// Whether half or more of the IDs of the Node's sub-Blocks are spent, so that it should ask for another, reading
    /// the grants again for any made since.
    pub fn needs_more(&mut self) -> anyhow::Result<bool> {
        self.held = Self::read(self.storage, &self.node, &self.sub_blocks)?;
        let mut total = 0u128;
        let mut spent = 0u128;
        for (n, prefix) in self.held.iter().enumerate() {
            let size = Range::from_prefix(prefix)?.size();
            total += size;
            spent += match n.cmp(&self.current) {
                std::cmp::Ordering::Less => size,
                std::cmp::Ordering::Equal => self.allocator.as_ref().map_or(0, NodeAllocator::spent),
                std::cmp::Ordering::Greater => 0,
            };
        }
        Ok(spent * 2 >= total)
    }
}

impl Allocator for SubBlockAllocator<'_> {
    fn next(&mut self) -> anyhow::Result<BruceId> {
        loop {
            if let Some(allocator) = self.allocator.as_mut().filter(|allocator| allocator.has_room()) {
                return allocator.next();
            }
            let index = if self.allocator.is_some() {
                self.current + 1
            } else {
                self.current
            };
            self.held = Self::read(self.storage, &self.node, &self.sub_blocks)?;
            let prefix = self
                .held
                .get(index)
                .with_context(|| format!("{} has used up its sub-Blocks; it needs another", self.node))?;
            let range = Range::from_prefix(prefix)?;
            self.allocator = Some(NodeAllocator::resume(
                self.storage,
                self.node,
                range,
                StoreMarks::new(self.storage, self.node_sc, self.signer),
            )?);
            self.current = index;
        }
    }
}

/// The ID `offset` after `first`.
pub(crate) fn nth(first: BaseId, offset: u128) -> anyhow::Result<BruceId> {
    let low = first.low().checked_add(offset).context("The Block has too few IDs")?;
    let id = BaseId::new(first.high(), low).context("The Block has too few IDs")?;
    Ok(BruceId::new_base(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: &str = "0000000000000000ZJ7001";

    fn first() -> BaseId {
        BruceId::from_literal("Z-J70-010-000").as_base().unwrap()
    }

    #[test]
    fn a_reservation_is_marked_before_its_ids_are_issued_and_its_last_is_the_marks() {
        let node = BruceId::from_literal("Z-J70-010-000");
        let mut allocator = NodeAllocator::fresh(node, Range::sub_block(BLOCK, first()).unwrap(), Vec::new());
        allocator.claim(node).unwrap();
        assert_eq!(
            allocator.writer_mut().len(),
            1,
            "the mark is written at the first ID issued"
        );
        let mark = allocator.writer_mut()[0].clone();
        assert_eq!(mark.id, nth(first(), RESERVATION - 1).unwrap());
        assert_eq!(mark.object_id, mark.id, "a first Version");
        assert_eq!(*mark.mark.reserved_to(), nth(first(), RESERVATION).unwrap());

        let mut issued = vec![node];
        for _ in 1..RESERVATION {
            issued.push(allocator.next().unwrap());
        }
        assert!(!issued.contains(&mark.id), "the mark's ID is issued to nothing else");
        let last = issued.len() - 1;
        assert_eq!(issued[last - 1], nth(first(), RESERVATION - 2).unwrap());
        assert_eq!(
            issued[last],
            nth(first(), RESERVATION).unwrap(),
            "the next reservation follows"
        );
        let second = allocator.writer_mut()[1].clone();
        assert_eq!(second.object_id, mark.id, "one Object, a mark per Block");
        assert_eq!(second.predecessor, Some(mark.id));
        assert_eq!(second.id, nth(first(), 2 * RESERVATION - 1).unwrap());
    }

    #[test]
    fn a_founded_node_issues_after_its_founding_and_after_a_restart() {
        use crate::founding::{Founding, FoundingIds, found};
        use crate::record::{Ed25519Signer, SUITE_1};

        let first_of_block = BruceId::from_literal("Z-J70-000-000").as_base().unwrap();
        let founding = Founding {
            name: None,
            block: "0000000000000000ZJ70".to_string(),
            first: first_of_block,
            sub_block: BLOCK.to_string(),
            sub_block_first: first(),
            founder_name: "Alice".to_string(),
            device_name: "Alice's laptop".to_string(),
            cipher_suite: SUITE_1,
            now: Time::parse("2026-12-11T10:00:00Z").unwrap(),
        };
        let ids = FoundingIds::new(first_of_block, first()).unwrap();
        let founder = Ed25519Signer::generate(ids.founder_key).unwrap();
        let node = crate::record::MonotonicSigner::new(Ed25519Signer::generate(ids.node_key).unwrap());
        let founded = found(&founding, &ids, &founder, &node).unwrap();
        let root = crate::testing::TestDir::new("allocator");
        let storage = FileStorage::open(&root.path().join(crate::storage::ROOT), &ids.domain).unwrap();
        crate::founding::store_founded(&storage, &founded).unwrap();

        // The Founding reserved the sub-Block's first 128 IDs, so the Node issues next from the second reservation,
        // marking it first.
        let open = |storage| {
            NodeAllocator::open(
                storage,
                ids.node,
                Range::sub_block(BLOCK, first()).unwrap(),
                StoreMarks::new(storage, ids.node_sc, &node),
            )
        };
        let mut allocator = open(&storage).unwrap();
        assert_eq!(allocator.next().unwrap(), nth(first(), RESERVATION).unwrap());
        assert_eq!(allocator.next().unwrap(), nth(first(), RESERVATION + 1).unwrap());
        drop(allocator);

        // After a restart, the rest of that reservation is skipped.
        let mut allocator = open(&storage).unwrap();
        assert_eq!(allocator.next().unwrap(), nth(first(), 2 * RESERVATION).unwrap());
        let hash = hash_key(
            &ids.domain,
            Index::NodeIdMarks.kind(),
            &Index::NodeIdMarks.sequence(&ids.node).unwrap(),
        );
        let head = storage.get(&hash, BLOCK).unwrap().unwrap();
        assert_eq!(*head.value().id(), nth(first(), 3 * RESERVATION - 1).unwrap());
        assert_eq!(
            head.value().object_id(),
            Some(&ids.id_mark),
            "one Object, each reservation a Version"
        );

        // The Node's Indexes, under its own Base ID, have a mark of their own, which the Founding wrote, so that they
        // too go on after a restart.
        let indexes = |storage| {
            NodeAllocator::open(
                storage,
                ids.node,
                Range::indexes(&ids.node).unwrap(),
                StoreMarks::new(storage, ids.node_sc, &node),
            )
        };
        let under = |index: u128| BruceId::new_allocated(first(), BaseId::from_u128(index));
        let mut allocator = indexes(&storage).unwrap();
        assert_eq!(allocator.next().unwrap(), under(RESERVATION));
        drop(allocator);
        let mut allocator = indexes(&storage).unwrap();
        assert_eq!(allocator.next().unwrap(), under(2 * RESERVATION));
        let head = storage
            .get(&hash, &BruceId::new_base(first()).canonical()[1..])
            .unwrap()
            .unwrap();
        assert_eq!(*head.value().id(), under(3 * RESERVATION - 1));
        assert_eq!(head.value().object_id(), Some(&ids.index_mark));
    }

    #[test]
    #[should_panic(expected = "where the code expected")]
    fn a_claim_out_of_order_panics() {
        let node = BruceId::from_literal("Z-J70-010-000");
        let mut allocator = NodeAllocator::fresh(node, Range::sub_block(BLOCK, first()).unwrap(), Vec::new());
        allocator.claim(BruceId::from_literal("Z-J70-010-001")).unwrap();
    }

    #[test]
    fn a_sub_block_is_used_up_short_of_its_end() {
        let first = BruceId::from_literal("Z-J70-010-000").as_base().unwrap();
        let block = "0000000000000000ZJ7001000";
        let mut allocator = NodeAllocator::fresh(
            BruceId::new_base(first),
            Range::sub_block(block, first).unwrap(),
            Vec::new(),
        );
        for _ in 0..31 {
            allocator.next().unwrap();
        }
        assert!(allocator.next().is_err(), "32 IDs, the last the mark's");
    }
}
