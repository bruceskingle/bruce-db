//! A Full Copy (replication.md Section 5): how a Node with no Cursor of a peer, or one told it is too far behind, gets
//! the current state of what it may see, and then catches up by the feed from where the copy began.
//!
//! The copying Node walks on the reader's behalf. It is a Trusted Node, which reads every index, so it finds the SCs
//! the reader may read from the Domain's SCs, and each SC's Sequences from its indexes, never by listing its store, and
//! serves only the records of those SCs. It keeps nothing about the copy: each page carries a [`CopyToken`], the
//! store's generation, the watermark and where the walk has got to, which the reader passes back unread for the next.
//!
//! The walk goes SC by SC, the Public SC first, as it holds the Principals' Keys which verify the rest, then the others
//! in the order of the Domain's SCs. Within an SC it takes the [`Part`]s in turn: the few Sequences the SC's record says
//! are in it; in the Public SC, each Principal's public records and Delegations, in the order of the Domain's
//! Principals and then of Foreign Principals; and the Sequences its index of Sequences lists. Within a Sequence it goes
//! in sort key order. Each index is read a page at a time from where the token says, never from its start, so that a
//! page costs about what it serves, however many SCs, Principals and Sequences the Domain has.
//!
//! A Sequence's Volumes are not yet walked newest first, nor is a Node which keeps only recent Volumes able to stop
//! after them. Blobs are not copied: a Node fetches a Blob when it is wanted (replication.md Section 7.2).

use std::collections::BTreeSet;

use anyhow::{anyhow, bail};
use bruce_graphql::bruce_id::BruceId;
use serde::{Deserialize, Serialize};

use super::{MAX_PAGE, Node, Received, Served};
use crate::index::Index;
use crate::record::hash_key;
use crate::records::Item;
use crate::scalars::Time;
use crate::storage::Cursor;

/// How many times a Node begins a Full Copy again, the copying Node having said it expired, before it gives up: a copy
/// which keeps outlasting the Journal its peer keeps will not finish by trying more.
pub const COPY_ATTEMPTS: usize = 3;

/// The end of every range of sort keys, after any sort key.
const END: &str = "\u{10FFFF}";

/// The whole of a hash key's sort keys.
const EVERYTHING: std::ops::Range<&str> = "".."\u{10FFFF}";

/// Where a Full Copy has got to: the copying Node's generation and watermark, and the last record served, by its SC,
/// the part of the SC's walk, the ID of the index entry which led to its Sequence, if one did, its hash key and its
/// sort key. The copying Node gives it with each page, and the reader passes it back unread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyToken {
    pub generation: u32,
    pub watermark: u64,
    pub security_context: BruceId,
    pub part: Part,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listed: Option<BruceId>,
    pub hash_key: String,
    pub after: String,
}

/// A record of a Full Copy, with the Versions of its Object which the copying Node dropped as superseded by it, which
/// the reader may hold, having never seen the Versions between (records.md Section 6.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Copied {
    pub record: Item,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supersedes: Vec<BruceId>,
}

/// A copying Node's answer to a request for a page of a Full Copy.
// One is made for each request, so a page's token needs no box.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "answer")]
pub enum CopyAnswer {
    /// Records of the walk, and the token for the next page, none when the walk is done, after which the reader
    /// follows the feed from the watermark, of the generation given.
    #[serde(rename_all = "camelCase")]
    Page {
        generation: u32,
        watermark: u64,
        records: Vec<Copied>,
        next: Option<CopyToken>,
    },
    /// The copying Node's store is of another generation than the copy's, or its Journal no longer reaches back to
    /// the copy's watermark, so the feed could not bring what changed during the walk: the reader keeps what it has
    /// and begins again.
    #[serde(rename_all = "camelCase")]
    Expired { generation: u32 },
}

/// How many entries of an index the walk reads at a time.
const LISTED_PAGE: usize = 64;

/// The most index entries and records one page of a walk reads, served or not, and the most queries it makes, so that
/// a reader served little, a stranger or one with few SCs, cannot make a Node read its whole store in one request.
/// A page which reaches it ends where it is, perhaps with no records, and the token takes the next on from there.
const MAX_READ: usize = 4 * MAX_PAGE;

/// The parts of an SC's walk, in the order they are walked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    /// The few Sequences the SC's record says are in it: its own indexes, the Domain's record in the Root SC, the
    /// Domain-wide indexes in the Directory SC, the reverse entries and ID marks of the Principal whose own SC it is,
    /// and its Domain Exceptions.
    Own,
    /// In the Public SC, the public records and Delegations of each of the Domain's Principals, by its Principals.
    Principals,
    /// In the Public SC, those of the other Domains' Principals it holds, by its Foreign Principals.
    ForeignPrincipals,
    /// The Application and Observation Sequences the SC's index of Sequences lists.
    Sequences,
}

impl Node<'_> {
    /// A page of a Full Copy for the reader given, of about `limit` records: the first, for no token, or the one after
    /// the token given. Only the records of SCs on which the reader holds Read, Replicate or Serve are served. Each
    /// index the walk reads is read from where the token says, so that a page costs about what it serves, however
    /// large the Domain.
    pub fn copy_page(&self, reader: &BruceId, token: Option<&CopyToken>, limit: usize) -> anyhow::Result<CopyAnswer> {
        self.copy_page_reading(reader, token, limit, MAX_READ)
    }

    /// A page of a Full Copy as [`Self::copy_page`] gives it, which reads at most about `budget` entries and records.
    fn copy_page_reading(
        &self,
        reader: &BruceId,
        token: Option<&CopyToken>,
        limit: usize,
        budget: usize,
    ) -> anyhow::Result<CopyAnswer> {
        let (generation, watermark) = match token {
            None => self.storage.watermark()?,
            Some(token) => {
                if !self.storage.reaches(token.generation, token.watermark)? {
                    return Ok(CopyAnswer::Expired {
                        generation: self.storage.generation()?,
                    });
                }
                (token.generation, token.watermark)
            }
        };
        let mut walk = Walk {
            node: self,
            served: Served::new(self, reader),
            generation,
            watermark,
            limit: limit.clamp(1, MAX_PAGE),
            read: 0,
            budget,
            records: Vec::new(),
        };
        let page = |records, next| CopyAnswer::Page {
            generation,
            watermark,
            records,
            next,
        };

        // The Public SC first, as it holds the Keys which verify the rest.
        let public = *self.perimeter.public_sc();
        if token.is_none_or(|token| token.security_context == public)
            && walk.served.security_context(&public)?
            && let Some(next) = walk.security_context(&public, token)?
        {
            return Ok(page(walk.records, Some(next)));
        }

        // Then the others, by ID, from the one the walk stopped in.
        let resume = token.filter(|token| token.security_context != public);
        let start = resume
            .map(|token| token.security_context.canonical())
            .unwrap_or_default();
        let index = self.index_hash(Index::DomainSecurityContexts, self.perimeter.directory_sc())?;
        let mut after = None;
        loop {
            walk.read += 1;
            let (entries, next) =
                self.storage
                    .query_page(&index, start.as_str()..END, after.as_deref(), LISTED_PAGE)?;
            for entry in entries {
                after = Some(entry.sort_key().clone());
                walk.read += 1;
                let Ok(sc) = BruceId::parse_str(entry.sort_key()) else {
                    continue;
                };
                // The Public SC was walked first.
                if sc == public {
                    continue;
                }
                // Resumed in this SC, the walk is not at its start, and the token says where it is. SCs the reader is
                // not served count too, so that a reader served few cannot have the whole index read at once.
                let within = resume.filter(|token| token.security_context == sc);
                if within.is_none() && walk.tired() {
                    let next = walk.start_of(sc, Part::Own, None, String::new());
                    return Ok(page(walk.records, Some(next)));
                }
                if !walk.served.security_context(&sc)? {
                    continue;
                }
                if let Some(next) = walk.security_context(&sc, within)? {
                    return Ok(page(walk.records, Some(next)));
                }
            }
            if next.is_none() {
                return Ok(page(walk.records, None));
            }
        }
    }

    /// The hash key of an index of the owner given.
    fn index_hash(&self, index: Index, owner: &BruceId) -> anyhow::Result<String> {
        Ok(hash_key(self.storage.domain(), index.kind(), &index.sequence(owner)?))
    }

    /// The hash keys of [`Part::Own`] in an SC, sorted.
    fn own_sequences(&self, sc: &BruceId) -> anyhow::Result<Vec<String>> {
        let mut hashes = BTreeSet::new();
        for own in [
            Index::SecurityContextRecord,
            Index::SecurityContextMemberKeys,
            Index::SecurityContextMemberships,
            Index::SecurityContextSequences,
            Index::DestructionLog,
            Index::SecurityContextDirectory,
            Index::PrincipalMemberships,
        ] {
            hashes.insert(self.index_hash(own, sc)?);
        }
        if sc == self.perimeter.root_sc() {
            hashes.insert(self.index_hash(Index::DomainRecord, sc)?);
        }
        if sc == self.perimeter.directory_sc() {
            for domain_wide in [
                Index::DomainSecurityContexts,
                Index::DomainPrincipals,
                Index::DomainNodes,
                Index::DomainBindings,
                Index::DomainPeerings,
                Index::ForeignPrincipals,
            ] {
                hashes.insert(self.index_hash(domain_wide, sc)?);
            }
        }
        if let Some(record) = self.perimeter.security_context(sc)? {
            if let Some(principal) = record.principal() {
                hashes.insert(self.index_hash(Index::PrincipalMemberships, principal)?);
                hashes.insert(self.index_hash(Index::NodeIdMarks, principal)?);
            }
            if let Some(exceptions) = record.domain_exceptions() {
                hashes.insert(hash_key(self.storage.domain(), "exceptions", exceptions));
            }
        }
        Ok(hashes.into_iter().collect())
    }

    /// Makes a Full Copy of the peer given, a page at a time with `fetch`, which asks the peer for the page after a
    /// token by whatever transport the host has: stores each record which verifies, holds aside what cannot yet be,
    /// and, once the walk is done, sets the Node's Cursor of the peer to the copy's watermark, from which the feed
    /// brings what changed during the walk. A copy the peer says has expired is begun again, keeping what was stored,
    /// up to [`COPY_ATTEMPTS`] times.
    pub fn copy(
        &self,
        peer: &BruceId,
        mut fetch: impl FnMut(Option<&CopyToken>) -> anyhow::Result<CopyAnswer>,
        now: Time,
    ) -> anyhow::Result<Received> {
        let mut received = Received::default();
        let mut token = None;
        loop {
            match fetch(token.as_ref())? {
                CopyAnswer::Expired { generation } => {
                    received.copies_restarted += 1;
                    if received.copies_restarted >= COPY_ATTEMPTS {
                        bail!(
                            "The Full Copy of {peer} expired {COPY_ATTEMPTS} times, outlasting the Journal it keeps \
                             (generation {generation})"
                        );
                    }
                    token = None;
                }
                CopyAnswer::Page {
                    generation,
                    watermark,
                    records,
                    next,
                } => {
                    let _receiving = self
                        .receiving
                        .lock()
                        .map_err(|_| anyhow!("The receiving lock was poisoned by a panic"))?;
                    for copied in &records {
                        self.take(peer, &copied.record, &copied.supersedes, &mut received, now)?;
                    }
                    self.retry_held_aside(now, &mut received)?;
                    match next {
                        Some(next) => token = Some(next),
                        None => {
                            self.storage.set_cursor(Cursor {
                                node: *peer,
                                generation,
                                number: watermark,
                            })?;
                            return Ok(received);
                        }
                    }
                }
            }
        }
    }

    /// Replicates from the peer given: a Full Copy, with `copy`, if the Node has no Cursor of it or its feed says the
    /// Cursor is too far behind, and the feed, with `fetch`, from the Cursor (replication.md Sections 5 and 6).
    pub fn replicate(
        &self,
        peer: &BruceId,
        mut fetch: impl FnMut(&Cursor) -> anyhow::Result<crate::storage::Feed>,
        mut copy: impl FnMut(Option<&CopyToken>) -> anyhow::Result<CopyAnswer>,
        now: Time,
    ) -> anyhow::Result<Received> {
        let mut received = Received::default();
        if self.storage.cursor(peer)?.is_none() {
            received.add(self.copy(peer, &mut copy, now)?);
        }
        let mut pulled = self.pull(peer, &mut fetch, now)?;
        if pulled.too_far_behind {
            pulled.too_far_behind = false;
            received.add(pulled);
            received.add(self.copy(peer, &mut copy, now)?);
            pulled = self.pull(peer, &mut fetch, now)?;
        }
        received.add(pulled);
        Ok(received)
    }
}

/// A page of a Full Copy being walked.
struct Walk<'n, 'a> {
    node: &'n Node<'a>,
    served: Served<'n, 'a>,
    generation: u32,
    watermark: u64,
    limit: usize,
    /// How many index entries and records the page has read, and queries it has made, against its budget.
    read: usize,
    /// How much the page may read, [`MAX_READ`] but in tests.
    budget: usize,
    records: Vec<Copied>,
}

impl Walk<'_, '_> {
    /// Whether the page has read as much as one may, and ends where it is.
    fn tired(&self) -> bool {
        self.read >= self.budget
    }

    /// The token of a page which ends before the Sequence given, in the part of the SC given, led to by the index
    /// entry given, if one did: the next page walks it from its first record.
    fn start_of(&self, sc: BruceId, part: Part, listed: Option<BruceId>, hash_key: String) -> CopyToken {
        CopyToken {
            generation: self.generation,
            watermark: self.watermark,
            security_context: sc,
            part,
            listed,
            hash_key,
            after: String::new(),
        }
    }

    /// Walks an SC, from where the token given stopped in it, if it did: its own Sequences, then in the Public SC the
    /// Principals', then those its index of Sequences lists. Gives the token of the next page if this one filled.
    fn security_context(&mut self, sc: &BruceId, resume: Option<&CopyToken>) -> anyhow::Result<Option<CopyToken>> {
        let from = resume.map_or(Part::Own, |token| token.part);
        if from == Part::Own {
            let own = resume.filter(|token| token.part == Part::Own);
            for hash in self.node.own_sequences(sc)? {
                if own.is_some_and(|token| hash < token.hash_key) {
                    continue;
                }
                let after = own
                    .filter(|token| token.hash_key == hash)
                    .map(|token| token.after.clone());
                if let Some(next) = self.sequence(sc, Part::Own, None, hash, after)? {
                    return Ok(Some(next));
                }
            }
        }
        let node = self.node;
        let directory = *node.perimeter.directory_sc();
        let principal_records = |principal: &BruceId| -> anyhow::Result<Vec<String>> {
            Ok(vec![
                node.index_hash(Index::PrincipalRecord, principal)?,
                node.index_hash(Index::PrincipalDelegations, principal)?,
            ])
        };
        if sc == node.perimeter.public_sc() {
            for (part, index) in [
                (Part::Principals, Index::DomainPrincipals),
                (Part::ForeignPrincipals, Index::ForeignPrincipals),
            ] {
                if from <= part
                    && let Some(next) = self.listed(
                        sc,
                        part,
                        &node.index_hash(index, &directory)?,
                        resume,
                        &principal_records,
                    )?
                {
                    return Ok(Some(next));
                }
            }
        }
        let domain = *node.storage.domain();
        let sequences = |sequence: &BruceId| -> anyhow::Result<Vec<String>> {
            Ok(vec![
                hash_key(&domain, "data", sequence),
                hash_key(&domain, crate::directory::KIND, sequence),
            ])
        };
        let index = node.index_hash(Index::SecurityContextSequences, sc)?;
        self.listed(sc, Part::Sequences, &index, resume, &sequences)
    }

    /// Walks the Sequences of each ID an index lists, by its sort keys, from the ID the token given stopped at, if it
    /// stopped in this part, a page of the index at a time.
    fn listed(
        &mut self,
        sc: &BruceId,
        part: Part,
        index: &str,
        resume: Option<&CopyToken>,
        sequences: &dyn Fn(&BruceId) -> anyhow::Result<Vec<String>>,
    ) -> anyhow::Result<Option<CopyToken>> {
        let resume = resume.filter(|token| token.part == part);
        let start = resume
            .and_then(|token| token.listed)
            .map(|listed| listed.canonical())
            .unwrap_or_default();
        let mut after = None;
        loop {
            self.read += 1;
            let (entries, next) =
                self.node
                    .storage
                    .query_page(index, start.as_str()..END, after.as_deref(), LISTED_PAGE)?;
            for entry in entries {
                after = Some(entry.sort_key().clone());
                self.read += 1;
                let Ok(listed) = BruceId::parse_str(entry.sort_key()) else {
                    continue;
                };
                // Within the ID the walk stopped at, the Sequences before the one it stopped in are done.
                let mut within = resume.filter(|token| token.listed == Some(listed));
                if within.is_none()
                    && self.tired()
                    && let Some(first) = sequences(&listed)?.into_iter().next()
                {
                    return Ok(Some(self.start_of(*sc, part, Some(listed), first)));
                }
                for hash in sequences(&listed)? {
                    let after = match within {
                        Some(token) if token.hash_key != hash => continue,
                        Some(token) => {
                            within = None;
                            Some(token.after.clone())
                        }
                        None => None,
                    };
                    if let Some(next) = self.sequence(sc, part, Some(listed), hash, after)? {
                        return Ok(Some(next));
                    }
                }
            }
            if next.is_none() {
                return Ok(None);
            }
        }
    }

    /// Walks a Sequence's records, after the sort key given, serving those the reader may read, each with the Versions
    /// it superseded. Gives the token of the next page if this one filled.
    fn sequence(
        &mut self,
        sc: &BruceId,
        part: Part,
        listed: Option<BruceId>,
        hash: String,
        mut after: Option<String>,
    ) -> anyhow::Result<Option<CopyToken>> {
        loop {
            self.read += 1;
            let (page, next) = self.node.storage.query_page_superseding(
                &hash,
                EVERYTHING,
                after.as_deref(),
                self.limit - self.records.len(),
            )?;
            for (record, supersedes) in page {
                after = Some(record.sort_key().clone());
                self.read += 1;
                // An index's records are in the SC the index lives in; a record elsewhere is checked as any.
                if self.served.record(&record)? {
                    self.records.push(Copied { record, supersedes });
                }
                if self.records.len() >= self.limit || self.tired() {
                    return Ok(Some(CopyToken {
                        generation: self.generation,
                        watermark: self.watermark,
                        security_context: *sc,
                        part,
                        listed,
                        hash_key: hash,
                        after: after.unwrap_or_default(),
                    }));
                }
            }
            if next.is_none() {
                return Ok(None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::*;
    use crate::node::tests::{Fixture, fixture};
    use crate::storage::{Feed, FileStorage};

    /// A Node of the second store, as the same Node as the first, which is all a test needs of it.
    fn node_of<'s>(fixture: &'s Fixture, storage: &'s FileStorage) -> Node<'s> {
        Node::open(storage, fixture.ids.node, &fixture.node).unwrap()
    }

    /// Has the Node grant itself another sub-Block, so that the store holds more than its Founding.
    fn grant(fixture: &Fixture, node: &Node) {
        while !node.allocator.lock().unwrap().needs_more().unwrap() {
            node.next_id().unwrap();
        }
        assert!(fixture.tend(node).asked.is_some());
    }

    /// Has the Node reserve more IDs, which it marks with a record.
    fn reserve(node: &Node) {
        for _ in 0..129 {
            node.next_id().unwrap();
        }
    }

    /// Every page of a copy for the reader given, as one list.
    fn walk(node: &Node, reader: &BruceId, limit: usize) -> Vec<Item> {
        walk_reading(node, reader, limit, MAX_READ).0
    }

    /// Every page of a copy for the reader given, each reading at most about the budget given, as one list, with the
    /// number of pages.
    fn walk_reading(node: &Node, reader: &BruceId, limit: usize, budget: usize) -> (Vec<Item>, usize) {
        let mut token = None;
        let mut walked = Vec::new();
        let mut pages = 0;
        loop {
            let answer = node.copy_page_reading(reader, token.as_ref(), limit, budget).unwrap();
            let CopyAnswer::Page { records, next, .. } = answer else {
                panic!("expired");
            };
            pages += 1;
            assert!(records.len() <= limit.min(MAX_PAGE));
            walked.extend(records.into_iter().map(|copied| copied.record));
            match next {
                Some(next) => token = Some(next),
                None => return (walked, pages),
            }
        }
    }

    /// Says which records one store holds and the other does not, by their keys, before they are compared whole.
    fn same(a: &FileStorage, b: &FileStorage) {
        let flat = |storage| keys(Fixture::records(storage).into_iter().flat_map(|(_, records)| records));
        let (a_keys, b_keys) = (flat(a), flat(b));
        let only_a: Vec<_> = a_keys.iter().filter(|key| !b_keys.contains(key)).collect();
        let only_b: Vec<_> = b_keys.iter().filter(|key| !a_keys.contains(key)).collect();
        assert!(
            only_a.is_empty() && only_b.is_empty(),
            "only in the first {only_a:#?}, only in the second {only_b:#?}"
        );
        for ((hash, a), (_, b)) in Fixture::records(a).into_iter().zip(Fixture::records(b)) {
            for (a, b) in a.iter().zip(&b) {
                assert_eq!(a.value(), b.value(), "{hash} {}", a.sort_key());
                assert_eq!(a.metadata(), b.metadata(), "{hash} {}", a.sort_key());
            }
        }
    }

    fn keys(records: impl IntoIterator<Item = Item>) -> Vec<(String, String)> {
        let mut keys: Vec<(String, String)> = records
            .into_iter()
            .map(|record| (record.hash_key().clone(), record.sort_key().clone()))
            .collect();
        keys.sort();
        keys
    }

    #[test]
    fn the_walk_finds_every_record_by_the_indexes_and_serves_only_what_the_reader_may_read() {
        let fixture = fixture("copy-walk");
        let node = fixture.node();
        grant(&fixture, &node);
        let held: Vec<Item> = Fixture::records(&fixture.storage)
            .into_iter()
            .flat_map(|(_, records)| records)
            .collect();
        assert!(held.len() > 40, "{}", held.len());

        // The Node holds Serve in the Root SC, so it may read everything, which the walk finds without listing the
        // store, three records a page or a page at a time.
        let expected = keys(held.clone());
        assert_eq!(keys(walk(&node, &fixture.ids.node, 3)), expected);
        assert_eq!(keys(walk(&node, &fixture.ids.node, 1)), expected);
        let whole = walk(&node, &fixture.ids.node, 10_000);
        assert_eq!(keys(whole.clone()), expected);
        // The Public SC first, with the Keys.
        let first = crate::record::read::<crate::records::Record>(whole[0].value().submission()).unwrap();
        assert_eq!(first.security_context(), node.perimeter.public_sc());

        // A Principal the Domain does not know is served nothing.
        let stranger = BruceId::from_literal("Z-J70-0ZZ-000");
        assert!(walk(&node, &stranger, 10).is_empty());
    }

    #[test]
    fn a_page_ends_when_it_has_read_its_budget_and_the_next_goes_on_from_there() {
        let fixture = fixture("copy-budget");
        let node = fixture.node();
        grant(&fixture, &node);
        let expected = keys(
            Fixture::records(&fixture.storage)
                .into_iter()
                .flat_map(|(_, records)| records),
        );

        // However little a page may read, the walk is whole: each page ends where its budget ran out, at a record, an
        // index's entry or an SC, and the next begins there.
        for budget in [1, 2, 5, 17] {
            let (walked, pages) = walk_reading(&node, &fixture.ids.node, 10_000, budget);
            assert_eq!(keys(walked), expected, "budget {budget}");
            assert!(pages > 1, "budget {budget}");
        }

        // A stranger, served nothing, is given empty pages, each a bounded read, not the whole store read at once.
        let stranger = BruceId::from_literal("Z-J70-0ZZ-000");
        let (walked, pages) = walk_reading(&node, &stranger, 10, 2);
        assert!(walked.is_empty());
        assert!(pages > 1, "{pages}");
    }

    #[test]
    fn a_node_too_far_behind_makes_a_full_copy_then_follows_the_feed() {
        let fixture = fixture("copy-behind-a");
        let (_root_b, storage_b) = fixture.second_store("copy-behind-b");
        let node_a = fixture.node();
        let node_b = node_of(&fixture, &storage_b);
        let peer = fixture.ids.node;
        let (generation, _) = fixture.storage.watermark().unwrap();
        storage_b
            .set_cursor(Cursor {
                node: peer,
                generation,
                number: 1,
            })
            .unwrap();

        // The first Node moves on, and keeps its Journal no longer than the second is behind.
        grant(&fixture, &node_a);
        fixture.forget_journal();
        let fetch = |cursor: &Cursor| node_a.changes(&peer, cursor.generation, cursor.number, 4);
        assert!(matches!(
            fetch(&Cursor {
                node: peer,
                generation,
                number: 1
            })
            .unwrap(),
            Feed::TooFarBehind { .. }
        ));

        let copy = |token: Option<&CopyToken>| node_a.copy_page(&peer, token, 5);
        let received = node_b.replicate(&peer, fetch, copy, storage_b.now().unwrap()).unwrap();
        assert!(!received.too_far_behind, "{received:?}");
        assert_eq!((received.invalid, received.held_aside), (0, 0), "{received:?}");
        same(&storage_b, &fixture.storage);
        let (_, watermark) = fixture.storage.watermark().unwrap();
        assert_eq!(storage_b.cursor(&peer).unwrap().unwrap().number, watermark);

        // What the first stores after the copy comes by the feed.
        reserve(&node_a);
        let received = node_b.replicate(&peer, fetch, copy, storage_b.now().unwrap()).unwrap();
        assert!(received.stored >= 1, "{received:?}");
        same(&storage_b, &fixture.storage);
    }

    #[test]
    fn a_copy_which_outlasts_the_journal_kept_expires_and_is_begun_again() {
        let fixture = fixture("copy-expired-a");
        let (_root_b, storage_b) = fixture.second_store("copy-expired-b");
        let node_a = fixture.node();
        let node_b = node_of(&fixture, &storage_b);
        let peer = fixture.ids.node;
        grant(&fixture, &node_a);

        // After the first page, the first Node stores more, and its Journal no longer reaches the copy's watermark.
        let pages = std::sync::atomic::AtomicUsize::new(0);
        let copy = |token: Option<&CopyToken>| {
            let answer = node_a.copy_page(&peer, token, 7);
            if pages.fetch_add(1, Ordering::Relaxed) == 0 {
                reserve(&node_a);
                fixture.forget_journal();
            }
            answer
        };
        let received = node_b.copy(&peer, copy, storage_b.now().unwrap()).unwrap();
        assert_eq!(received.copies_restarted, 1, "{received:?}");
        same(&storage_b, &fixture.storage);

        // A token of another generation, or behind what the Journal keeps, has expired; one at its end has not.
        let (generation, watermark) = fixture.storage.watermark().unwrap();
        let token = |generation, watermark| CopyToken {
            generation,
            watermark,
            security_context: *node_a.perimeter.public_sc(),
            part: Part::Own,
            listed: None,
            hash_key: String::new(),
            after: String::new(),
        };
        let expired = |token: CopyToken| {
            matches!(
                node_a.copy_page(&peer, Some(&token), 5).unwrap(),
                CopyAnswer::Expired { .. }
            )
        };
        assert!(expired(token(generation + 1, watermark)));
        assert!(expired(token(generation, 1)));
        assert!(!expired(token(generation, watermark)));
    }

    #[cfg(feature = "http")]
    #[test]
    fn a_new_node_copies_another_over_http() {
        use std::sync::atomic::AtomicBool;

        use crate::http::{HttpServer, copier, fetcher};
        let fixture = fixture("copy-http-a");
        let (_root_b, storage_b) = fixture.second_store("copy-http-b");
        let node_a = fixture.node();
        let node_b = node_of(&fixture, &storage_b);
        grant(&fixture, &node_a);
        fixture.forget_journal();

        let server = HttpServer::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.address().unwrap());
        let stop = AtomicBool::new(false);
        let domain = fixture.ids.domain;
        std::thread::scope(|scope| {
            scope.spawn(|| server.serve(&node_a, &stop));
            let fetch = fetcher(&base, domain, &fixture.node, 4, || fixture.storage.now());
            let copy = copier(&base, domain, &fixture.node, 6, || fixture.storage.now());
            let received = node_b.replicate(&fixture.ids.node, fetch, copy, storage_b.now().unwrap());
            stop.store(true, Ordering::Relaxed);
            let received = received.unwrap();
            assert!(received.stored > 40, "{received:?}");
        });
        same(&storage_b, &fixture.storage);
    }
}
