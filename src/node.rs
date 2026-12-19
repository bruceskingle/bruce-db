//! A Trusted Node at work: its Perimeter, the allocator of the IDs it issues, and the upkeep it does between
//! submissions, which its host runs on a timer, [`Node::tend`] once at a time, or [`Node::run`] on a thread of its own.
//!
//! The upkeep is the Domain's sub-Blocks (domains.md Section 2.2): the sequencer answers the requests made of it, and a
//! Node with half its IDs spent asks for another sub-Block, once, so that the grant has the other half's time to reach
//! it before it is needed. Replication, when it is built, is the rest of a Node's upkeep, and is done here too.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow};
use bruce_graphql::bruce_id::BruceId;

use crate::allocator::{NodeAllocator, Range, StoreMarks, SubBlockAllocator};
use crate::perimeter::{Answer, Perimeter};
use crate::record::{Allocator, NodeSigner};
use crate::scalars::Time;
use crate::storage::FileStorage;

/// How often [`Node::run`] looks for a stop between passes, so that a host is not kept waiting a whole interval.
const STOP_CHECK: Duration = Duration::from_millis(100);

/// A Trusted Node of a Domain whose store it holds.
pub struct Node<'a> {
    storage: &'a FileStorage,
    perimeter: Perimeter<'a>,
    /// Issues the Base IDs the Node gives out, from the sub-Blocks granted to it.
    allocator: Mutex<SubBlockAllocator<'a>>,
}

/// What one pass of a Node's upkeep did.
#[derive(Debug, Default)]
pub struct Tended {
    /// The Node's answers to other Nodes' sub-Block requests, as the sequencer, in the order they were made.
    pub decided: Vec<Answer>,
    /// The Node's request for another sub-Block, or, as the sequencer, its grant to itself, if it asked for one.
    pub asked: Option<Answer>,
}

impl Tended {
    /// Whether anything was refused, which, as the Node's own records, means something is wrong with the Node.
    pub fn refusals(&self) -> impl Iterator<Item = &Answer> {
        self.decided
            .iter()
            .chain(&self.asked)
            .filter(|answer| matches!(answer, Answer::Rejected { .. }))
    }
}

/// Refuses every ID: the allocator of a Perimeter opened only to read, before the Node's own allocators can be.
struct NoIds;

impl Allocator for NoIds {
    fn next(&mut self) -> anyhow::Result<BruceId> {
        Err(anyhow!("This Perimeter was opened only to read"))
    }
}

impl<'a> Node<'a> {
    /// The Node given, of the Domain whose store is given, signing with its Key's signer. Its own SC, where its marks
    /// are kept, is read from its Principal's record, and its allocators go on from their marks.
    pub fn open(storage: &'a FileStorage, node: BruceId, signer: &'a dyn NodeSigner) -> anyhow::Result<Node<'a>> {
        let reading = Perimeter::open(storage, node, signer, Box::new(NoIds))?;
        let node_sc = *reading
            .principal(&node)?
            .with_context(|| format!("The store holds no record of the Node {node}"))?
            .security_context();
        let sub_blocks = *reading.domain().sub_blocks();
        let indexes = NodeAllocator::open(
            storage,
            node,
            Range::indexes(&node)?,
            StoreMarks::new(storage, node_sc, signer),
        )?;
        Ok(Node {
            storage,
            perimeter: Perimeter::open(storage, node, signer, Box::new(indexes))?,
            allocator: Mutex::new(SubBlockAllocator::open(storage, node, node_sc, signer, sub_blocks)?),
        })
    }

    /// The Node's Perimeter, which admits what is submitted to it.
    pub fn perimeter(&self) -> &Perimeter<'a> {
        &self.perimeter
    }

    /// The next Base ID the Node issues, for a record of its own or for a Client which asks it for IDs.
    pub fn next_id(&self) -> anyhow::Result<BruceId> {
        self.allocator
            .lock()
            .map_err(|_| anyhow!("The allocator's lock was poisoned by a panic"))?
            .next()
    }

    /// One pass of the Node's upkeep, at the time given: as the sequencer of the Domain's sub-Blocks, it answers the
    /// requests waiting; then, if half its IDs are spent and it has no request of its own waiting, it asks for another
    /// sub-Block, which the sequencer grants itself at once.
    pub fn tend(&self, now: Time) -> anyhow::Result<Tended> {
        let mut tended = Tended::default();
        if self.perimeter.is_sub_block_sequencer()? {
            tended.decided = self.perimeter.decide_sub_block_requests(now)?;
        }
        let needs_more = self
            .allocator
            .lock()
            .map_err(|_| anyhow!("The allocator's lock was poisoned by a panic"))?
            .needs_more()?;
        if needs_more && self.perimeter.pending_sub_block_request()?.is_none() {
            tended.asked = Some(self.perimeter.request_sub_block(now)?);
        }
        Ok(tended)
    }

    /// Tends the Node every `interval`, by the store's clock, until `stop` is set, logging what goes wrong and going
    /// on, since a pass which fails, e.g. for a full disk, may succeed later.
    pub fn run(&self, interval: Duration, stop: &AtomicBool) {
        while !stop.load(Ordering::Relaxed) {
            let started = Instant::now();
            match self.storage.now().and_then(|now| self.tend(now)) {
                Ok(tended) => {
                    for refused in tended.refusals() {
                        log::warn!("The Node's own upkeep was refused: {refused:?}");
                    }
                }
                Err(error) => log::warn!("The Node's upkeep failed: {error:#}"),
            }
            while !stop.load(Ordering::Relaxed) && started.elapsed() < interval {
                std::thread::sleep(STOP_CHECK.min(interval.saturating_sub(started.elapsed())));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::founding::{Founding, FoundingIds, found, store_founded};
    use crate::owned;
    use crate::record::{Ed25519Signer, MonotonicSigner, SUITE_1};
    use crate::testing::TestDir;

    /// A founded Domain whose Node's first sub-Block, `Z-J70-010-0XX`, has 1,024 IDs, so that half is soon spent.
    struct Fixture {
        _root: TestDir,
        storage: FileStorage,
        ids: FoundingIds,
        node: MonotonicSigner<Ed25519Signer>,
    }

    const SUB_BLOCK: &str = "0000000000000000ZJ700100";

    fn fixture(name: &str) -> Fixture {
        let first = BruceId::from_literal("Z-J70-000-000").as_base().unwrap();
        let sub_block_first = BruceId::from_literal("Z-J70-010-000").as_base().unwrap();
        let now = Time::new(time::OffsetDateTime::now_utc().replace_nanosecond(0).unwrap()).unwrap();
        let founding = Founding {
            name: Some("Alice's household".to_string()),
            block: "0000000000000000ZJ70".to_string(),
            first,
            sub_block: SUB_BLOCK.to_string(),
            sub_block_first,
            founder_name: "Alice".to_string(),
            device_name: "Alice's laptop".to_string(),
            cipher_suite: SUITE_1,
            now,
        };
        let ids = FoundingIds::new(first, sub_block_first).unwrap();
        let founder = Ed25519Signer::generate(ids.founder_key).unwrap();
        let node = MonotonicSigner::new(Ed25519Signer::generate(ids.node_key).unwrap());
        let root = TestDir::new(name);
        let storage = FileStorage::open(&root.path().join(crate::storage::ROOT), &ids.domain).unwrap();
        store_founded(&storage, &found(&founding, &ids, &founder, &node).unwrap()).unwrap();
        Fixture {
            _root: root,
            storage,
            ids,
            node,
        }
    }

    impl Fixture {
        fn node(&self) -> Node<'_> {
            Node::open(&self.storage, self.ids.node, &self.node).unwrap()
        }

        fn held(&self) -> Vec<String> {
            owned::of_node(
                &owned::held(&owned::grants(&self.storage, &self.ids.sub_blocks).unwrap()),
                &self.ids.node,
            )
        }

        fn tend(&self, node: &Node) -> Tended {
            let tended = node.tend(self.storage.now().unwrap()).unwrap();
            assert_eq!(tended.refusals().count(), 0, "{tended:?}");
            tended
        }
    }

    #[test]
    fn the_sequencer_grants_itself_another_sub_block_once_when_half_is_spent() {
        let fixture = fixture("node-half");
        let node = fixture.node();
        let tended = fixture.tend(&node);
        assert!(
            tended.decided.is_empty() && tended.asked.is_none(),
            "nothing to do: {tended:?}"
        );
        while !node.allocator.lock().unwrap().needs_more().unwrap() {
            node.next_id().unwrap();
        }
        assert!(fixture.tend(&node).asked.is_some(), "half is spent, so it asks");
        assert_eq!(
            fixture.held().len(),
            2,
            "and, as the sequencer, is granted another at once"
        );
        assert!(fixture.tend(&node).asked.is_none(), "a quarter of the two is spent");
    }

    #[test]
    fn a_node_whose_sub_blocks_are_used_up_still_opens_and_asks_for_another() {
        let fixture = fixture("node-spent");
        {
            let node = fixture.node();
            while node.next_id().is_ok() {}
        }
        // After a restart, with nothing left to issue, the Node opens and runs, and its upkeep gets it another.
        let node = fixture.node();
        assert!(node.next_id().is_err(), "nothing to issue until another is granted");
        assert!(fixture.tend(&node).asked.is_some());
        let granted = fixture.held();
        assert_eq!(granted.len(), 2);
        let id = node.next_id().unwrap();
        assert_eq!(
            id,
            Range::from_prefix(&granted[1]).unwrap().nth(0).unwrap(),
            "from the new one's first"
        );
    }

    #[test]
    fn run_tends_until_stopped() {
        let fixture = fixture("node-run");
        let node = fixture.node();
        while !node.allocator.lock().unwrap().needs_more().unwrap() {
            node.next_id().unwrap();
        }
        let stop = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| node.run(Duration::from_millis(10), &stop));
            let deadline = Instant::now() + Duration::from_secs(10);
            while fixture.held().len() < 2 && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            stop.store(true, Ordering::Relaxed);
        });
        assert_eq!(fixture.held().len(), 2, "run asked for another sub-Block");
    }
}
