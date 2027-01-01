//! A Trusted Node at work: its Perimeter, the allocator of the IDs it issues, and the upkeep it does between
//! submissions, which its host runs on a timer, [`Node::tend`] once at a time, or [`Node::run`] on a thread of its own.
//!
//! The upkeep is the Domain's sub-Blocks (domains.md Section 2.2): the sequencer answers the requests made of it, and a
//! Node with half its IDs spent asks for another sub-Block, once, so that the grant has the other half's time to reach
//! it before it is needed; and the records held aside, tried again.
//!
//! A Node replicates by the single-writer feed (replication.md Section 3): it serves its store's Journal to readers,
//! [`Node::changes`], leaving out what a reader may not see and what came from it, and it pulls from its peers,
//! [`Node::pull`], storing what verifies, holding aside what cannot yet be verified, and keeping a Cursor for each.
//! How a page travels between Nodes, the transport, is the host's: `pull` is given a function which fetches one.
//!
//! A Node with no Cursor of a peer, or one told it is too far behind, makes a Full Copy (replication.md Section 5,
//! [`Node::copy`]), and [`Node::replicate`] does whichever is needed.
//!
//! A reader may ask a Node to hold its request until there is something to serve it ([`Node::changes_held`]), as its
//! [`Pace`] says, and the Node holds as many as it has room for.
//!
//! A Client on the Node's own machine follows a Sequence or an SC in its store the same way ([`Node::follow`]).

mod copy;
mod follow;
mod hold;

pub use copy::{Copied, CopyAnswer, CopyToken, Part};
pub use follow::{Followed, Following};
pub use hold::{COME_BACK_AFTER, DEFAULT_HELD, MAX_WAIT, Pace};

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow};
use bruce_graphql::bruce_id::BruceId;

use crate::allocator::{NodeAllocator, Range, StoreMarks, SubBlockAllocator};
use crate::perimeter::{Answer, Perimeter, Receipt};
use crate::record::{Allocator, NodeSigner, read};
use crate::records::{Item, Permission, Record};
use crate::scalars::Time;
use crate::storage::{Cursor, Feed, FileStorage};
use crate::transport::{self, ChangesRequest, CopyRequest, JoiningRequest, Request, Response};

/// How often [`Node::run`] looks for a stop between passes, so that a host is not kept waiting a whole interval.
const STOP_CHECK: Duration = Duration::from_millis(100);

/// How long a record is held aside before it is reported, a day as recommended (replication.md Section 3.4). To whom
/// is an open decision; until it is made, the report is a warning in the Node's log.
pub const HOLD_ASIDE_LIMIT: time::Duration = time::Duration::days(1);

/// The most records a Node serves in one page of its feed or of a Full Copy, whatever the reader asks, so that one
/// request costs a bounded read however it was made (replication.md Section 10, a Node's load).
pub const MAX_PAGE: usize = 1024;

/// The Permissions any one of which lets a reader be served an SC's records (replication.md Section 3.3).
const SERVED_TO: [Permission; 3] = [Permission::Read, Permission::Replicate, Permission::Serve];

/// A Trusted Node of a Domain whose store it holds.
pub struct Node<'a> {
    storage: &'a FileStorage,
    perimeter: Perimeter<'a>,
    /// Issues the Base IDs the Node gives out, from the sub-Blocks granted to it.
    allocator: Mutex<SubBlockAllocator<'a>>,
    /// Held while the Node takes what it pulled, so that two pulls do not hold aside, release and move Cursors at once.
    receiving: Mutex<()>,
    /// The readers' requests the Node holds until it has something to serve them.
    holds: hold::Holds,
    /// Set by [`Node::close`]: the Node takes nothing more from its pulls.
    closed: AtomicBool,
}

/// What one pass of a Node's upkeep did.
#[derive(Debug, Default)]
pub struct Tended {
    /// The Node's answers to other Nodes' sub-Block requests, as the sequencer, in the order they were made.
    pub decided: Vec<Answer>,
    /// The Node's request for another sub-Block, or, as the sequencer, its grant to itself, if it asked for one.
    pub asked: Option<Answer>,
    /// Records held aside which now verified, and were stored.
    pub released: usize,
    /// The Exceptions reported about records held aside.
    pub reported: Vec<Item>,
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

/// What a Node did with what it pulled from a peer.
#[derive(Debug, Default)]
pub struct Received {
    /// Records verified and stored, or already held.
    pub stored: usize,
    /// Records held aside, not yet verifiable.
    pub held_aside: usize,
    /// Records held aside before which now verified, and were stored.
    pub released: usize,
    /// Records which did not verify against the Keys they name, reported and not stored.
    pub invalid: usize,
    /// The Exceptions this Node reported meanwhile.
    pub reported: Vec<Item>,
    /// The peer said the Cursor is too far behind: the Node needs a Full Copy.
    pub too_far_behind: bool,
    /// Full Copies begun again, the copying Node having said the one under way had expired.
    pub copies_restarted: usize,
    /// The peer said to come back after this long, having no room for the request.
    pub come_back_after: Option<Duration>,
}

impl Received {
    /// Adds what another pull or copy received to this.
    fn add(&mut self, other: Received) {
        self.stored += other.stored;
        self.held_aside += other.held_aside;
        self.released += other.released;
        self.invalid += other.invalid;
        self.reported.extend(other.reported);
        self.too_far_behind |= other.too_far_behind;
        self.copies_restarted += other.copies_restarted;
        self.come_back_after = self.come_back_after.max(other.come_back_after);
    }

    /// Whether nothing at all was received.
    pub fn nothing(&self) -> bool {
        self.stored == 0 && self.held_aside == 0 && self.released == 0 && self.invalid == 0
    }
}

/// Whether a reader may be served the records of each SC, found once for each SC a page holds (replication.md Section
/// 3.3).
struct Served<'n, 'a> {
    node: &'n Node<'a>,
    reader: BruceId,
    scs: HashMap<BruceId, bool>,
}

impl<'n, 'a> Served<'n, 'a> {
    fn new(node: &'n Node<'a>, reader: &BruceId) -> Self {
        Served {
            node,
            reader: *reader,
            scs: HashMap::new(),
        }
    }

    /// Whether the reader holds Read, Replicate or Serve in the SC given.
    fn security_context(&mut self, sc: &BruceId) -> anyhow::Result<bool> {
        if let Some(may) = self.scs.get(sc) {
            return Ok(*may);
        }
        let held = self.node.perimeter.permissions(&self.reader, sc)?;
        let may = SERVED_TO.iter().any(|permission| held.contains(permission));
        self.scs.insert(*sc, may);
        Ok(may)
    }

    /// Whether the reader may be served the record given, by the SC it is in.
    fn record(&mut self, record: &Item) -> anyhow::Result<bool> {
        let sc = *read::<Record>(record.value().submission())?.security_context();
        self.security_context(&sc)
    }
}

/// What a request to the Node asks for.
// One is made for each request, so a copy's token needs no box.
#[allow(clippy::large_enum_variant)]
enum Asked {
    Changes(ChangesRequest),
    Copy(CopyRequest),
    Joining(JoiningRequest),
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
            receiving: Mutex::new(()),
            holds: hold::Holds::default(),
            closed: AtomicBool::new(false),
        })
    }

    /// The Node's time, its store's clock's.
    pub fn now(&self) -> anyhow::Result<Time> {
        self.storage.now()
    }

    /// The Node's store.
    pub fn storage(&self) -> &'a FileStorage {
        self.storage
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
        let mut received = Received::default();
        {
            let _receiving = self
                .receiving
                .lock()
                .map_err(|_| anyhow!("The receiving lock was poisoned by a panic"))?;
            self.retry_held_aside(now, &mut received)?;
        }
        tended.released = received.released;
        tended.reported = received.reported;
        Ok(tended)
    }

    /// The Node's feed as the reader given is served it (replication.md Section 3.3): its store's changes after the
    /// Cursor, without the records of SCs on which the reader holds no Read, Replicate or Serve, and without those
    /// which came from the reader, which would only go back. What is left out still moves the reader's Cursor on.
    pub fn changes(&self, reader: &BruceId, generation: u32, after: u64, limit: usize) -> anyhow::Result<Feed> {
        let mut feed = self.storage.changes(generation, after, limit.clamp(1, MAX_PAGE))?;
        if let Feed::Page { changes, .. } = &mut feed {
            let from_reader = reader.canonical();
            let mut served = Served::new(self, reader);
            let mut kept = Vec::with_capacity(changes.len());
            for change in changes.drain(..) {
                if change.from.as_deref() != Some(from_reader.as_str()) && served.record(&change.record)? {
                    kept.push(change);
                }
            }
            *changes = kept;
        }
        Ok(feed)
    }

    /// Answers a request made to the Node over HTTP (see [`crate::transport`]) at its time `now`, from a reader whose
    /// signature it verifies: a page of its feed, or of a Full Copy, as that reader may be served it. A failure of the
    /// Node's store is answered 500 and logged.
    pub fn handle(&self, request: &Request, now: Time) -> Response {
        let parsed = if let Some(changes) = ChangesRequest::parse(request.target) {
            changes.map(Asked::Changes)
        } else if let Some(copy) = CopyRequest::parse(request.target) {
            copy.map(Asked::Copy)
        } else if let Some(joining) = JoiningRequest::parse(request.target) {
            joining.map(Asked::Joining)
        } else {
            return Response::text(404, format!("{} is not a bruce-db request", request.target));
        };
        let asked = match parsed {
            Ok(asked) => asked,
            Err(error) => {
                return if request.method == "GET" {
                    Response::text(400, format!("{error:#}"))
                } else {
                    Response::text(405, format!("{} is asked for with GET", request.target))
                };
            }
        };
        if request.method != "GET" {
            return Response::text(405, format!("{} is asked for with GET", request.target));
        }
        let domain = match &asked {
            Asked::Changes(changes) => changes.domain,
            Asked::Copy(copy) => copy.domain,
            Asked::Joining(joining) => joining.domain,
        };
        if domain != *self.storage.domain() {
            return Response::text(404, format!("This Node holds no store of the Domain {domain}"));
        }
        let reader = match transport::authenticate(&self.perimeter.keys(), request, now) {
            Ok(reader) => reader,
            Err(error) => return Response::text(401, format!("{error:#}")),
        };
        let answered = match &asked {
            Asked::Changes(changes) => self
                .changes_held(&reader, changes)
                .and_then(|feed| Response::feed(&feed)),
            Asked::Copy(copy) => self
                .copy_page(&reader, copy.token.as_ref(), copy.limit)
                .and_then(|page| Response::json(&page)),
            Asked::Joining(_) => self
                .joining_records(&reader)
                .and_then(|records| Response::json(&records)),
        };
        match answered {
            Ok(response) => response,
            Err(error) => {
                log::warn!("Unable to answer {reader}'s {}: {error:#}", request.target);
                Response::text(500, format!("{error:#}"))
            }
        }
    }

    /// Pulls from the peer given every change after the Node's Cursor of it, a page at a time, with `fetch`, which
    /// asks the peer for the page after a Cursor by whatever transport the host has, until the peer has no more.
    pub fn pull(
        &self,
        peer: &BruceId,
        mut fetch: impl FnMut(&Cursor) -> anyhow::Result<Feed>,
        now: Time,
    ) -> anyhow::Result<Received> {
        let mut total = Received::default();
        loop {
            // A peer not pulled from before is read from its start, whatever its generation.
            let cursor = self.storage.cursor(peer)?.unwrap_or(Cursor {
                node: *peer,
                generation: 0,
                number: 0,
            });
            let feed = fetch(&cursor)?;
            let more = matches!(feed, Feed::Page { more: true, .. });
            let received = self.receive(peer, feed, now)?;
            let too_far_behind = received.too_far_behind;
            total.add(received);
            if !more || too_far_behind {
                return Ok(total);
            }
        }
    }

    /// Takes a page of the peer's feed: stores each record which verifies, holds aside each which cannot yet be
    /// verified, moves the Node's Cursor of the peer to the page's end, and then tries again what is held aside, which
    /// the page may have brought the Keys of.
    pub fn receive(&self, peer: &BruceId, feed: Feed, now: Time) -> anyhow::Result<Received> {
        let _receiving = self
            .receiving
            .lock()
            .map_err(|_| anyhow!("The receiving lock was poisoned by a panic"))?;
        let mut received = Received::default();
        anyhow::ensure!(!self.is_closed(), "The Node is closed, and takes no more records");
        let (generation, changes, last) = match feed {
            Feed::Page {
                generation,
                changes,
                last,
                ..
            } => (generation, changes, last),
            Feed::TooFarBehind { .. } => {
                received.too_far_behind = true;
                return Ok(received);
            }
            Feed::ComeBackLater { seconds } => {
                received.come_back_after = Some(Duration::from_secs(seconds.into()));
                return Ok(received);
            }
        };
        for change in &changes {
            self.take(peer, &change.record, &change.supersedes, &mut received, now)?;
        }
        self.storage.set_cursor(Cursor {
            node: *peer,
            generation,
            number: last,
        })?;
        self.retry_held_aside(now, &mut received)?;
        Ok(received)
    }

    /// Takes a record received from a peer, by the feed or a Full Copy, with the Versions it superseded, as a copy
    /// gives them: stores it if it verifies, holds it aside if it cannot yet be verified, and reports it if it does
    /// not verify against the Keys it names.
    fn take(
        &self,
        peer: &BruceId,
        record: &Item,
        supersedes: &[BruceId],
        received: &mut Received,
        now: Time,
    ) -> anyhow::Result<()> {
        match self.perimeter.receive_superseding(record, supersedes, peer, now)? {
            Receipt::Stored { reported, .. } => {
                received.stored += 1;
                received.reported.extend(reported);
            }
            Receipt::Unverified(reason) => {
                self.storage.hold_aside(record, supersedes, peer, &reason, now)?;
                received.held_aside += 1;
            }
            Receipt::Invalid { reported, .. } => {
                received.invalid += 1;
                received.reported.push(reported);
            }
        }
        Ok(())
    }

    /// Tries again each record held aside: stores those which now verify, drops those which do not verify against the
    /// Keys they name, and keeps the rest, warning once of each held longer than [`HOLD_ASIDE_LIMIT`].
    fn retry_held_aside(&self, now: Time, received: &mut Received) -> anyhow::Result<()> {
        let held = self.storage.held_aside()?;
        if held.is_empty() {
            return Ok(());
        }
        let mut still = Vec::new();
        for mut aside in held {
            match self
                .perimeter
                .receive_superseding(&aside.record, &aside.supersedes, &aside.from, now)?
            {
                Receipt::Stored { reported, .. } => {
                    received.released += 1;
                    received.reported.extend(reported);
                }
                Receipt::Invalid { reported, .. } => {
                    received.invalid += 1;
                    received.reported.push(reported);
                }
                Receipt::Unverified(reason) => {
                    if !aside.reported && aside.since.instant() + HOLD_ASIDE_LIMIT <= now.instant() {
                        log::warn!(
                            "{} from {} has been held aside since {}: {reason}",
                            aside.record.value().id(),
                            aside.from,
                            aside.since
                        );
                        aside.reported = true;
                    }
                    aside.reason = reason;
                    still.push(aside);
                }
            }
        }
        self.storage.set_held_aside(&still)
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
pub(crate) mod tests {
    use super::*;
    use crate::founding::{Founding, FoundingIds, found, store_founded};
    use crate::owned;
    use crate::record::{Ed25519Signer, MonotonicSigner, SUITE_1};
    use crate::testing::TestDir;
    use crate::transport::ChangesRequest;

    /// A founded Domain whose Node's first sub-Block, `Z-J70-010-0XX`, has 1,024 IDs, so that half is soon spent. Its
    /// store's clock is the computer's, moved on by `ahead`, so that a test can let hours end and kept hours expire.
    pub(crate) struct Fixture {
        _root: TestDir,
        pub(crate) storage: FileStorage,
        pub(crate) ids: FoundingIds,
        pub(crate) node: MonotonicSigner<Ed25519Signer>,
        /// The founder's signer, an Owner's, for what an Owner writes.
        pub(crate) founder: Ed25519Signer,
        ahead: std::sync::Arc<std::sync::atomic::AtomicI64>,
    }

    const SUB_BLOCK: &str = "0000000000000000ZJ700100";

    pub(crate) fn fixture(name: &str) -> Fixture {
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
        let ahead = std::sync::Arc::new(std::sync::atomic::AtomicI64::new(0));
        let seconds = ahead.clone();
        let storage = FileStorage::open_with_clock(
            &root.path().join(crate::storage::ROOT),
            &ids.domain,
            Box::new(move || {
                time::OffsetDateTime::now_utc() + time::Duration::seconds(seconds.load(Ordering::Relaxed))
            }),
        )
        .unwrap();
        store_founded(&storage, &found(&founding, &ids, &founder, &node).unwrap()).unwrap();
        Fixture {
            _root: root,
            storage,
            ids,
            node,
            founder,
            ahead,
        }
    }

    impl Fixture {
        pub(crate) fn node(&self) -> Node<'_> {
            Node::open(&self.storage, self.ids.node, &self.node).unwrap()
        }

        /// Moves the store's clock on by the time given.
        pub(crate) fn advance(&self, by: time::Duration) {
            self.ahead.fetch_add(by.whole_seconds(), Ordering::Relaxed);
        }

        /// Compacts every hour of the Journal, and lets the kept hours expire, so that the store's feed no longer
        /// reaches back to anything stored so far.
        pub(crate) fn forget_journal(&self) {
            self.advance(time::Duration::hours(1));
            while self.storage.compact().unwrap() {}
            self.advance(crate::storage::KEEP_HOURS + time::Duration::hours(1));
            self.storage.compact().unwrap();
        }

        /// A second store of the Domain, holding the Founding's records, as joining a Node to the Domain would begin
        /// it, and with no Cursor of the first: taken before the first stores anything else.
        pub(crate) fn second_store(&self, name: &str) -> (TestDir, FileStorage) {
            let root = TestDir::new(name);
            let storage = FileStorage::open(&root.path().join(crate::storage::ROOT), &self.ids.domain).unwrap();
            let generation = self.storage.generation().unwrap();
            let Feed::Page { changes, .. } = self.storage.changes(generation, 0, 10_000).unwrap() else {
                panic!("a page")
            };
            for change in &changes {
                storage.put(&change.record, Some(&self.ids.node.canonical())).unwrap();
            }
            (root, storage)
        }

        /// Every record a store holds, by hash key, in sort key order, without the Record Index's.
        pub(crate) fn records(storage: &FileStorage) -> Vec<(String, Vec<Item>)> {
            storage
                .hash_keys()
                .unwrap()
                .into_iter()
                .map(|hash| {
                    let mut records = Vec::new();
                    storage
                        .query(&hash, "".."\u{10FFFF}", &mut |record| {
                            records.push(record);
                            Ok(crate::storage::Flow::Continue)
                        })
                        .unwrap();
                    (hash, records)
                })
                .collect()
        }

        pub(crate) fn held(&self) -> Vec<String> {
            owned::of_node(
                &owned::held(&owned::grants(&self.storage, &self.ids.sub_blocks).unwrap()),
                &self.ids.node,
            )
        }

        pub(crate) fn tend(&self, node: &Node) -> Tended {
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

    #[test]
    fn a_request_is_answered_only_when_it_is_signed_by_a_key_the_node_holds() {
        use crate::transport::{Request, authorization};
        let fixture = fixture("node-handle");
        let node = fixture.node();
        let now = fixture.storage.now().unwrap();
        let cursor = Cursor {
            node: fixture.ids.node,
            generation: 1,
            number: 0,
        };
        let target = ChangesRequest::after(fixture.ids.domain, &cursor, 10).target();
        let signed = authorization(&fixture.node, "GET", &target, &[], now).unwrap();
        let ask = |method: &str, target: &str, authorization: Option<&str>| {
            node.handle(
                &Request {
                    method,
                    target,
                    authorization,
                    body: &[],
                },
                now,
            )
        };

        let answer = ask("GET", &target, Some(&signed));
        assert_eq!(answer.status, 200, "{}", String::from_utf8_lossy(&answer.body));
        let Feed::Page { changes, more, .. } =
            transport::read_feed(answer.status, answer.retry_after, &answer.body).unwrap()
        else {
            panic!("a page")
        };
        assert_eq!(
            (changes.len(), more),
            (42, true),
            "the Founding, one batch, which a page's limit never cuts"
        );

        assert_eq!(ask("GET", &target, None).status, 401);
        assert_eq!(ask("POST", &target, Some(&signed)).status, 405);
        assert_eq!(ask("GET", "/elsewhere", Some(&signed)).status, 404);
        let other_domain = target.replace(&fixture.ids.domain.canonical(), &fixture.ids.node.canonical());
        assert_eq!(ask("GET", &other_domain, Some(&signed)).status, 404);
        let bad_query = format!("{}&colour=blue", target);
        assert_eq!(ask("GET", &bad_query, Some(&signed)).status, 400);
    }

    #[cfg(feature = "http")]
    #[test]
    fn a_node_pulls_another_over_http() {
        use crate::http::{HttpServer, fetcher};
        let fixture = fixture("node-http-a");
        let node_a = fixture.node();

        // A second store of the Domain, begun with the Founding's records, as joining a Node would begin it.
        let root_b = TestDir::new("node-http-b");
        let storage_b = FileStorage::open(&root_b.path().join(crate::storage::ROOT), &fixture.ids.domain).unwrap();
        let generation = fixture.storage.generation().unwrap();
        let Feed::Page { changes, last, .. } = fixture.storage.changes(generation, 0, 10_000).unwrap() else {
            panic!("a page")
        };
        for change in &changes {
            storage_b
                .put(&change.record, Some(&fixture.ids.node.canonical()))
                .unwrap();
        }
        storage_b
            .set_cursor(Cursor {
                node: fixture.ids.node,
                generation,
                number: last,
            })
            .unwrap();
        let node_b = Node::open(&storage_b, fixture.ids.node, &fixture.node).unwrap();

        // The first Node grants itself another sub-Block, which the second pulls over HTTP, two records a page.
        while !node_a.allocator.lock().unwrap().needs_more().unwrap() {
            node_a.next_id().unwrap();
        }
        assert!(fixture.tend(&node_a).asked.is_some());
        let server = HttpServer::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.address().unwrap());
        let stop = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| server.serve(&node_a, &stop));
            let fetch = fetcher(&base, fixture.ids.domain, &fixture.node, 2, || storage_b.now());
            let pulled = node_b.pull(&fixture.ids.node, fetch, storage_b.now().unwrap());
            // An unsigned request is refused.
            let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
            let cursor = Cursor {
                node: fixture.ids.node,
                generation,
                number: 0,
            };
            let target = ChangesRequest::after(fixture.ids.domain, &cursor, 2).target();
            let unsigned = agent.get(format!("{base}{target}")).call().unwrap().status().as_u16();
            stop.store(true, Ordering::Relaxed);
            let pulled = pulled.unwrap();
            assert!(pulled.stored >= 1, "{pulled:?}");
            assert_eq!(unsigned, 401);
        });
        let held = owned::of_node(
            &owned::held(&owned::grants(&storage_b, &fixture.ids.sub_blocks).unwrap()),
            &fixture.ids.node,
        );
        assert_eq!(held.len(), 2, "the grant reached the second Node");
    }
}
