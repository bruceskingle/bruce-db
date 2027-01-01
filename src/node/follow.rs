//! A Client following changes in its own Node's store (replication.md Section 8): the records of a Sequence, or of an
//! SC, each once and in the Journal's order, after a Cursor, the call held until there is something new, as a peer's
//! pull is ([`super::hold`]), so that an application on the Node's machine shows what arrives as it arrives and reads
//! only what is new. The Client is the Node's host's own, and may read all the Node holds; it is not one of the
//! readers the Node holds requests for, so none of theirs makes it come back later.

use std::time::{Duration, Instant};

use bruce_graphql::bruce_id::BruceId;

use super::Node;
use crate::record::read;
use crate::records::{Item, Record};
use crate::storage::{Cursor, Feed};

/// What a Client follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Following {
    /// The records of one Sequence, by its ID.
    Sequence(BruceId),
    /// The records of one SC, by its ID.
    SecurityContext(BruceId),
}

impl Following {
    /// Whether the record is one followed.
    fn takes(&self, record: &Item) -> bool {
        match self {
            Following::Sequence(sequence) => {
                record.hash_key().rsplit('/').next() == Some(sequence.canonical().as_str())
            }
            Following::SecurityContext(sc) => {
                read::<Record>(record.value().submission()).is_ok_and(|record| record.security_context() == sc)
            }
        }
    }
}

/// What following gave.
#[derive(Debug, Clone, PartialEq)]
pub enum Followed {
    /// The records followed which arrived after the Cursor, perhaps none, and the Cursor to follow on from.
    Records { records: Vec<Item>, cursor: Cursor },
    /// The Journal no longer reaches back to the Cursor, as after the Client was stopped for longer than it is kept:
    /// the Client reads what it follows from the store again, and follows on from [`Node::following_from_now`].
    TooFarBehind,
}

impl Node<'_> {
    /// The Cursor from which a Client follows what arrives from now on: taken before it reads what is there already,
    /// so that nothing which arrives meanwhile is missed, though it may be given twice.
    pub fn following_from_now(&self) -> anyhow::Result<Cursor> {
        let (generation, number) = self.storage.watermark()?;
        Ok(Cursor {
            node: *self.perimeter.node(),
            generation,
            number,
        })
    }

    /// The records followed which arrived after the Cursor, up to `limit` lines of the Journal read, held for up to
    /// `wait` until there is at least one, or the Node closes. Lines which are not followed move the Cursor on, so
    /// that they are not read again.
    pub fn follow(
        &self,
        following: &Following,
        cursor: &Cursor,
        limit: usize,
        wait: Duration,
    ) -> anyhow::Result<Followed> {
        let deadline = Instant::now() + wait;
        let mut cursor = *cursor;
        loop {
            let seen = self.storage.grown().times();
            let (records, more) = match self.storage.changes(cursor.generation, cursor.number, limit)? {
                Feed::Page {
                    generation,
                    changes,
                    last,
                    more,
                } => {
                    cursor = Cursor {
                        generation,
                        number: last,
                        ..cursor
                    };
                    let records: Vec<Item> = changes
                        .into_iter()
                        .map(|change| change.record)
                        .filter(|record| following.takes(record))
                        .collect();
                    (records, more)
                }
                Feed::TooFarBehind { .. } => return Ok(Followed::TooFarBehind),
                Feed::ComeBackLater { .. } => (Vec::new(), false),
            };
            if !records.is_empty() {
                return Ok(Followed::Records { records, cursor });
            }
            if more {
                continue;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || self.is_closed() {
                return Ok(Followed::Records { records, cursor });
            }
            self.storage.grown().wait(seen, left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::tests::fixture;

    #[test]
    fn a_client_is_given_what_arrives_in_what_it_follows_as_it_arrives_and_nothing_else() {
        let fixture = fixture("follow");
        let node = fixture.node();
        while !node.allocator.lock().unwrap().needs_more().unwrap() {
            node.next_id().unwrap();
        }
        let sub_blocks = *node.perimeter().domain().sub_blocks();
        let nodes_sc = fixture.ids.nodes_sc;
        let cursor = node.following_from_now().unwrap();

        // Nothing new: held for the wait, then answered with nothing, the Cursor where it was.
        let started = Instant::now();
        let followed = node
            .follow(
                &Following::Sequence(sub_blocks),
                &cursor,
                100,
                Duration::from_millis(300),
            )
            .unwrap();
        assert!(started.elapsed() >= Duration::from_millis(250));
        assert_eq!(
            followed,
            Followed::Records {
                records: Vec::new(),
                cursor
            }
        );

        // A grant, stored while the Client waits, is given at once; a Sequence it is not in gives nothing.
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                assert!(fixture.tend(&node).asked.is_some());
            });
            let started = Instant::now();
            let Followed::Records { records, cursor } = node
                .follow(&Following::Sequence(sub_blocks), &cursor, 100, Duration::from_secs(20))
                .unwrap()
            else {
                panic!("records")
            };
            assert!(started.elapsed() < Duration::from_secs(5));
            assert!(!records.is_empty());
            assert!(
                records
                    .iter()
                    .all(|record| record.hash_key().ends_with(&sub_blocks.canonical()))
            );
            let Followed::Records { records, .. } = node
                .follow(&Following::Sequence(fixture.ids.domain), &cursor, 100, Duration::ZERO)
                .unwrap()
            else {
                panic!("records")
            };
            assert!(records.is_empty());
        });

        // Following the SC gives the grant too, from the same Cursor.
        let Followed::Records { records, .. } = node
            .follow(&Following::SecurityContext(nodes_sc), &cursor, 100, Duration::ZERO)
            .unwrap()
        else {
            panic!("records")
        };
        assert!(!records.is_empty());

        // A Client following when the Node closes is answered at once.
        let cursor = node.following_from_now().unwrap();
        std::thread::scope(|scope| {
            let held = scope.spawn(|| {
                let started = Instant::now();
                node.follow(&Following::Sequence(sub_blocks), &cursor, 100, Duration::from_secs(20))
                    .unwrap();
                started.elapsed()
            });
            std::thread::sleep(Duration::from_millis(300));
            node.close().unwrap();
            assert!(held.join().unwrap() < Duration::from_secs(5));
        });

        // A Cursor the Journal no longer reaches is too far behind.
        fixture.forget_journal();
        let behind = Cursor { number: 1, ..cursor };
        assert_eq!(
            node.follow(&Following::Sequence(sub_blocks), &behind, 100, Duration::ZERO)
                .unwrap(),
            Followed::TooFarBehind
        );
    }
}
