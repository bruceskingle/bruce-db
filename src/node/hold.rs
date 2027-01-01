//! A reader's request for changes held until there is something to serve it, a long poll (replication.md Section 3.5),
//! so that a record reaches a reader which asked to wait within one round trip of being stored, and a reader with
//! nothing to receive costs nothing while it waits. A Node holds at most so many at once, as a server keeps at most so
//! many connections open: to make room for another it answers the one held longest "come back later", with when, and
//! a reader always does as it is told. What a reader asks for, how long to wait and how often to ask, is its
//! application's choice, its [`Pace`].

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::anyhow;
use bruce_graphql::bruce_id::BruceId;

use super::{Node, Received};
use crate::storage::{Feed, Grown};
use crate::transport::ChangesRequest;

/// The longest a Node holds a request, whatever the reader asks, so that a reader's own timeout, and the network's
/// idea of an idle connection, comfortably outlast it.
pub const MAX_WAIT: Duration = Duration::from_secs(30);

/// How many requests a Node holds at once unless its host says otherwise, with [`Node::hold_at_most`]: a computer's
/// share of its threads and sockets. A device whose HTTP server answers one request at a time holds none.
pub const DEFAULT_HELD: usize = 16;

/// How long a reader is told to stay away when a Node has no room for its request, or made room by answering it.
pub const COME_BACK_AFTER: u32 = 5;

/// How long a reader waits before it asks again after a pull which failed, as when the peer is not there.
const AFTER_FAILURE: Duration = Duration::from_secs(5);

/// How long a reader which asked to wait, and was answered at once with nothing, waits before it asks again: the Node
/// did not hold its request, as a device which holds none does not, and asking again at once would be polling as fast
/// as the network allows.
const NOT_HELD: Duration = Duration::from_secs(2);

/// How a reader paces its pulls from a peer, chosen by its application from what it needs: a chat, whose people are
/// watching, waits on each pull for what comes next; a store of readings, which nobody watches arrive, asks now and
/// then and takes all that has built up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    /// How long the reader asks the peer to hold a pull when it has nothing new, up to [`MAX_WAIT`]: zero for a plain
    /// poll.
    pub wait: Duration,
    /// The shortest time between the starts of two pulls, so that records which arrive one at a time are taken
    /// together. A pull which ends with a page cut at its limit goes on at once, whatever the interval.
    pub interval: Duration,
}

impl Pace {
    /// How long the reader waits before its next pull, after one which took `took` and ended with `outcome`: as long as
    /// a Node said to come back after, at the least; longer after a failure, or when the Node did not hold the pull;
    /// and otherwise the rest of the interval.
    pub fn next(&self, took: Duration, outcome: &anyhow::Result<Received>) -> Duration {
        let rest = self.interval.saturating_sub(took);
        let Ok(received) = outcome else {
            return self.interval.max(AFTER_FAILURE);
        };
        if let Some(after) = received.come_back_after {
            return after.max(rest);
        }
        if !self.wait.is_zero() && received.nothing() && took < self.wait {
            return rest.max(NOT_HELD);
        }
        rest
    }
}

/// The requests a Node holds, oldest first, each with the flag by which the Node lets it go.
#[derive(Debug)]
pub(super) struct Holds {
    most: AtomicUsize,
    closed: AtomicBool,
    next: AtomicU64,
    held: Mutex<VecDeque<(u64, Arc<AtomicBool>)>>,
}

impl Default for Holds {
    fn default() -> Self {
        Holds {
            most: AtomicUsize::new(DEFAULT_HELD),
            closed: AtomicBool::new(false),
            next: AtomicU64::new(0),
            held: Mutex::new(VecDeque::new()),
        }
    }
}

impl Holds {
    /// Takes a place for a request, letting the oldest go if every place is taken, or none if the Node holds no
    /// requests or is closing.
    fn take(&self, grown: &Grown) -> Option<Hold<'_>> {
        let most = self.most.load(Ordering::Relaxed);
        if most == 0 || self.closed.load(Ordering::Relaxed) {
            return None;
        }
        let mut held = self.held.lock().ok()?;
        let mut let_go = false;
        while held.len() >= most {
            if let Some((_, flag)) = held.pop_front() {
                flag.store(true, Ordering::Relaxed);
                let_go = true;
            }
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let flag = Arc::new(AtomicBool::new(false));
        held.push_back((id, flag.clone()));
        drop(held);
        if let_go {
            grown.wake();
        }
        Some(Hold {
            holds: self,
            id,
            let_go: flag,
        })
    }

    /// Lets every request go, and takes no more.
    fn close(&self, grown: &Grown) {
        self.closed.store(true, Ordering::Relaxed);
        if let Ok(mut held) = self.held.lock() {
            for (_, flag) in held.drain(..) {
                flag.store(true, Ordering::Relaxed);
            }
        }
        grown.wake();
    }
}

/// A request's place among those held, given up when it is answered.
struct Hold<'h> {
    holds: &'h Holds,
    id: u64,
    let_go: Arc<AtomicBool>,
}

impl Hold<'_> {
    /// Whether the Node let the request go, to make room or as it closes.
    fn let_go(&self) -> bool {
        self.let_go.load(Ordering::Relaxed)
    }
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        if let Ok(mut held) = self.holds.held.lock() {
            held.retain(|(id, _)| *id != self.id);
        }
    }
}

impl Node<'_> {
    /// Sets how many readers' requests the Node holds at once: zero where its host answers one request at a time, as a
    /// device's HTTP server does, so that a held request would hold up every other.
    pub fn hold_at_most(&self, most: usize) {
        self.holds.most.store(most, Ordering::Relaxed);
    }

    /// Readies the Node for its host to stop: answers every request it holds "come back later", holds no more, takes
    /// no more pulled records, and waits until those being taken are stored, so that the host may then end at once,
    /// without waiting for its own pulls, which a peer may be holding, and without cutting a write short.
    pub fn close(&self) -> anyhow::Result<()> {
        self.holds.close(self.storage.grown());
        self.closed.store(true, Ordering::Relaxed);
        let _receiving = self
            .receiving
            .lock()
            .map_err(|_| anyhow!("The receiving lock was poisoned by a panic"))?;
        Ok(())
    }

    /// Whether the Node has been closed.
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }

    /// The Node's feed as the reader given is served it, as [`Node::changes`] gives it, but when there is nothing to
    /// serve and the reader asked to wait, held until there is, or until its wait is up, or the Node lets it go to make
    /// room, when it is answered "come back later". Records which the reader may not be served move the request on, as
    /// they move a Cursor, and it goes on waiting.
    pub fn changes_held(&self, reader: &BruceId, request: &ChangesRequest) -> anyhow::Result<Feed> {
        let wait = Duration::from_secs(request.wait.into()).min(MAX_WAIT);
        let deadline = Instant::now() + wait;
        let (mut generation, mut after) = (request.generation, request.after);
        let mut hold = None;
        loop {
            let seen = self.storage.grown().times();
            let feed = self.changes(reader, generation, after, request.limit)?;
            let Feed::Page {
                generation: served,
                changes,
                last,
                more,
            } = &feed
            else {
                return Ok(feed);
            };
            if !changes.is_empty() || *more {
                return Ok(feed);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(feed);
            }
            let Some(hold) = hold.get_or_insert_with(|| self.holds.take(self.storage.grown())) else {
                return Ok(feed);
            };
            if hold.let_go() {
                return Ok(Feed::ComeBackLater {
                    seconds: COME_BACK_AFTER,
                });
            }
            (generation, after) = (*served, *last);
            self.storage.grown().wait(seen, left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::tests::{Fixture, fixture};
    use crate::storage::Cursor;
    use crate::transport::{self, Response};

    /// The Node's own request for its changes after everything its store holds, so that it has nothing new to serve.
    fn caught_up(fixture: &Fixture, node: &Node) -> ChangesRequest {
        let generation = fixture.storage.generation().unwrap();
        let mut after = 0;
        loop {
            let Feed::Page { last, more, .. } = node.changes(&fixture.ids.node, generation, after, 1024).unwrap()
            else {
                panic!("a page")
            };
            after = last;
            if !more {
                break;
            }
        }
        ChangesRequest::after(
            fixture.ids.domain,
            &Cursor {
                node: fixture.ids.node,
                generation,
                number: after,
            },
            1024,
        )
    }

    /// Spends half the Node's sub-Block, so that tending it grants it another, which stores a record.
    fn ready_to_grant(node: &Node) {
        while !node.allocator.lock().unwrap().needs_more().unwrap() {
            node.next_id().unwrap();
        }
    }

    fn is_page_with_changes(feed: &Feed) -> bool {
        matches!(feed, Feed::Page { changes, .. } if !changes.is_empty())
    }

    #[test]
    fn a_held_request_is_answered_as_soon_as_a_record_is_stored() {
        let fixture = fixture("hold-answered");
        let node = fixture.node();
        ready_to_grant(&node);
        let request = caught_up(&fixture, &node).waiting(Duration::from_secs(20));
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                assert!(fixture.tend(&node).asked.is_some());
            });
            let started = Instant::now();
            let feed = node.changes_held(&fixture.ids.node, &request).unwrap();
            let took = started.elapsed();
            assert!(is_page_with_changes(&feed), "{feed:?}");
            assert!(took >= Duration::from_millis(250), "held until the grant, {took:?}");
            assert!(
                took < Duration::from_secs(5),
                "answered at once when the grant was stored, {took:?}"
            );
        });
    }

    #[test]
    fn a_held_request_with_nothing_to_serve_is_answered_when_its_wait_is_up_and_not_before() {
        let fixture = fixture("hold-wait-up");
        let node = fixture.node();
        let request = caught_up(&fixture, &node);
        let started = Instant::now();
        let feed = node.changes_held(&fixture.ids.node, &request).unwrap();
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "no wait asked, none held"
        );
        assert!(matches!(&feed, Feed::Page { changes, .. } if changes.is_empty()));

        let started = Instant::now();
        let feed = node
            .changes_held(&fixture.ids.node, &request.waiting(Duration::from_secs(1)))
            .unwrap();
        let took = started.elapsed();
        assert!(
            matches!(&feed, Feed::Page { changes, .. } if changes.is_empty()),
            "{feed:?}"
        );
        assert!(
            took >= Duration::from_millis(950) && took < Duration::from_secs(3),
            "{took:?}"
        );
    }

    #[test]
    fn a_node_with_no_room_answers_the_request_held_longest_come_back_later() {
        let fixture = fixture("hold-no-room");
        let node = fixture.node();
        node.hold_at_most(1);
        let request = caught_up(&fixture, &node);
        std::thread::scope(|scope| {
            let first = scope.spawn(|| {
                let started = Instant::now();
                let feed = node
                    .changes_held(&fixture.ids.node, &request.waiting(Duration::from_secs(20)))
                    .unwrap();
                (feed, started.elapsed())
            });
            std::thread::sleep(Duration::from_millis(300));
            let second = node
                .changes_held(&fixture.ids.node, &request.waiting(Duration::from_secs(1)))
                .unwrap();
            assert!(
                matches!(&second, Feed::Page { changes, .. } if changes.is_empty()),
                "{second:?}"
            );
            let (feed, took) = first.join().unwrap();
            assert_eq!(
                feed,
                Feed::ComeBackLater {
                    seconds: COME_BACK_AFTER
                }
            );
            assert!(took < Duration::from_secs(3), "let go to make room, {took:?}");
        });
    }

    #[test]
    fn a_node_which_holds_none_answers_at_once() {
        let fixture = fixture("hold-none");
        let node = fixture.node();
        node.hold_at_most(0);
        let request = caught_up(&fixture, &node).waiting(Duration::from_secs(20));
        let started = Instant::now();
        let feed = node.changes_held(&fixture.ids.node, &request).unwrap();
        assert!(
            matches!(&feed, Feed::Page { changes, .. } if changes.is_empty()),
            "{feed:?}"
        );
        assert!(started.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn closing_a_node_answers_what_it_holds_and_it_takes_no_more_records() {
        let fixture = fixture("hold-close");
        let node = fixture.node();
        let request = caught_up(&fixture, &node).waiting(Duration::from_secs(20));
        std::thread::scope(|scope| {
            let held = scope.spawn(|| node.changes_held(&fixture.ids.node, &request).unwrap());
            std::thread::sleep(Duration::from_millis(300));
            node.close().unwrap();
            assert_eq!(
                held.join().unwrap(),
                Feed::ComeBackLater {
                    seconds: COME_BACK_AFTER
                }
            );
        });
        let empty = Feed::Page {
            generation: request.generation,
            changes: Vec::new(),
            last: request.after,
            more: false,
        };
        let now = fixture.storage.now().unwrap();
        assert!(node.receive(&fixture.ids.node, empty, now).is_err());
        // A request after closing is not held.
        let started = Instant::now();
        node.changes_held(&fixture.ids.node, &request).unwrap();
        assert!(started.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn come_back_later_travels_as_503_with_retry_after_and_a_wait_in_the_query() {
        let feed = Feed::ComeBackLater { seconds: 7 };
        let response = Response::feed(&feed).unwrap();
        assert_eq!((response.status, response.retry_after), (503, Some(7)));
        assert_eq!(
            transport::read_feed(response.status, response.retry_after, &response.body).unwrap(),
            feed
        );

        let request = ChangesRequest {
            domain: BruceId::from_literal("Z-J70-000-000"),
            generation: 1,
            after: 5,
            limit: 10,
            wait: 0,
        };
        assert!(!request.target().contains("wait"), "a plain poll's target is as it was");
        let waiting = request.waiting(Duration::from_millis(2500));
        assert_eq!(waiting.wait, 3, "rounded up to whole seconds");
        assert_eq!(ChangesRequest::parse(&waiting.target()).unwrap().unwrap(), waiting);
    }

    #[test]
    fn a_pace_waits_as_told_longer_after_failure_or_when_not_held_and_else_the_rest_of_its_interval() {
        let chat = Pace {
            wait: Duration::from_secs(25),
            interval: Duration::ZERO,
        };
        let readings = Pace {
            wait: Duration::ZERO,
            interval: Duration::from_secs(30),
        };
        let got = |stored| -> anyhow::Result<Received> {
            Ok(Received {
                stored,
                ..Received::default()
            })
        };
        let told = Ok(Received {
            come_back_after: Some(Duration::from_secs(5)),
            ..Received::default()
        });
        let second = Duration::from_secs(1);

        assert_eq!(chat.next(second, &got(3)), Duration::ZERO, "records: ask again at once");
        assert_eq!(
            chat.next(Duration::from_secs(25), &got(0)),
            Duration::ZERO,
            "held its wait"
        );
        assert_eq!(chat.next(second, &got(0)), NOT_HELD, "not held: not polling flat out");
        assert_eq!(chat.next(second, &told), Duration::from_secs(5));
        assert_eq!(chat.next(second, &Err(anyhow!("gone"))), AFTER_FAILURE);

        assert_eq!(
            readings.next(second, &got(3)),
            Duration::from_secs(29),
            "the rest of the interval"
        );
        assert_eq!(readings.next(second, &got(0)), Duration::from_secs(29));
        assert_eq!(
            readings.next(second, &told),
            Duration::from_secs(29),
            "told less than the interval"
        );
        assert_eq!(readings.next(second, &Err(anyhow!("gone"))), Duration::from_secs(30));
    }

    #[cfg(feature = "http")]
    #[test]
    fn over_http_a_waiting_fetcher_is_answered_when_a_record_is_stored_or_told_to_come_back_later() {
        use crate::http::{HttpServer, waiting_fetcher};
        let fixture = fixture("hold-http");
        let node = fixture.node();
        ready_to_grant(&node);
        let request = caught_up(&fixture, &node);
        let cursor = Cursor {
            node: fixture.ids.node,
            generation: request.generation,
            number: request.after,
        };
        let server = HttpServer::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.address().unwrap());
        let stop = AtomicBool::new(false);
        /// Stops the server when the test ends, even by a failed assertion, so that a failure is not a hang.
        struct Stop<'s>(&'s AtomicBool);
        impl Drop for Stop<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
            }
        }
        let clock = || fixture.storage.now();
        let wait = Duration::from_secs(20);
        std::thread::scope(|scope| {
            scope.spawn(|| server.serve(&node, &stop));
            let _stop = Stop(&stop);

            // Held until the grant is stored, then answered with it.
            let granting = scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                assert!(fixture.tend(&node).asked.is_some());
            });
            let mut fetch = waiting_fetcher(&base, fixture.ids.domain, &fixture.node, 1024, wait, clock);
            let started = Instant::now();
            let feed = fetch(&cursor).unwrap();
            assert!(is_page_with_changes(&feed), "{feed:?}");
            assert!(started.elapsed() < Duration::from_secs(5));
            // The grant is several lines: once all are stored, the Node has nothing new again.
            granting.join().unwrap();
            let caught_up = caught_up(&fixture, &node);
            let cursor = Cursor {
                number: caught_up.after,
                ..cursor
            };

            // With room for one, a second held request lets the first go, which is told to come back later.
            node.hold_at_most(1);
            let (base, fixture, clock) = (&base, &fixture, &clock);
            let first = scope.spawn(move || {
                let mut fetch = waiting_fetcher(base, fixture.ids.domain, &fixture.node, 1024, wait, clock);
                fetch(&cursor).unwrap()
            });
            std::thread::sleep(Duration::from_millis(300));
            let mut short = waiting_fetcher(
                base,
                fixture.ids.domain,
                &fixture.node,
                1024,
                Duration::from_secs(1),
                clock,
            );
            let second = short(&cursor).unwrap();
            assert!(
                matches!(&second, Feed::Page { changes, .. } if changes.is_empty()),
                "{second:?}"
            );
            assert_eq!(
                first.join().unwrap(),
                Feed::ComeBackLater {
                    seconds: COME_BACK_AFTER
                }
            );
            stop.store(true, Ordering::Relaxed);
        });
    }
}
