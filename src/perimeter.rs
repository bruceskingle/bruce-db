//! The Perimeter (perimeters.md): what a Trusted Node does when a Client submits a record, from the records the Node
//! holds to the record stored, or the reason it was refused.
//!
//! [`Perimeter::admit`] makes the checks of perimeters.md Section 4.1 in order, against the records the Node holds at
//! that moment, read from its store as they are needed: the record's form and place; its Author's or Actor's signature
//! and its signing time, which [`Notary::admit`] checks; the Author's Permissions in the SC; the rules each kind of
//! record has, an Attestation's, a Revocation's, a Delegation's, a Key's and a Membership's; that its IDs lie in the
//! Domain's Blocks and are not held with other bytes; and its encryption and expiry. A record which passes is
//! notarised and stored, and what the store found, a contention or Versions under an Observation Sequence admitted
//! before its Descriptor, is reported as a Domain Exception to the SC which handles the record's SC's.
//!
//! Not yet made here: Bindings (check 4), the heads of Owned Sequences other than the Domain's sub-Blocks, Review,
//! Foreign Members and Transfer, and deleted SCs and the newest SC Key (check 7).
//!
//! A record which passes is stored in one batch with the IndexEntries which list it in the indexes written beside it
//! (Section 6.1, domains.md Section 6): its SC's record in the Domain's SCs, a Principal's in the Domain's Principals,
//! a Descriptor in its SC's Sequences, and a Membership's reverse entry in its member's own SC. Foreign Principals are
//! listed when Transfer is built. A Founding's records, written before there is a Perimeter, are not yet listed.

use anyhow::{Context, anyhow};
use bruce_graphql::bruce_id::{BruceId, Index as IdIndex};
use serde::de::DeserializeOwned;

use crate::delegation::{self, Delegations};
use crate::directory;
use crate::exceptions::{self, Content};
use crate::index::Index;
use crate::owned;
use crate::record::{Allocator, Keys, NodeSigner, Notary, SortKey, check, hash_key, read, submit};
use crate::records::{
    Delegation, Descriptor, Domain, ExceptionKind, ExceptionReport, IndexEntry, Item, Key, MemberKind, Membership,
    MembershipStatus, Object, Permission, Principal, Record, SecurityContext, SequenceType, SubBlockGrant,
    SubBlockRequest, SubBlockStatus, Submit, Version,
};
use crate::scalars::Time;
use crate::storage::{FileStorage, Flow, Stored};

/// How far Permissions are followed up a chain of Edges: far enough for any tree a Domain draws, and no further, so
/// that a loop costs a bounded number of reads (domains.md Section 4.4).
pub const MAX_EDGE_DEPTH: usize = 8;

/// The check of perimeters.md Section 4.1 a refused submission failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// 1: what it is, and where it goes.
    Form,
    /// 2 and 5: who signed it, and when.
    Authentication,
    /// 3: whether its Author may write it there.
    Authorisation,
    /// The rules of its kind of record, such as an Attestation's (domains.md Section 3.6).
    Rules,
    /// 6: whether its IDs are the Domain's and free.
    Identifiers,
    /// 7: its encryption and expiry.
    Encryption,
}

/// The Perimeter's answer to a submission (perimeters.md Section 6.2).
#[derive(Debug, Clone)]
pub enum Answer {
    /// Admitted and stored, with any Exceptions reported meanwhile.
    Accepted { record: Item, reported: Vec<Item> },
    /// Already admitted, with the same bytes: the record as first admitted, with its Notarisation.
    Resubmitted(Item),
    /// Refused, by the check named, with the reason, and any Exception reported.
    Rejected {
        check: Check,
        reason: String,
        reported: Vec<Item>,
    },
}

/// What a Node did with a record received from a peer ([`Perimeter::receive`]).
// Each record received gives one, so a variant holding a record costs nothing worth a box.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum Receipt {
    /// Verified and put: what the store did, and any Exceptions reported.
    Stored { stored: Stored, reported: Vec<Item> },
    /// Not verifiable yet, for the reason given: to be held aside, and tried again.
    Unverified(String),
    /// Signed with Keys this Node holds, and does not verify against them: reported, and not stored.
    Invalid { reason: String, reported: Item },
}

/// A refusal on its way to an [`Answer::Rejected`].
struct Refused(Check, String);

fn refuse<T>(check: Check, reason: impl Into<String>) -> Result<T, Refused> {
    Err(Refused(check, reason.into()))
}

/// A Trusted Node's Perimeter over its store: the Node's Principal and signer, and its Domain's record.
pub struct Perimeter<'a> {
    storage: &'a FileStorage,
    node: BruceId,
    signer: &'a dyn NodeSigner,
    /// Allocates the IDs of the IndexEntries the Node writes.
    allocator: std::sync::Mutex<Box<dyn Allocator + Send + 'a>>,
    domain: Domain,
}

impl<'a> Perimeter<'a> {
    /// The Perimeter of the Node given over its store, which holds its Domain's record, allocating the IDs of what the
    /// Node writes itself with the allocator given.
    pub fn open(
        storage: &'a FileStorage,
        node: BruceId,
        signer: &'a dyn NodeSigner,
        allocator: Box<dyn Allocator + Send + 'a>,
    ) -> anyhow::Result<Perimeter<'a>> {
        let id = *storage.domain();
        let first = storage
            .get_version(&id)?
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("The store holds no record of its Domain {id}"))?;
        let Record::Object(object) = read::<Record>(first.value().submission())? else {
            anyhow::bail!("{id} is not the Domain's record");
        };
        let hash = hash_key(&id, Index::DomainRecord.kind(), object.sequence());
        let current = storage.get(&hash, "-")?.unwrap_or(first);
        let Record::Object(object) = read::<Record>(current.value().submission())? else {
            anyhow::bail!("{id} is not the Domain's record");
        };
        let domain = serde_json::from_str(object.payload()).context("The Domain's record does not parse")?;
        Ok(Perimeter {
            storage,
            node,
            signer,
            allocator: std::sync::Mutex::new(allocator),
            domain,
        })
    }

    /// The Domain's record, as it was when the Perimeter was opened.
    pub fn domain(&self) -> &Domain {
        &self.domain
    }

    /// The Node whose Perimeter this is.
    pub fn node(&self) -> &BruceId {
        &self.node
    }

    /// The Keys this Node holds, each at its current Version, by which it checks signatures.
    pub fn keys(&self) -> impl Keys + '_ {
        StoreKeys(self)
    }

    /// The Domain's Directory SC, which holds the Domain-wide indexes (domains.md Section 6).
    pub fn directory_sc(&self) -> &BruceId {
        self.domain.directory_security_context()
    }

    /// The Domain's Nodes SC, which holds the Domain's sub-Blocks (domains.md Section 2.2).
    pub fn nodes_sc(&self) -> &BruceId {
        self.domain.nodes_security_context()
    }

    /// The Domain's Root SC.
    pub fn root_sc(&self) -> &BruceId {
        self.domain.root_security_context()
    }

    /// The Domain's Public SC.
    pub fn public_sc(&self) -> &BruceId {
        self.domain.public_security_context()
    }

    /// The current Version of the Object at a place, as stored and as its payload reads, if there is one.
    fn current<T: DeserializeOwned>(
        &self,
        kind: &str,
        sequence: &BruceId,
        sort: &str,
    ) -> anyhow::Result<Option<(Item, Object, T)>> {
        let Some(item) = self
            .storage
            .get(&hash_key(self.storage.domain(), kind, sequence), sort)?
        else {
            return Ok(None);
        };
        let Record::Object(object) = read::<Record>(item.value().submission())? else {
            return Ok(None);
        };
        let value = serde_json::from_str(object.payload())
            .with_context(|| format!("The record at {sort} in {sequence} does not parse"))?;
        Ok(Some((item, object, value)))
    }

    /// An index entry's current Version, by the index, its owner and the entry's key.
    fn entry<T: DeserializeOwned>(
        &self,
        index: Index,
        owner: &BruceId,
        key: &str,
    ) -> anyhow::Result<Option<(Item, Object, T)>> {
        self.current(index.kind(), &index.sequence(owner)?, key)
    }

    /// A Principal's record, from the Public SC.
    pub fn principal(&self, id: &BruceId) -> anyhow::Result<Option<Principal>> {
        Ok(self
            .entry(Index::PrincipalRecord, id, "-")?
            .map(|(_, _, principal)| principal))
    }

    /// An SC's record.
    pub fn security_context(&self, id: &BruceId) -> anyhow::Result<Option<SecurityContext>> {
        Ok(self.entry(Index::SecurityContextRecord, id, "-")?.map(|(_, _, sc)| sc))
    }

    /// A member's active Membership in an SC.
    fn membership(&self, sc: &BruceId, member: &BruceId) -> anyhow::Result<Option<Membership>> {
        Ok(self
            .entry::<Membership>(Index::SecurityContextMemberships, sc, &member.canonical())?
            .map(|(_, _, membership)| membership)
            .filter(|membership| *membership.status() == MembershipStatus::Active))
    }

    /// The Permissions a Principal holds in an SC, read rather than derived (domains.md Section 4.5): its own
    /// Membership, what it holds on the Root SC (Rule 1), Read in the Public SC (Rule 7), what it holds in the SC's
    /// parent, an Edge granting every Permission (domains.md Section 4.1), and, along each Edge written into the SC,
    /// the intersection of what it holds in the parent and what the Edge grants.
    pub fn permissions(&self, principal: &BruceId, sc: &BruceId) -> anyhow::Result<Vec<Permission>> {
        let mut visited = vec![*sc];
        self.permissions_at(principal, sc, 0, &mut visited)
    }

    fn permissions_at(
        &self,
        principal: &BruceId,
        sc: &BruceId,
        depth: usize,
        visited: &mut Vec<BruceId>,
    ) -> anyhow::Result<Vec<Permission>> {
        let mut held: Vec<Permission> = Vec::new();
        let mut add = |permissions: &[Permission]| {
            for permission in permissions {
                if !held.contains(permission) {
                    held.push(*permission);
                }
            }
        };
        if let Some(membership) = self.membership(sc, principal)? {
            add(membership.permissions());
        }
        if sc != self.root_sc()
            && let Some(membership) = self.membership(self.root_sc(), principal)?
        {
            add(membership.permissions());
        }
        if sc == self.public_sc() && self.principal(principal)?.is_some() {
            add(&[Permission::Read]);
        }
        if depth < MAX_EDGE_DEPTH {
            if let Some(parent) = self.security_context(sc)?.and_then(|record| record.parent().copied())
                && !visited.contains(&parent)
            {
                visited.push(parent);
                let inherited = self.permissions_at(principal, &parent, depth + 1, visited)?;
                add(&inherited);
            }
            let mut edges = Vec::new();
            let hash = hash_key(
                self.storage.domain(),
                Index::SecurityContextMemberships.kind(),
                &Index::SecurityContextMemberships.sequence(sc)?,
            );
            self.storage.query(&hash, "".."\u{10FFFF}", &mut |item| {
                if let Ok(Record::Object(object)) = read::<Record>(item.value().submission())
                    && let Ok(membership) = serde_json::from_str::<Membership>(object.payload())
                    && *membership.member_kind() == MemberKind::SecurityContext
                    && *membership.status() == MembershipStatus::Active
                {
                    edges.push(membership);
                }
                Ok(Flow::Continue)
            })?;
            for edge in edges {
                let parent = *edge.member();
                if visited.contains(&parent) {
                    continue;
                }
                visited.push(parent);
                let inherited = self.permissions_at(principal, &parent, depth + 1, visited)?;
                let flowing: Vec<Permission> = inherited
                    .into_iter()
                    .filter(|permission| edge.permissions().contains(permission))
                    .collect();
                add(&flowing);
            }
        }
        Ok(held)
    }

    /// Whether a Principal holds a Permission in an SC.
    pub fn holds(&self, principal: &BruceId, sc: &BruceId, permission: Permission) -> anyhow::Result<bool> {
        Ok(self.permissions(principal, sc)?.contains(&permission))
    }

    /// The SC which handles an SC's Domain Exceptions, and its Domain Exceptions Sequence (exceptions.md Section 3.1):
    /// the SC itself, or the nearest up its chain of exceptions parents which handles its own.
    pub fn handler(&self, sc: &BruceId) -> anyhow::Result<(BruceId, BruceId)> {
        let mut at = *sc;
        for _ in 0..=MAX_EDGE_DEPTH {
            let record = self
                .security_context(&at)?
                .ok_or_else(|| anyhow!("The store holds no record of the SC {at}"))?;
            if *record.handles_exceptions() {
                let sequence = record
                    .domain_exceptions()
                    .ok_or_else(|| anyhow!("The SC {at} handles its Exceptions but names no Sequence for them"))?;
                return Ok((at, *sequence));
            }
            at = *record
                .exceptions_parent()
                .ok_or_else(|| anyhow!("The SC {at} neither handles its Exceptions nor names who does"))?;
        }
        anyhow::bail!("The SC {sc}'s exceptions parents go deeper than {MAX_EDGE_DEPTH}")
    }

    fn notary<'b>(&'b self, keys: &'b dyn Keys, delegations: &'b dyn Delegations) -> Notary<'b> {
        Notary {
            principal: self.node,
            domain: *self.storage.domain(),
            signer: self.signer,
            keys,
            delegations,
        }
    }

    /// Reports a Domain Exception about something in the SC given, to the SC which handles its Exceptions, as this
    /// Node.
    pub fn report(
        &self,
        sc: &BruceId,
        kind: ExceptionKind,
        subject: BruceId,
        report: ExceptionReport,
        now: Time,
    ) -> anyhow::Result<Item> {
        let (handler, sequence) = self.handler(sc)?;
        let record = exceptions::exception_record(
            handler,
            &sequence,
            self.node,
            self.signer.signing_time(now)?,
            kind,
            subject,
            Content::Report(report),
        )?;
        let keys = StoreKeys(self);
        let item = self.notary(&keys, &delegation::NoDelegations).admit(
            &submit(&record, self.signer)?,
            "exceptions",
            &SortKey::Application,
            now,
        )?;
        self.storage.put(&item, None)?;
        Ok(item)
    }

    /// Admits a submission at the Node's time `now`, or refuses it, as perimeters.md Sections 4.1 and 6 say. `kind` is
    /// the hash key Kind of an Application Sequence's record, `data` or, for a revocation list, `directory`, and `sort`
    /// its place; an index's records go under the index's own Kind, whatever is given. An error is a failure of the
    /// Node's store, not a refusal.
    pub fn admit(&self, given: &Submit, kind: &str, sort: &SortKey, now: Time) -> anyhow::Result<Answer> {
        let record: Record = match read(given.submission()) {
            Ok(record) => record,
            Err(error) => return Ok(rejected(Check::Form, format!("{error:#}"), Vec::new())),
        };
        let mut reported = Vec::new();

        // A resubmission is answered with the record as first admitted.
        for held in self.storage.get_version(record.id())? {
            if held.value().submission() == given.submission() {
                return Ok(Answer::Resubmitted(held));
            }
        }

        let kind = match self.check(&record, given, kind, sort, now, &mut reported)? {
            Ok(kind) => kind,
            Err(Refused(check, reason)) => return Ok(rejected(check, reason, reported)),
        };

        let keys = StoreKeys(self);
        let delegations = StoreDelegations(self);
        let item = match self.notary(&keys, &delegations).admit(given, &kind, sort, now) {
            Ok(item) => item,
            Err(error) => return Ok(rejected(Check::Authentication, format!("{error:#}"), reported)),
        };

        // The record and the IndexEntries which list it are stored as one (Section 6.1). An entry which loses to
        // another Node's for its place is left out, since entries are derived and settle with no Exception.
        let mut batch = vec![item.clone()];
        batch.extend(self.index_entries(&record, &item, now)?);
        let stored = loop {
            match self.storage.put_batch(&batch)? {
                Ok(outcomes) => break outcomes.into_iter().next().unwrap_or(Stored::Held),
                Err(not_stored) if not_stored.position > 0 => {
                    batch.remove(not_stored.position);
                }
                Err(not_stored) => break not_stored.stored,
            }
        };

        if stored == Stored::UnderObservationSequence {
            return Ok(rejected(
                Check::Form,
                format!(
                    "{} is under an Observation Sequence's ID, which names only Observations",
                    item.value().id()
                ),
                reported,
            ));
        }
        reported.extend(self.report_stored(&record, &stored, now)?);
        Ok(Answer::Accepted { record: item, reported })
    }

    /// Reports what the store found as it stored a record, admitted here or received from a peer: Versions under an
    /// Observation Sequence admitted before its Descriptor, or records which contend, unless they are an Observation's
    /// in an SC whose policy settles them (records.md Section 6.4).
    fn report_stored(&self, record: &Record, stored: &Stored, now: Time) -> anyhow::Result<Vec<Item>> {
        let mut reported = Vec::new();
        match stored {
            Stored::Strays => {
                reported.push(self.report(
                    record.security_context(),
                    ExceptionKind::VersionUnderObservationSequence,
                    *record.id(),
                    empty_report(),
                    now,
                )?);
            }
            Stored::Contended(contest) => {
                let settled = contest.kind == ExceptionKind::ObservationRecords
                    && self.security_context(record.security_context())?.is_some_and(|sc| {
                        *sc.conflict_resolution() == crate::records::ConflictResolutionPolicy::Settle
                    });
                if !settled {
                    let subject = if contest.kind == ExceptionKind::Heads {
                        record_object_id(record)
                    } else {
                        *record.id()
                    };
                    let report = ExceptionReport::builder()
                        .with_evidence(vec![
                            exceptions::evidence(&contest.winner)?,
                            exceptions::evidence(&contest.loser)?,
                        ])
                        .with_carried(vec![contest.loser.value().clone()])
                        .with_concerned(Vec::<BruceId>::new())
                        .with_referring(Vec::<BruceId>::new())
                        .build()
                        .context("Unable to make an Exception's report")?;
                    reported.push(self.report(record.security_context(), contest.kind, subject, report, now)?);
                }
            }
            _ => {}
        }
        Ok(reported)
    }

    /// Takes a record received from a peer by Replication (replication.md Section 3.4): checks it as any reader can,
    /// against the Keys this Node holds, and stores it with the peer it came from, reporting what storing it found as
    /// [`Perimeter::admit`] does. One signed by a Key this Node does not yet hold is neither stored nor refused, but
    /// given back to be held aside until the Key arrives; one which does not verify against the Keys it names is
    /// reported, as `NOTARISATION_INVALID`, and not stored.
    pub fn receive(&self, item: &Item, from: &BruceId, now: Time) -> anyhow::Result<Receipt> {
        self.receive_superseding(item, &[], from, now)
    }

    /// Takes a record received from a peer as [`Self::receive`] does, given with the Versions of its Object the peer
    /// dropped as superseded by it, as a Full Copy gives them: the peer's word, as a Trusted Node of the Domain, which
    /// lets this store drop a Version it holds of which it never saw the Versions between (records.md Section 6.2).
    pub fn receive_superseding(
        &self,
        item: &Item,
        supersedes: &[BruceId],
        from: &BruceId,
        now: Time,
    ) -> anyhow::Result<Receipt> {
        let keys = StoreKeys(self);
        let named = std::iter::once(item.value().signature()).chain(
            item.metadata()
                .notarisations()
                .iter()
                .map(|notarisation| notarisation.signature()),
        );
        for signature in named {
            if keys.key(signature.key()).is_none() {
                return Ok(Receipt::Unverified(format!(
                    "The Key {} is not yet held",
                    signature.key()
                )));
            }
        }
        let record = match check(item, &keys) {
            Ok(record) => record,
            Err(error) => {
                let reason = format!("{error:#}");
                let submission: Record = read(item.value().submission())?;
                let report = ExceptionReport::builder()
                    .with_evidence(vec![exceptions::evidence(item)?])
                    .with_carried(vec![item.value().clone()])
                    .with_concerned(Vec::<BruceId>::new())
                    .with_referring(Vec::<BruceId>::new())
                    .build()
                    .context("Unable to make an Exception's report")?;
                let reported = self.report(
                    submission.security_context(),
                    ExceptionKind::NotarisationInvalid,
                    *submission.id(),
                    report,
                    now,
                )?;
                return Ok(Receipt::Invalid { reason, reported });
            }
        };
        let stored = self
            .storage
            .put_superseding(item, supersedes, Some(&from.canonical()))?;
        let reported = self.report_stored(&record, &stored, now)?;
        Ok(Receipt::Stored { stored, reported })
    }

    /// Where a record is listed by an IndexEntry beside it (domains.md Section 6): the index, its owner, the SC it is
    /// in and the entry's sort key; none for a record which is itself its index's entry.
    fn listed_in(&self, record: &Record, item: &Item) -> anyhow::Result<Option<(Index, BruceId, BruceId, String)>> {
        let Record::Object(object) = record else {
            return Ok(None);
        };
        let directory = *self.directory_sc();
        Ok(match Index::of_sequence(object.sequence()) {
            Some((Index::SecurityContextRecord, sc)) => {
                Some((Index::DomainSecurityContexts, directory, directory, sc.canonical()))
            }
            Some((Index::PrincipalRecord, principal)) if item.sort_key() == "-" => {
                Some((Index::DomainPrincipals, directory, directory, principal.canonical()))
            }
            Some((Index::SecurityContextMemberships, sc)) => {
                let membership: Membership = serde_json::from_str(object.payload())?;
                let member = *membership.member();
                // A Foreign Member's reverse entry is its own Domain's to write.
                if membership
                    .member_domain()
                    .is_some_and(|domain| domain != self.storage.domain())
                {
                    return Ok(None);
                }
                let home = match membership.member_kind() {
                    MemberKind::SecurityContext => Some(member),
                    MemberKind::Principal => self.principal(&member)?.map(|principal| *principal.security_context()),
                };
                home.map(|home| (Index::PrincipalMemberships, member, home, sc.canonical()))
            }
            Some(_) => None,
            // A Descriptor, the first record of an Application or Observation Sequence, is listed in its SC's.
            None if object.sequence() == object.object_id() => {
                let sc = *object.security_context();
                Some((Index::SecurityContextSequences, sc, sc, object.sequence().canonical()))
            }
            None => None,
        })
    }

    /// The IndexEntry which lists a record about to be stored, if one does, as this Node writes it: a first Version,
    /// or the next Version of the entry at its place, naming that one as its Predecessor.
    fn index_entries(&self, record: &Record, item: &Item, now: Time) -> anyhow::Result<Vec<Item>> {
        let Some((index, owner, sc, sort)) = self.listed_in(record, item)? else {
            return Ok(Vec::new());
        };
        let Record::Object(object) = record else {
            return Ok(Vec::new());
        };
        let sequence = index.sequence(&owner)?;
        let held = self
            .storage
            .get(&hash_key(self.storage.domain(), index.kind(), &sequence), &sort)?;
        let id = self
            .allocator
            .lock()
            .map_err(|_| anyhow!("The allocator's lock was poisoned by a panic"))?
            .next()?;
        let (object_id, predecessors) = match &held {
            Some(held) => (
                held.value().object_id().copied().unwrap_or(*held.value().id()),
                vec![*held.value().id()],
            ),
            None => (id, Vec::new()),
        };
        let entry = IndexEntry::builder()
            .with_indexed(*item.value().id())
            .with_object_id(*object.object_id())
            .with_payload(object.payload().clone())
            .build()
            .context("Unable to make an IndexEntry")?;
        let entry = Record::Object(
            Object::builder()
                .with_id(id)
                .with_object_id(object_id)
                .with_predecessors(predecessors)
                .with_sequence(sequence)
                .with_security_context(sc)
                .with_author(self.node)
                .with_signed_at(self.signer.signing_time(now)?)
                .with_content_type("application/json")
                .with_payload(serde_json::to_string(&entry)?)
                .build()
                .context("Unable to make an IndexEntry's record")?,
        );
        let keys = StoreKeys(self);
        let item = self.notary(&keys, &delegation::NoDelegations).admit(
            &submit(&entry, self.signer)?,
            index.kind(),
            &SortKey::Entry(sort),
            now,
        )?;
        Ok(vec![item])
    }

    /// Checks 1, 3, the rules of the record's kind, 6 and 7, giving the hash key Kind it is stored under. Check 2 and 5
    /// are [`Notary::admit`]'s.
    fn check(
        &self,
        record: &Record,
        given: &Submit,
        kind: &str,
        sort: &SortKey,
        now: Time,
        reported: &mut Vec<Item>,
    ) -> anyhow::Result<Result<String, Refused>> {
        let author = *record.author();
        let sc_id = *record.security_context();

        // The Author is a Principal of this Domain (Rule 6), and the SC is one the Node holds.
        let Some(principal) = self.principal(&author)? else {
            return Ok(refuse(
                Check::Authentication,
                format!("{author} is not a Principal of this Domain"),
            ));
        };
        if principal.domain() != self.storage.domain() {
            return Ok(refuse(
                Check::Authentication,
                format!("{author} is a Principal of another Domain"),
            ));
        }
        // A new SC's first record is its own, so the SC may not be held yet.
        let sc = self.security_context(&sc_id)?;

        // 6: its IDs lie where they were allocated, and it is not a duplicate of a record held.
        if let Err(refused) = self.check_identifiers(record)? {
            return Ok(Err(refused));
        }
        // Records of one Observation, and a compound Object's first Versions, share an ID, one for each Key which
        // signs one; any other record with the ID held, and one of those with the same Key and signing time, is a
        // duplicate, unless it re-encrypts the one held, by the same Author.
        let shares_id = match record {
            Record::Observation(_) => true,
            Record::Object(object) => object.id() == object.object_id() && object.id().compound().is_some(),
            Record::Exception(_) => true,
        };
        for held in self.storage.get_version(record.id())? {
            let Ok(held_record) = read::<Record>(held.value().submission()) else {
                continue;
            };
            let same_signing = held.value().signature().key() == given.signature().key()
                && held_record.signed_at() == record.signed_at();
            if shares_id && !same_signing {
                continue;
            }
            let reencrypts = matches!(record, Record::Object(object) if object.reencrypts().is_some())
                && held_record.author() == record.author();
            if reencrypts {
                continue;
            }
            let report = ExceptionReport::builder()
                .with_evidence(vec![exceptions::evidence(&held)?])
                .with_carried(Vec::<Version>::new())
                .with_concerned(vec![author])
                .with_referring(Vec::<BruceId>::new())
                .build()
                .context("Unable to make an Exception's report")?;
            reported.push(self.report(&sc_id, ExceptionKind::DuplicateId, *record.id(), report, now)?);
            return Ok(refuse(
                Check::Identifiers,
                format!("The ID {} is held with other content", record.id()),
            ));
        }

        // 7: a payload is encrypted as its SC says, and a security record never expires.
        if let Some(sc) = &sc {
            let (sc_key, nonce) = match record {
                Record::Object(object) => (object.sc_key().is_some(), object.nonce().is_some()),
                Record::Observation(observation) => (observation.sc_key().is_some(), observation.nonce().is_some()),
                Record::Exception(_) => (false, false),
            };
            if *sc.encrypted() && !(sc_key && nonce) {
                return Ok(refuse(
                    Check::Encryption,
                    format!("The SC {sc_id} is encrypted, and the record is not"),
                ));
            }
            if !*sc.encrypted() && (sc_key || nonce) {
                return Ok(refuse(
                    Check::Encryption,
                    format!("The SC {sc_id} is in the clear, and the record names an SC Key"),
                ));
            }
        }

        match record {
            Record::Object(object) => self.check_object(object, &principal, sc.as_ref(), kind, sort),
            Record::Observation(observation) => {
                let base = observation
                    .id()
                    .base_id()
                    .map(BruceId::new_base)
                    .ok_or_else(|| anyhow!("An Observation's ID has no Base ID"));
                let Ok(sequence) = base else {
                    return Ok(refuse(
                        Check::Form,
                        format!("The Observation's ID {} is not an Indexed ID", observation.id()),
                    ));
                };
                match self.descriptor(&sequence)? {
                    Some((descriptor_object, descriptor))
                        if *descriptor.sequence_type() == SequenceType::Observation =>
                    {
                        if descriptor_object.security_context() != &sc_id {
                            return Ok(refuse(
                                Check::Form,
                                format!("The Observation Sequence {sequence} is in another SC"),
                            ));
                        }
                    }
                    _ => {
                        return Ok(refuse(
                            Check::Form,
                            format!("{sequence} is not an Observation Sequence this Node knows"),
                        ));
                    }
                }
                if !self.holds(&author, &sc_id, Permission::Write)? {
                    return Ok(refuse(
                        Check::Authorisation,
                        format!("{author} does not hold Write in {sc_id}"),
                    ));
                }
                Ok(Ok("data".to_string()))
            }
            Record::Exception(exception) => {
                // A report is a Node's; a resolution is an Admin's of the SC which handles it.
                let allowed = if exception.report().is_some() {
                    self.holds(&author, self.root_sc(), Permission::Serve)?
                        || self.holds(&author, self.root_sc(), Permission::Replicate)?
                } else {
                    self.holds(&author, &sc_id, Permission::Admin)?
                };
                if !allowed {
                    return Ok(refuse(
                        Check::Authorisation,
                        format!("{author} may not write this Exception"),
                    ));
                }
                Ok(Ok("exceptions".to_string()))
            }
        }
    }

    /// The Descriptor of an Application or Observation Sequence, its first record, if the Node holds it.
    fn descriptor(&self, sequence: &BruceId) -> anyhow::Result<Option<(Object, Descriptor)>> {
        for item in self.storage.get_version(sequence)? {
            if let Ok(Record::Object(object)) = read::<Record>(item.value().submission())
                && object.sequence() == sequence
                && let Ok(descriptor) = serde_json::from_str::<Descriptor>(object.payload())
            {
                return Ok(Some((object, descriptor)));
            }
        }
        Ok(None)
    }

    /// The sub-Blocks the Domain's Nodes hold, as the Domain's sub-Blocks say: those granted and not withdrawn
    /// (domains.md Section 2.2).
    fn sub_blocks(&self) -> anyhow::Result<Vec<String>> {
        let grants = owned::grants(self.storage, self.domain.sub_blocks())?;
        Ok(owned::held(&grants).into_iter().map(|(prefix, _)| prefix).collect())
    }

    /// Check 6's part about where IDs lie (perimeters.md Section 4.1): an Object's Version ID, which its writer
    /// allocated, a Base ID or an Index under one, lies in the sub-Block of one of the Domain's Nodes, which issued it
    /// for itself or for a Client on request; the Base IDs of an ID built from IDs allocated before, a Compound ID, an
    /// Observation's or an Exception's, lie in the Domain's Blocks.
    fn check_identifiers(&self, record: &Record) -> anyhow::Result<Result<(), Refused>> {
        let id = record.id();
        let lies_in = |base: &BruceId, prefixes: &[String]| {
            let canonical = base.canonical();
            let digits = canonical.get(1..).unwrap_or_default();
            prefixes.iter().any(|prefix| digits.starts_with(prefix.as_str()))
        };
        let allocated = match (record, id.as_base(), id.base_id(), id.index()) {
            (Record::Object(_), Some(base), _, _) => Some(base),
            (Record::Object(_), None, Some(base), Some(IdIndex::Allocated(_))) => Some(base),
            _ => None,
        };
        if let Some(base) = allocated {
            let base = BruceId::new_base(base);
            if !lies_in(&base, &self.sub_blocks()?) {
                return Ok(refuse(
                    Check::Identifiers,
                    format!("{id} was allocated from none of the Domain's Nodes' sub-Blocks"),
                ));
            }
            return Ok(Ok(()));
        }
        let bases: Vec<BruceId> = match id.compound() {
            Some((first, second)) => vec![BruceId::new_base(first), BruceId::new_base(second)],
            None => id.base_id().map(BruceId::new_base).into_iter().collect(),
        };
        for base in bases {
            if !lies_in(&base, self.domain.blocks()) {
                return Ok(refuse(
                    Check::Identifiers,
                    format!("{base} lies in none of the Domain's Blocks"),
                ));
            }
        }
        Ok(Ok(()))
    }

    /// The checks of an Object's Version: its Sequence and place, who may write it there, and the rules of its kind.
    fn check_object(
        &self,
        object: &Object,
        author: &Principal,
        sc: Option<&SecurityContext>,
        kind: &str,
        sort: &SortKey,
    ) -> anyhow::Result<Result<String, Refused>> {
        let sc_id = *object.security_context();
        let writer = *author.id();
        let owner = self.holds(&writer, self.root_sc(), Permission::Admin)?;
        let first = object.id() == object.object_id();

        // An Indexed ID under an Observation Sequence's ID names one of its Observations, never a Version (records.md
        // Section 2.2).
        if let (Some(base), Some(_)) = (object.id().base_id(), object.id().index())
            && let Some((_, descriptor)) = self.descriptor(&BruceId::new_base(base))?
            && *descriptor.sequence_type() == SequenceType::Observation
        {
            return Ok(refuse(
                Check::Form,
                format!(
                    "{} is under an Observation Sequence's ID, which names only Observations",
                    object.id()
                ),
            ));
        }

        let Some((index, index_owner)) = Index::of_sequence(object.sequence()) else {
            return self.check_application(object, sc, kind, sort);
        };
        let SortKey::Entry(entry) = sort else {
            return Ok(refuse(Check::Form, "An index's record is placed by its entry's key"));
        };

        // Each index lives in a fixed SC (domains.md Section 6): the Domain's record in the Root SC, and the Domain-wide
        // indexes in the Directory SC, so that reading them needs no Permission on the Root SC.
        let home = match index {
            Index::DomainRecord => *self.root_sc(),
            Index::DomainSecurityContexts
            | Index::DomainPrincipals
            | Index::DomainNodes
            | Index::DomainBindings
            | Index::DomainPeerings
            | Index::ForeignPrincipals => *self.directory_sc(),
            Index::PrincipalRecord | Index::PrincipalDelegations => *self.public_sc(),
            // A Principal's reverse entries and a Node's ID marks are in its own SC; an SC's reverse entries, for the
            // Edges it is the parent of, in itself.
            Index::PrincipalMemberships | Index::NodeIdMarks => match self.principal(&index_owner)? {
                Some(principal) => *principal.security_context(),
                None => index_owner,
            },
            _ => index_owner,
        };
        if sc_id != home {
            return Ok(refuse(
                Check::Form,
                format!("{} belongs in the SC {home}, not {sc_id}", index.name()),
            ));
        }
        if sc.is_none() && index != Index::SecurityContextRecord {
            return Ok(refuse(
                Check::Form,
                format!("The SC {sc_id} is not one this Node knows"),
            ));
        }
        if object.expires().is_some() && index != Index::SecurityContextDirectory {
            return Ok(refuse(Check::Encryption, "A security record carries no expiry"));
        }

        // A security record names the current head of its Object as its Predecessor, or none for a new Object.
        let held = self
            .storage
            .get(&hash_key(self.storage.domain(), index.kind(), object.sequence()), entry)?;
        if index != Index::SecurityContextDirectory {
            let head = held.as_ref().map(|item| *item.value().id());
            let named = object.predecessors().first().copied();
            if object.predecessors().len() > 1 || named != head {
                return Ok(refuse(
                    Check::Authorisation,
                    format!("A security record names the current head of its Object, {head:?}, as its Predecessor"),
                ));
            }
        }

        let rules = |result: anyhow::Result<()>| result.map_err(|error| Refused(Check::Rules, format!("{error:#}")));
        let allowed = match index {
            Index::SecurityContextMemberships => {
                let Ok(membership) = serde_json::from_str::<Membership>(object.payload()) else {
                    return Ok(refuse(Check::Form, "The payload is not a Membership"));
                };
                if let Err(refused) = rules(self.check_membership(object, &membership, entry)) {
                    return Ok(Err(refused));
                }
                self.holds(&writer, &sc_id, Permission::Admin)?
            }
            Index::PrincipalRecord => {
                // A Principal's public records are its own, an Admin's of the Public SC or an Owner's (Rule 7).
                let mine = index_owner == writer;
                if entry != "-"
                    && let Ok(key) = serde_json::from_str::<Key>(object.payload())
                {
                    let Some(subject) = self.principal(key.principal())? else {
                        return Ok(refuse(
                            Check::Rules,
                            format!("{} is not a Principal this Node knows", key.principal()),
                        ));
                    };
                    if let Err(refused) = rules(delegation::check_key_admission(subject.r#type())) {
                        return Ok(Err(refused));
                    }
                }
                // Only an Owner makes a Principal; a Principal's record and Keys are then its own to keep.
                if entry == "-" && first {
                    owner
                } else {
                    mine || owner || self.holds(&writer, self.public_sc(), Permission::Admin)?
                }
            }
            Index::PrincipalDelegations => {
                let Some(subject) = self.principal(&index_owner)? else {
                    return Ok(refuse(
                        Check::Rules,
                        format!("{index_owner} is not a Principal this Node knows"),
                    ));
                };
                let admission = delegation::Admission {
                    subject_type: *subject.r#type(),
                    admin_of_subjects_sc: self.holds(&writer, subject.security_context(), Permission::Admin)?,
                    owner,
                };
                match delegation::check_admission(object, &admission) {
                    Ok(granted) => {
                        if *granted.subject() != index_owner || *entry != granted.actor().canonical() {
                            return Ok(refuse(
                                Check::Form,
                                "A Delegation is in its Subject's Delegations, at its Actor",
                            ));
                        }
                        true
                    }
                    Err(error) => return Ok(refuse(Check::Rules, format!("{error:#}"))),
                }
            }
            Index::SecurityContextDirectory => {
                let first_version = match held.as_ref() {
                    Some(item) => match read::<Record>(item.value().submission())? {
                        Record::Object(held) => Some(held),
                        _ => None,
                    },
                    None => None,
                };
                let admission = directory::Admission {
                    public_sc: self.public_sc(),
                    admin_of_public_sc: owner || self.holds(&writer, self.public_sc(), Permission::Admin)?,
                    first: first_version.as_ref(),
                };
                let encrypted = sc.is_some_and(|sc| *sc.encrypted());
                let checked = if encrypted {
                    let parts: Vec<&str> = entry.splitn(3, '/').collect();
                    match parts.as_slice() {
                        [subject, issuer, label] => directory::check_place(
                            object,
                            sort,
                            &parse_id(subject)?,
                            &parse_id(issuer)?,
                            label,
                            &admission,
                        ),
                        _ => Err(anyhow!(
                            "An Attestation's sort key is its subject's, its issuer's and its label"
                        )),
                    }
                } else {
                    directory::check_admission(object, sort, &admission).map(|_| ())
                };
                if let Err(error) = checked {
                    return Ok(refuse(Check::Rules, format!("{error:#}")));
                }
                // Anyone may write their own DirectoryInfo in the Public SC (Rule 7); elsewhere, Write in the SC.
                let own_public = sc_id == *self.public_sc()
                    && serde_json::from_str::<crate::records::Attestation>(object.payload())
                        .is_ok_and(|attestation| *attestation.subject() == writer);
                own_public
                    || admission.admin_of_public_sc && sc_id == *self.public_sc()
                    || self.holds(&writer, &sc_id, Permission::Write)?
            }
            Index::SecurityContextRecord => {
                let Ok(record) = serde_json::from_str::<SecurityContext>(object.payload()) else {
                    return Ok(refuse(Check::Form, "The payload is not an SC's record"));
                };
                if *record.id() != index_owner || *record.domain() != *self.storage.domain() {
                    return Ok(refuse(Check::Form, "An SC's record is its own, in this Domain"));
                }
                // A Principal's own SC names it, and the Principal names the SC, so that the SC's record cannot claim
                // another's.
                if let Some(principal) = record.principal()
                    && self
                        .principal(principal)?
                        .is_none_or(|held| *held.security_context() != index_owner)
                {
                    return Ok(refuse(
                        Check::Rules,
                        format!("{principal} is not a Principal whose own SC is {index_owner}"),
                    ));
                }
                if let Some(held_sc) = sc {
                    if held_sc.principal() != record.principal() {
                        return Ok(refuse(
                            Check::Rules,
                            "The Principal whose own SC it is is fixed when it is made",
                        ));
                    }
                    if held_sc.encrypted() != record.encrypted() {
                        return Ok(refuse(
                            Check::Rules,
                            "Whether an SC is encrypted is fixed when it is made",
                        ));
                    }
                    if held_sc.parent() != record.parent() {
                        return Ok(refuse(Check::Rules, "An SC's parent is fixed when it is made"));
                    }
                    self.holds(&writer, &sc_id, Permission::Admin)?
                } else {
                    // Anyone may make an SC, under a parent in which they hold Admin (domains.md Section 4.1).
                    let Some(parent) = record.parent() else {
                        return Ok(refuse(Check::Rules, "A new SC names the parent it is made under"));
                    };
                    if self.security_context(parent)?.is_none() {
                        return Ok(refuse(
                            Check::Rules,
                            format!("The parent {parent} is not an SC this Node knows"),
                        ));
                    }
                    self.holds(&writer, parent, Permission::Admin)?
                }
            }
            // A Node's ID marks are its own, each of the Block at whose Prefix it is (bruce-id.md Section 8).
            Index::NodeIdMarks => {
                let Ok(mark) = serde_json::from_str::<crate::records::IdMark>(object.payload()) else {
                    return Ok(refuse(Check::Form, "The payload is not an ID mark"));
                };
                if *mark.node() != index_owner || mark.block() != entry {
                    return Ok(refuse(
                        Check::Form,
                        "An ID mark is in its Node's ID marks, at its Block's Prefix",
                    ));
                }
                writer == index_owner
            }
            // IndexEntries are written by the Trusted Node which admits what they list, and by no Client.
            Index::DomainSecurityContexts
            | Index::DomainPrincipals
            | Index::ForeignPrincipals
            | Index::SecurityContextSequences
            | Index::PrincipalMemberships => self.holds(&writer, self.root_sc(), Permission::Serve)?,
            // The Domain's own records, its Nodes, Bindings and Peerings, and the rest, are an Owner's.
            _ => owner || self.holds(&writer, &sc_id, Permission::Admin)?,
        };
        if !allowed {
            return Ok(refuse(
                Check::Authorisation,
                format!("{writer} may not write {} in {sc_id}", index.name()),
            ));
        }
        Ok(Ok(index.kind().to_string()))
    }

    /// The checks of a Version in an Application Sequence: its Descriptor is held, in its SC, unless this is the
    /// Descriptor; the Author holds Write; and a Revocation in a revocation list is by the list's owner.
    fn check_application(
        &self,
        object: &Object,
        sc: Option<&SecurityContext>,
        kind: &str,
        sort: &SortKey,
    ) -> anyhow::Result<Result<String, Refused>> {
        let sc_id = *object.security_context();
        let writer = *object.author();
        if sc.is_none() {
            return Ok(refuse(
                Check::Form,
                format!("The SC {sc_id} is not one this Node knows"),
            ));
        }
        if kind != "data" && kind != directory::KIND {
            return Ok(refuse(
                Check::Form,
                format!("An Application Sequence's records are `data` or `directory`, not `{kind}`"),
            ));
        }
        let is_descriptor = object.sequence() == object.object_id();
        if is_descriptor
            && let Ok(descriptor) = serde_json::from_str::<Descriptor>(object.payload())
            && let Err(refused) = self.check_descriptor(&descriptor, &sc_id)?
        {
            return Ok(Err(refused));
        }
        if !is_descriptor {
            let Some((descriptor_object, descriptor)) = self.descriptor(object.sequence())? else {
                return Ok(refuse(
                    Check::Form,
                    format!("{} is not a Sequence this Node knows", object.sequence()),
                ));
            };
            if *descriptor_object.security_context() != sc_id {
                return Ok(refuse(
                    Check::Form,
                    format!("The Sequence {} is in another SC", object.sequence()),
                ));
            }
            if *descriptor.sequence_type() == SequenceType::Observation {
                return Ok(refuse(Check::Form, "An Observation Sequence holds only Observations"));
            }
            // An Owned Sequence's Versions are its Owning Principal's, admitted by its sequencer alone, each at the next
            // position, which needs no Write: owning it is the permission (records.md Section 7).
            if let Some(owner) = descriptor.owning_principal() {
                return Ok(self
                    .check_owned(object, &descriptor, owner, sort)?
                    .map(|()| kind.to_string()));
            }
            // A sub-Block request is a Node's own, for itself, or an Owner's, an Admin of the Root SC, for a Node it
            // is adding, as part of approving it (domains.md Section 2.7).
            if descriptor.proposes_to() == Some(self.domain.sub_blocks()) {
                let Ok(request) = serde_json::from_str::<SubBlockRequest>(object.payload()) else {
                    return Ok(refuse(Check::Form, "The payload is not a sub-Block request"));
                };
                if *request.node() != writer && !self.holds(&writer, self.root_sc(), Permission::Admin)? {
                    return Ok(refuse(
                        Check::Rules,
                        "A sub-Block request is a Node's own, for itself, or an Owner's for a Node it adds",
                    ));
                }
            }
            // A revocation list's records are Revocations, by the list's owner (domains.md Section 3.6).
            if kind == directory::KIND
                && let Err(error) = directory::check_revocation(object, sort, descriptor_object.author())
            {
                return Ok(refuse(Check::Rules, format!("{error:#}")));
            }
        }
        if !self.holds(&writer, &sc_id, Permission::Write)? {
            return Ok(refuse(
                Check::Authorisation,
                format!("{writer} does not hold Write in {sc_id}"),
            ));
        }
        Ok(Ok(kind.to_string()))
    }

    /// A new Sequence's Descriptor's rules: an Owned Sequence names its sequencer, a Trusted Node, and a Proposals
    /// Sequence proposes to an Owned Sequence in the same SC (records.md Section 7).
    fn check_descriptor(&self, descriptor: &Descriptor, sc: &BruceId) -> anyhow::Result<Result<(), Refused>> {
        if descriptor.owning_principal().is_some() {
            let Some(sequencer) = descriptor.sequencer() else {
                return Ok(refuse(Check::Form, "An Owned Sequence names its sequencer"));
            };
            if !self.holds(sequencer, self.root_sc(), Permission::Serve)? {
                return Ok(refuse(
                    Check::Rules,
                    format!("The sequencer {sequencer} is not a Trusted Node of this Domain"),
                ));
            }
        }
        if let Some(owned) = descriptor.proposes_to() {
            match self.descriptor(owned)? {
                Some((object, target)) if object.security_context() == sc && target.owning_principal().is_some() => {}
                _ => {
                    return Ok(refuse(
                        Check::Rules,
                        format!("{owned} is not an Owned Sequence in {sc} for Proposals to propose to"),
                    ));
                }
            }
        }
        Ok(Ok(()))
    }

    /// An Owned Sequence's Version's rules (records.md Section 7): this Node is its sequencer, its Author the Owning
    /// Principal, and it is at the next position, one after the head, so that a decider which read a head since moved
    /// on is refused; and, in the Domain's sub-Blocks, its decision is one that can be made (domains.md Section 2.2).
    fn check_owned(
        &self,
        object: &Object,
        descriptor: &Descriptor,
        owner: &BruceId,
        sort: &SortKey,
    ) -> anyhow::Result<Result<(), Refused>> {
        let sequence = object.sequence();
        let Some(sequencer) = descriptor.sequencer() else {
            return Ok(refuse(Check::Form, "An Owned Sequence names its sequencer"));
        };
        if *sequencer != self.node {
            return Ok(refuse(
                Check::Authorisation,
                format!("Only {sequencer}, the sequencer of {sequence}, admits its Versions; submit it there"),
            ));
        }
        if object.author() != owner {
            return Ok(refuse(
                Check::Authorisation,
                format!("Only {owner}, its Owning Principal, writes to {sequence}"),
            ));
        }
        let next = owned::head(self.storage, sequence)? + 1;
        if !matches!(sort, SortKey::Application) || object.sort_key() != Some(&owned::position_key(next)) {
            return Ok(refuse(
                Check::Authorisation,
                format!("The next Version of {sequence} is at position {next}, after its head"),
            ));
        }
        if sequence == self.domain.sub_blocks() {
            let Ok(grant) = serde_json::from_str::<SubBlockGrant>(object.payload()) else {
                return Ok(refuse(Check::Form, "The payload is not a sub-Block grant"));
            };
            if let Err(error) = self.check_grant(&grant) {
                return Ok(refuse(Check::Rules, format!("{error:#}")));
            }
        }
        Ok(Ok(()))
    }

    /// A sub-Block decision's rules: a grant is of a Prefix in one of the Domain's Blocks, never one holding the Block's
    /// own IDs, overlapping none held; a withdrawal is of one the Node holds; and a Proposal is answered once.
    fn check_grant(&self, grant: &SubBlockGrant) -> anyhow::Result<()> {
        let grants = owned::grants(self.storage, self.domain.sub_blocks())?;
        let held = owned::held(&grants);
        let prefix = grant.sub_block();
        if let Some(proposal) = grant.proposal() {
            anyhow::ensure!(
                grants.iter().all(|(_, decided)| decided.proposal() != Some(proposal)),
                "The Proposal {proposal} is answered already"
            );
        }
        match grant.status() {
            SubBlockStatus::Granted => {
                let block = self
                    .domain
                    .blocks()
                    .iter()
                    .find(|block| prefix.len() > block.len() && prefix.starts_with(block.as_str()))
                    .with_context(|| format!("{prefix} lies in none of the Domain's Blocks"))?;
                let own = format!("{block}{}", "0".repeat(prefix.len() - block.len()));
                anyhow::ensure!(
                    !owned::overlap(prefix, &own),
                    "{prefix} holds the Block's own IDs, which no Node is granted"
                );
                if let Some((held, node)) = held.iter().find(|(held, _)| owned::overlap(held, prefix)) {
                    anyhow::bail!("{prefix} overlaps {held}, which {node} holds");
                }
            }
            SubBlockStatus::Withdrawn => {
                anyhow::ensure!(
                    held.iter().any(|(held, node)| held == prefix && node == grant.node()),
                    "{} holds no sub-Block {prefix} to withdraw",
                    grant.node()
                );
            }
        }
        Ok(())
    }

    /// Grants a Node the next free sub-Block, as long as its first, as the Domain's sub-Blocks' sequencer and Owning
    /// Principal (domains.md Section 2.2), answering the Proposal given, if any.
    pub fn grant_sub_block(&self, node: &BruceId, proposal: Option<BruceId>, now: Time) -> anyhow::Result<Answer> {
        let sequence = *self.domain.sub_blocks();
        let grants = owned::grants(self.storage, &sequence)?;
        let held = owned::held(&grants);
        // As long as the Node's own first, or, for a Node with none, the sequencer's.
        let length = owned::of_node(&held, node)
            .into_iter()
            .chain(owned::of_node(&held, &self.node))
            .next()
            .map(|prefix| prefix.len())
            .context("No sub-Block is held to size a new one by")?;
        let prefixes: Vec<String> = held.iter().map(|(prefix, _)| prefix.clone()).collect();
        let prefix = owned::next_free(self.domain.blocks(), &prefixes, length)
            .context("The Domain's Blocks have no sub-Block free; it needs another Block")?;
        let mut grant = SubBlockGrant::builder()
            .with_node(*node)
            .with_sub_block(prefix)
            .with_status(SubBlockStatus::Granted);
        if let Some(proposal) = proposal {
            grant.set_proposal(proposal);
        }
        let grant = grant.build().context("Unable to make a sub-Block grant")?;
        let id = self.next_id()?;
        let record = Record::Object(
            Object::builder()
                .with_id(id)
                .with_object_id(id)
                .with_predecessors(Vec::<BruceId>::new())
                .with_sequence(sequence)
                .with_security_context(*self.nodes_sc())
                .with_author(self.node)
                .with_sort_key(owned::position_key(owned::head(self.storage, &sequence)? + 1))
                .with_signed_at(self.signer.signing_time(now)?)
                .with_content_type("application/json")
                .with_payload(serde_json::to_string(&grant)?)
                .build()
                .context("Unable to make a sub-Block grant's record")?,
        );
        self.admit(&submit(&record, self.signer)?, "data", &SortKey::Application, now)
    }

    /// Withdraws a sub-Block from a Node, as the Domain's sub-Blocks' sequencer and Owning Principal, as when a Node is
    /// removed, after which the Perimeter admits nothing new under it (domains.md Section 2.2).
    pub fn withdraw_sub_block(&self, node: &BruceId, prefix: &str, now: Time) -> anyhow::Result<Answer> {
        let sequence = *self.domain.sub_blocks();
        let withdrawal = SubBlockGrant::builder()
            .with_node(*node)
            .with_sub_block(prefix.to_string())
            .with_status(SubBlockStatus::Withdrawn)
            .build()
            .context("Unable to make a sub-Block withdrawal")?;
        let id = self.next_id()?;
        let record = Record::Object(
            Object::builder()
                .with_id(id)
                .with_object_id(id)
                .with_predecessors(Vec::<BruceId>::new())
                .with_sequence(sequence)
                .with_security_context(*self.nodes_sc())
                .with_author(self.node)
                .with_sort_key(owned::position_key(owned::head(self.storage, &sequence)? + 1))
                .with_signed_at(self.signer.signing_time(now)?)
                .with_content_type("application/json")
                .with_payload(serde_json::to_string(&withdrawal)?)
                .build()
                .context("Unable to make a sub-Block withdrawal's record")?,
        );
        self.admit(&submit(&record, self.signer)?, "data", &SortKey::Application, now)
    }

    /// Asks for another sub-Block for this Node: granted at once if this Node is the Domain's sub-Blocks' sequencer, or
    /// else a Proposal, which the sequencer answers (domains.md Section 2.2).
    pub fn request_sub_block(&self, now: Time) -> anyhow::Result<Answer> {
        if self.is_sub_block_sequencer()? {
            return self.grant_sub_block(&self.node, None, now);
        }
        let request = SubBlockRequest::builder()
            .with_node(self.node)
            .build()
            .context("Unable to make a sub-Block request")?;
        let id = self.next_id()?;
        let signed_at = self.signer.signing_time(now)?;
        let record = Record::Object(
            Object::builder()
                .with_id(id)
                .with_object_id(id)
                .with_predecessors(Vec::<BruceId>::new())
                .with_sequence(*self.domain.sub_block_proposals())
                .with_security_context(*self.nodes_sc())
                .with_author(self.node)
                .with_sort_key(signed_at.to_string())
                .with_signed_at(signed_at)
                .with_content_type("application/json")
                .with_payload(serde_json::to_string(&request)?)
                .build()
                .context("Unable to make a sub-Block request's record")?,
        );
        self.admit(&submit(&record, self.signer)?, "data", &SortKey::Application, now)
    }

    /// Whether this Node is the sequencer of the Domain's sub-Blocks, which grants them (domains.md Section 2.2).
    pub fn is_sub_block_sequencer(&self) -> anyhow::Result<bool> {
        let Some((_, descriptor)) = self.descriptor(self.domain.sub_blocks())? else {
            anyhow::bail!("The store holds no Descriptor of the Domain's sub-Blocks");
        };
        Ok(descriptor.sequencer() == Some(&self.node))
    }

    /// The sub-Block requests this store holds which no grant it holds answers, in the order they were made, each with
    /// its Version ID.
    pub fn unanswered_sub_block_requests(&self) -> anyhow::Result<Vec<(BruceId, SubBlockRequest)>> {
        let grants = owned::grants(self.storage, self.domain.sub_blocks())?;
        let mut proposals = Vec::new();
        self.storage.query(
            &hash_key(self.storage.domain(), "data", self.domain.sub_block_proposals()),
            "".."\u{10FFFF}",
            &mut |item| {
                if item.value().id() != self.domain.sub_block_proposals() {
                    proposals.push(item);
                }
                Ok(Flow::Continue)
            },
        )?;
        let mut requests = Vec::new();
        for proposal in owned::unanswered(&proposals, &grants) {
            let Record::Object(object) = read::<Record>(proposal.value().submission())? else {
                continue;
            };
            let request: SubBlockRequest =
                serde_json::from_str(object.payload()).context("A sub-Block request does not parse")?;
            requests.push((*proposal.value().id(), request));
        }
        Ok(requests)
    }

    /// The Version ID of this Node's own sub-Block request not yet answered, if it has one, so that it does not ask
    /// again while the sequencer's grant is on its way.
    pub fn pending_sub_block_request(&self) -> anyhow::Result<Option<BruceId>> {
        Ok(self
            .unanswered_sub_block_requests()?
            .into_iter()
            .find(|(_, request)| *request.node() == self.node)
            .map(|(id, _)| id))
    }

    /// Answers every sub-Block request not yet answered, in the order they were made, as the Domain's sub-Blocks'
    /// sequencer: the decider of records.md Section 7, which is bruce-db's own code.
    /// A request for a Node no longer a member of the Nodes SC, one removed, as when an Owner cancels adding it, is
    /// left unanswered, so that no sub-Block is granted to a Node which may not write.
    pub fn decide_sub_block_requests(&self, now: Time) -> anyhow::Result<Vec<Answer>> {
        let mut answers = Vec::new();
        for (proposal, request) in self.unanswered_sub_block_requests()? {
            if self.holds(request.node(), self.nodes_sc(), Permission::Write)? {
                answers.push(self.grant_sub_block(request.node(), Some(proposal), now)?);
            }
        }
        Ok(answers)
    }

    /// The next ID this Node issues, from its allocator.
    fn next_id(&self) -> anyhow::Result<BruceId> {
        self.allocator
            .lock()
            .map_err(|_| anyhow!("The allocator's lock was poisoned by a panic"))?
            .next()
    }

    /// A Membership's own rules: it is the Membership of its entry's member in its SC, with the Compound ID of the two,
    /// and, in the Root SC, it leaves the Root SC an Admin (Rule 2).
    fn check_membership(&self, object: &Object, membership: &Membership, entry: &str) -> anyhow::Result<()> {
        let sc = object.security_context();
        anyhow::ensure!(
            membership.security_context() == sc && membership.member().canonical() == entry,
            "A Membership is in its SC's Memberships, at its member"
        );
        let (Some(first), Some(second)) = (sc.as_base(), membership.member().as_base()) else {
            anyhow::bail!("{sc} and {} are not both Base IDs", membership.member());
        };
        anyhow::ensure!(
            *object.object_id() == BruceId::new_compound(first, second),
            "A Membership's Object ID is the Compound ID of its SC and member"
        );
        let leaves_admin =
            *membership.status() == MembershipStatus::Removed || !membership.permissions().contains(&Permission::Admin);
        if sc == self.root_sc() && leaves_admin {
            let mut others = 0;
            let hash = hash_key(
                self.storage.domain(),
                Index::SecurityContextMemberships.kind(),
                &Index::SecurityContextMemberships.sequence(sc)?,
            );
            self.storage.query(&hash, "".."\u{10FFFF}", &mut |item| {
                if item.sort_key() != entry
                    && let Ok(Record::Object(held)) = read::<Record>(item.value().submission())
                    && let Ok(held) = serde_json::from_str::<Membership>(held.payload())
                    && *held.status() == MembershipStatus::Active
                    && held.permissions().contains(&Permission::Admin)
                {
                    others += 1;
                    return Ok(Flow::Stop);
                }
                Ok(Flow::Continue)
            })?;
            anyhow::ensure!(others > 0, "The Root SC must always have an Admin (Rule 2)");
        }
        Ok(())
    }
}

/// An ID from its Canonical form in a sort key.
fn parse_id(text: &str) -> anyhow::Result<BruceId> {
    text.parse::<BruceId>()
        .map_err(|error| anyhow!("{text} is not an ID: {error}"))
}

/// An Object's Object ID, or a record's own ID.
fn record_object_id(record: &Record) -> BruceId {
    match record {
        Record::Object(object) => *object.object_id(),
        _ => *record.id(),
    }
}

fn empty_report() -> ExceptionReport {
    ExceptionReport::builder()
        .with_evidence(Vec::<crate::records::Evidence>::new())
        .with_carried(Vec::<Version>::new())
        .with_concerned(Vec::<BruceId>::new())
        .with_referring(Vec::<BruceId>::new())
        .build()
        .expect("an empty report has every field")
}

fn rejected(check: Check, reason: String, reported: Vec<Item>) -> Answer {
    Answer::Rejected {
        check,
        reason,
        reported,
    }
}

/// The Keys the Node holds, read from its store: a Key's current Version, at its place in its Principal's public
/// records.
struct StoreKeys<'p, 'a>(&'p Perimeter<'a>);

impl Keys for StoreKeys<'_, '_> {
    fn key(&self, id: &BruceId) -> Option<Key> {
        let first = self.0.storage.get_version(id).ok()?.into_iter().next()?;
        let Record::Object(object) = read::<Record>(first.value().submission()).ok()? else {
            return None;
        };
        let key: Key = serde_json::from_str(object.payload()).ok()?;
        match self
            .0
            .entry::<Key>(Index::PrincipalRecord, key.principal(), &id.canonical())
        {
            Ok(Some((_, _, current))) => Some(current),
            _ => Some(key),
        }
    }
}

/// The Delegations the Node holds, read from its store: a Subject's to an Actor, at the Actor's ID in the Subject's
/// Delegations.
struct StoreDelegations<'p, 'a>(&'p Perimeter<'a>);

impl Delegations for StoreDelegations<'_, '_> {
    fn delegation(&self, subject: &BruceId, actor: &BruceId) -> Option<(BruceId, Delegation)> {
        let (item, _, delegation) = self
            .0
            .entry::<Delegation>(Index::PrincipalDelegations, subject, &actor.canonical())
            .ok()??;
        Some((*item.value().id(), delegation))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::allocator::{NodeAllocator, RESERVATION, Range, StoreMarks};
    use crate::founding::{Founding, FoundingIds, found};
    use crate::record::{Ed25519Signer, MonotonicSigner, SUITE_1, Signer};
    use crate::records::{
        Attachment, Attestation, Claim, ConflictResolutionPolicy, DocumentChecked, KeyStatus, KeyUse, PrincipalType,
    };
    use crate::testing::TestDir;

    const BOB: BruceId = BruceId::from_literal("Z-J70-011-100");
    const BOB_KEY: BruceId = BruceId::from_literal("Z-J70-011-101");
    const BOB_SC: BruceId = BruceId::from_literal("Z-J70-011-102");
    const SHARED: BruceId = BruceId::from_literal("Z-J70-011-103");
    const TREASURY: BruceId = BruceId::from_literal("Z-J70-011-104");
    const TREASURY_SC: BruceId = BruceId::from_literal("Z-J70-011-105");

    /// A founded Domain in a store of its own, Alice its founder, with the signers of her Key, her Node's and Bob's.
    struct Domain {
        _root: TestDir,
        storage: FileStorage,
        ids: FoundingIds,
        founder: Ed25519Signer,
        node: MonotonicSigner<Ed25519Signer>,
        bob: Ed25519Signer,
        next: std::cell::Cell<u32>,
        /// The Node's time, which the store's clock reads, in seconds since the epoch, set by [`Domain::times`].
        clock: std::sync::Arc<std::sync::atomic::AtomicI64>,
    }

    fn domain() -> Domain {
        domain_with("0000000000000000ZJ7001")
    }

    /// A founded Domain whose Node's sub-Block is the Prefix given, which starts at `Z-J70-010-000`.
    fn domain_with(sub_block: &str) -> Domain {
        let first = BruceId::from_literal("Z-J70-000-000").as_base().unwrap();
        let sub_block_first = BruceId::from_literal("Z-J70-010-000").as_base().unwrap();
        let founding = Founding {
            name: Some("Alice's household".to_string()),
            block: "0000000000000000ZJ70".to_string(),
            first,
            sub_block: sub_block.to_string(),
            sub_block_first,
            founder_name: "Alice".to_string(),
            device_name: "Alice's laptop".to_string(),
            cipher_suite: SUITE_1,
            now: Time::parse("2026-12-18T09:00:00Z").unwrap(),
        };
        let ids = FoundingIds::new(first, sub_block_first).unwrap();
        let founder = Ed25519Signer::generate(ids.founder_key).unwrap();
        let node = MonotonicSigner::new(Ed25519Signer::generate(ids.node_key).unwrap());
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = TestDir::new(&format!("perimeter-{n}"));
        // The store's clock, by which the Node marks the IDs it reserves, is the Node's time: the Founding's, then the
        // tests' own.
        let clock = std::sync::Arc::new(std::sync::atomic::AtomicI64::new(
            founding.now.instant().unix_timestamp(),
        ));
        let reads = clock.clone();
        let storage = FileStorage::open_with_clock(
            &root.path().join(crate::storage::ROOT),
            &ids.domain,
            Box::new(move || {
                time::OffsetDateTime::from_unix_timestamp(reads.load(std::sync::atomic::Ordering::Relaxed)).unwrap()
            }),
        )
        .unwrap();
        crate::founding::store_founded(&storage, &found(&founding, &ids, &founder, &node).unwrap()).unwrap();
        Domain {
            _root: root,
            storage,
            ids,
            founder,
            node,
            bob: Ed25519Signer::generate(BOB_KEY).unwrap(),
            next: std::cell::Cell::new(0),
            clock,
        }
    }

    impl Domain {
        fn perimeter(&self) -> Perimeter<'_> {
            // The Node's own allocator of its Indexes, which goes on from its mark each time the Perimeter is
            // opened, as after a restart.
            let allocator = NodeAllocator::open(
                &self.storage,
                self.ids.node,
                Range::indexes(&self.ids.node).unwrap(),
                StoreMarks::new(&self.storage, self.ids.node_sc, &self.node),
            )
            .unwrap();
            Perimeter::open(&self.storage, self.ids.node, &self.node, Box::new(allocator)).unwrap()
        }

        /// The next signing time, a second apart, and the Node's time just after it.
        fn times(&self) -> (Time, Time) {
            let n = self.next.get() + 1;
            self.next.set(n);
            let at = |seconds: u32| Time::parse(&format!("2026-12-18T10:{:02}:{:02}Z", seconds / 60, seconds % 60));
            let (signed_at, now) = (at(n * 2).unwrap(), at(n * 2 + 1).unwrap());
            self.clock
                .store(now.instant().unix_timestamp(), std::sync::atomic::Ordering::Relaxed);
            (signed_at, now)
        }

        /// A first Version of an index entry, or a later one naming `predecessor`.
        #[allow(clippy::too_many_arguments)]
        fn entry(
            &self,
            id: BruceId,
            object_id: BruceId,
            predecessor: Option<BruceId>,
            index: Index,
            owner: &BruceId,
            sc: BruceId,
            author: BruceId,
            payload: String,
        ) -> (Record, Time) {
            let (signed_at, now) = self.times();
            let record = Record::Object(
                Object::builder()
                    .with_id(id)
                    .with_object_id(object_id)
                    .with_predecessors(predecessor.into_iter().collect::<Vec<_>>())
                    .with_sequence(index.sequence(owner).unwrap())
                    .with_security_context(sc)
                    .with_author(author)
                    .with_signed_at(signed_at)
                    .with_content_type("application/json")
                    .with_payload(payload)
                    .build()
                    .unwrap(),
            );
            (record, now)
        }

        fn submit(&self, record: &Record, signer: &dyn Signer, sort: &str, now: Time) -> Answer {
            self.perimeter()
                .admit(
                    &submit(record, signer).unwrap(),
                    "data",
                    &SortKey::Entry(sort.to_string()),
                    now,
                )
                .unwrap()
        }

        /// Submits a first Version of an index entry, as `signer`'s Principal.
        #[allow(clippy::too_many_arguments)]
        fn write(
            &self,
            id: BruceId,
            index: Index,
            owner: &BruceId,
            sc: BruceId,
            author: BruceId,
            signer: &dyn Signer,
            sort: &str,
            payload: String,
        ) -> Answer {
            let (record, now) = self.entry(id, id, None, index, owner, sc, author, payload);
            self.submit(&record, signer, sort, now)
        }

        fn membership(&self, sc: BruceId, member: BruceId, permissions: &[Permission]) -> (BruceId, String) {
            let membership = Membership::builder()
                .with_security_context(sc)
                .with_member(member)
                .with_member_kind(MemberKind::Principal)
                .with_permissions(permissions.to_vec())
                .with_status(MembershipStatus::Active)
                .build()
                .unwrap();
            (
                BruceId::new_compound(sc.as_base().unwrap(), member.as_base().unwrap()),
                serde_json::to_string(&membership).unwrap(),
            )
        }

        /// An SC's record, made under the Root SC.
        fn sc(&self, id: BruceId) -> String {
            self.sc_under(id, self.ids.root_sc)
        }

        /// An SC's record, made under the parent given.
        fn sc_under(&self, id: BruceId, parent: BruceId) -> String {
            serde_json::to_string(&self.sc_builder(id, parent).build().unwrap()).unwrap()
        }

        fn sc_builder(&self, id: BruceId, parent: BruceId) -> crate::records::SecurityContextBuilder {
            SecurityContext::builder()
                .with_id(id)
                .with_domain(self.ids.domain)
                .with_cipher_suite(SUITE_1)
                .with_encrypted(false)
                .with_conflict_resolution(ConflictResolutionPolicy::Settle)
                .with_parent(parent)
                .with_handles_exceptions(false)
                .with_exceptions_parent(self.ids.exceptions_sc)
        }

        /// Alice, an Owner, makes a Principal of the type given, with its own SC, and gives it Admin, Read and Write
        /// there.
        fn make_principal(&self, id: BruceId, own_sc: BruceId, kind: PrincipalType) {
            let alice = self.ids.owner;
            let principal = Principal::builder()
                .with_id(id)
                .with_domain(self.ids.domain)
                .with_type(kind)
                .with_security_context(own_sc)
                .build()
                .unwrap();
            let principal = serde_json::to_string(&principal).unwrap();
            let public = self.ids.public_sc;
            accepted(self.write(
                id,
                Index::PrincipalRecord,
                &id,
                public,
                alice,
                &self.founder,
                "-",
                principal,
            ));
            accepted(
                self.write(
                    own_sc,
                    Index::SecurityContextRecord,
                    &own_sc,
                    own_sc,
                    alice,
                    &self.founder,
                    "-",
                    serde_json::to_string(
                        &self
                            .sc_builder(own_sc, self.ids.root_sc)
                            .with_principal(id)
                            .build()
                            .unwrap(),
                    )
                    .unwrap(),
                ),
            );
            let (membership, payload) =
                self.membership(own_sc, id, &[Permission::Admin, Permission::Read, Permission::Write]);
            let sort = id.canonical();
            accepted(self.write(
                membership,
                Index::SecurityContextMemberships,
                &own_sc,
                own_sc,
                alice,
                &self.founder,
                &sort,
                payload,
            ));
        }

        /// Bob, a user, with his Key, which Alice records.
        fn make_bob(&self) {
            self.make_principal(BOB, BOB_SC, PrincipalType::User);
            let key = Key::builder()
                .with_id(BOB_KEY)
                .with_principal(BOB)
                .with_cipher_suite(SUITE_1)
                .with_use(KeyUse::Signing)
                .with_recovery(false)
                .with_public_key(self.bob.public_key())
                .with_status(KeyStatus::Current)
                .build()
                .unwrap();
            let sort = BOB_KEY.canonical();
            let public = self.ids.public_sc;
            let payload = serde_json::to_string(&key).unwrap();
            accepted(self.write(
                BOB_KEY,
                Index::PrincipalRecord,
                &BOB,
                public,
                self.ids.owner,
                &self.founder,
                &sort,
                payload,
            ));
        }
    }

    fn accepted(answer: Answer) -> Item {
        match answer {
            Answer::Accepted { record, .. } => record,
            other => panic!("expected the record to be admitted, not {other:?}"),
        }
    }

    fn refused(answer: Answer) -> (Check, String, Vec<Item>) {
        match answer {
            Answer::Rejected {
                check,
                reason,
                reported,
            } => (check, reason, reported),
            other => panic!("expected the record to be refused, not {other:?}"),
        }
    }

    fn name(subject: BruceId, label: &str, name: &str) -> String {
        serde_json::to_string(
            &Attestation::builder()
                .with_subject(subject)
                .with_label(label)
                .with_claims([Claim::builder()
                    .with_name(directory::claim::DISPLAY_NAME)
                    .with_value(name)])
                .with_documents(Vec::<DocumentChecked>::new())
                .with_attachments(Vec::<Attachment>::new())
                .with_basis(Vec::<Item>::new())
                .build()
                .unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn a_principal_writes_only_where_a_membership_or_an_edge_lets_it() {
        let domain = domain();
        domain.make_bob();
        let alice = domain.ids.owner;
        let perimeter = domain.perimeter();
        assert_eq!(perimeter.root_sc(), &domain.ids.root_sc);
        assert!(
            perimeter.holds(&alice, &SHARED, Permission::Admin).unwrap(),
            "an Owner holds Admin everywhere"
        );
        assert_eq!(
            perimeter.permissions(&BOB, &domain.ids.public_sc).unwrap(),
            vec![Permission::Read]
        );

        // Alice makes an SC; Bob, no member of it, may not write its directory, and as a member may.
        accepted(domain.write(
            SHARED,
            Index::SecurityContextRecord,
            &SHARED,
            SHARED,
            alice,
            &domain.founder,
            "-",
            domain.sc(SHARED),
        ));
        let sort = directory::sort_key(&BOB, &BOB, "team").unwrap();
        let attestation = BruceId::from_literal("Z-J70-011-110");
        let (check, _, _) = refused(domain.write(
            attestation,
            Index::SecurityContextDirectory,
            &SHARED,
            SHARED,
            BOB,
            &domain.bob,
            &sort,
            name(BOB, "team", "Bob"),
        ));
        assert_eq!(check, Check::Authorisation);
        let (membership, payload) = domain.membership(SHARED, BOB, &[Permission::Write]);
        accepted(domain.write(
            membership,
            Index::SecurityContextMemberships,
            &SHARED,
            SHARED,
            alice,
            &domain.founder,
            &BOB.canonical(),
            payload,
        ));
        let written = accepted(domain.write(
            attestation,
            Index::SecurityContextDirectory,
            &SHARED,
            SHARED,
            BOB,
            &domain.bob,
            &sort,
            name(BOB, "team", "Bob"),
        ));
        assert_eq!(written.metadata().notarisations().len(), 1);

        // An Edge from Bob's own SC into another passes on what Bob holds there, as far as the Edge allows.
        let below = BruceId::from_literal("Z-J70-011-111");
        accepted(domain.write(
            below,
            Index::SecurityContextRecord,
            &below,
            below,
            alice,
            &domain.founder,
            "-",
            domain.sc(below),
        ));
        let edge = Membership::builder()
            .with_security_context(below)
            .with_member(BOB_SC)
            .with_member_kind(MemberKind::SecurityContext)
            .with_permissions([Permission::Read])
            .with_status(MembershipStatus::Active)
            .build()
            .unwrap();
        let id = BruceId::new_compound(below.as_base().unwrap(), BOB_SC.as_base().unwrap());
        accepted(domain.write(
            id,
            Index::SecurityContextMemberships,
            &below,
            below,
            alice,
            &domain.founder,
            &BOB_SC.canonical(),
            serde_json::to_string(&edge).unwrap(),
        ));
        assert_eq!(
            domain.perimeter().permissions(&BOB, &below).unwrap(),
            vec![Permission::Read]
        );
    }

    #[test]
    fn an_id_its_writer_allocated_lies_in_a_nodes_sub_block() {
        let domain = domain();
        let alice = domain.ids.owner;
        let public = domain.ids.public_sc;
        let write = |id: BruceId, label: &str| {
            let sort = directory::sort_key(&alice, &alice, label).unwrap();
            let (record, now) = domain.entry(
                id,
                id,
                None,
                Index::SecurityContextDirectory,
                &public,
                public,
                alice,
                name(alice, label, "Ali"),
            );
            domain.submit(&record, &domain.founder, &sort, now)
        };

        // In the Domain's Block, but in no Node's sub-Block: no Node issued it.
        let (check, reason, _) = refused(write(BruceId::from_literal("Z-J70-000-180"), "outside"));
        assert_eq!(check, Check::Identifiers, "{reason}");
        // An Index under a Base ID outside every sub-Block, which is no Node's to allocate under.
        let under = BruceId::new_allocated(
            BruceId::from_literal("Z-J70-000-181").as_base().unwrap(),
            bruce_graphql::bruce_id::BaseId::from_u128(1),
        );
        let (check, reason, _) = refused(write(under, "under"));
        assert_eq!(check, Check::Identifiers, "{reason}");

        // The Node's sub-Block, and an Index under a Base ID in it, are where the Node allocates.
        accepted(write(BruceId::from_literal("Z-J70-011-180"), "inside"));
        let under = BruceId::new_allocated(
            BruceId::from_literal("Z-J70-011-181").as_base().unwrap(),
            bruce_graphql::bruce_id::BaseId::from_u128(1),
        );
        accepted(write(under, "indexed"));
    }

    #[test]
    fn the_sequencer_grants_sub_blocks_in_order_and_never_twice() {
        let domain = domain();
        let (alice, node) = (domain.ids.owner, domain.ids.node);
        let sub_blocks = domain.ids.sub_blocks;
        let held = || {
            owned::held(&owned::grants(&domain.storage, &sub_blocks).unwrap())
                .into_iter()
                .map(|(prefix, holder)| (prefix.trim_start_matches('0').to_string(), holder))
                .collect::<Vec<_>>()
        };
        assert_eq!(held(), vec![("ZJ7001".to_string(), node)], "the Founding's grant");

        // The sequencer, asking for itself, is granted the next free sub-Block at once.
        let (_, now) = domain.times();
        accepted(domain.perimeter().request_sub_block(now).unwrap());
        assert_eq!(held()[1], ("ZJ7002".to_string(), node));

        // A decision at a position already taken, by a decider which read an old head, is refused.
        let grant = |id: BruceId, author: BruceId, position: u64, prefix: &str| {
            let (signed_at, now) = domain.times();
            let grant = SubBlockGrant::builder()
                .with_node(BOB)
                .with_sub_block(format!("0000000000000000{prefix}"))
                .with_status(SubBlockStatus::Granted)
                .build()
                .unwrap();
            let record = Record::Object(
                Object::builder()
                    .with_id(id)
                    .with_object_id(id)
                    .with_predecessors(Vec::<BruceId>::new())
                    .with_sequence(sub_blocks)
                    .with_security_context(domain.ids.nodes_sc)
                    .with_author(author)
                    .with_sort_key(owned::position_key(position))
                    .with_signed_at(signed_at)
                    .with_content_type("application/json")
                    .with_payload(serde_json::to_string(&grant).unwrap())
                    .build()
                    .unwrap(),
            );
            (record, now)
        };
        let submit_as = |(record, now): (Record, Time), signer: &dyn Signer| {
            domain
                .perimeter()
                .admit(&submit(&record, signer).unwrap(), "data", &SortKey::Application, now)
                .unwrap()
        };
        let (check, reason, _) = refused(submit_as(
            grant(BruceId::from_literal("Z-J70-011-190"), node, 2, "ZJ7009"),
            &domain.node,
        ));
        assert_eq!(check, Check::Authorisation, "{reason}");
        // One overlapping a sub-Block held, or holding the Block's own IDs, is refused.
        for prefix in ["ZJ7002", "ZJ700", "ZJ7000"] {
            let (check, reason, _) = refused(submit_as(
                grant(BruceId::from_literal("Z-J70-011-191"), node, 3, prefix),
                &domain.node,
            ));
            assert_eq!(check, Check::Rules, "{prefix}: {reason}");
        }
        // Only the Owning Principal decides, not even an Owner of the Domain.
        let (check, reason, _) = refused(submit_as(
            grant(BruceId::from_literal("Z-J70-011-192"), alice, 3, "ZJ7009"),
            &domain.founder,
        ));
        assert_eq!(check, Check::Authorisation, "{reason}");

        // Another Node, Bob here, a member of the Nodes SC, asks by a Proposal, which the sequencer answers, once. He
        // needs nothing on the Root SC.
        domain.make_bob();
        let nodes = domain.ids.nodes_sc;
        let (id, payload) = domain.membership(nodes, BOB, &[Permission::Read, Permission::Write]);
        accepted(domain.write(
            id,
            Index::SecurityContextMemberships,
            &nodes,
            nodes,
            alice,
            &domain.founder,
            &BOB.canonical(),
            payload,
        ));
        let (signed_at, now) = domain.times();
        let request = Record::Object(
            Object::builder()
                .with_id(BruceId::from_literal("Z-J70-011-193"))
                .with_object_id(BruceId::from_literal("Z-J70-011-193"))
                .with_predecessors(Vec::<BruceId>::new())
                .with_sequence(domain.ids.sub_block_proposals)
                .with_security_context(domain.ids.nodes_sc)
                .with_author(BOB)
                .with_sort_key(signed_at.to_string())
                .with_signed_at(signed_at)
                .with_content_type("application/json")
                .with_payload(
                    serde_json::to_string(&SubBlockRequest::builder().with_node(BOB).build().unwrap()).unwrap(),
                )
                .build()
                .unwrap(),
        );
        accepted(
            domain
                .perimeter()
                .admit(
                    &submit(&request, &domain.bob).unwrap(),
                    "data",
                    &SortKey::Application,
                    now,
                )
                .unwrap(),
        );
        let as_bob = || {
            Perimeter::open(
                &domain.storage,
                BOB,
                &domain.node,
                Box::new(crate::record::CountingAllocator::new(BOB.as_base().unwrap(), 1)),
            )
            .unwrap()
        };
        assert_eq!(
            as_bob().pending_sub_block_request().unwrap(),
            Some(BruceId::from_literal("Z-J70-011-193")),
            "Bob sees his own request waiting, so does not ask again"
        );
        assert_eq!(
            domain.perimeter().pending_sub_block_request().unwrap(),
            None,
            "not the sequencer's own"
        );
        let (_, now) = domain.times();
        let answers = domain.perimeter().decide_sub_block_requests(now).unwrap();
        assert_eq!(answers.len(), 1);
        assert_eq!(as_bob().pending_sub_block_request().unwrap(), None, "answered");
        accepted(answers.into_iter().next().unwrap());
        assert_eq!(held()[2], ("ZJ7003".to_string(), BOB));
        let (_, now) = domain.times();
        assert!(
            domain.perimeter().decide_sub_block_requests(now).unwrap().is_empty(),
            "answered once"
        );

        // A Node which is not the sequencer refuses to admit a decision, which only the sequencer may.
        let elsewhere = as_bob();
        assert!(!elsewhere.is_sub_block_sequencer().unwrap());
        let (record, now) = grant(BruceId::from_literal("Z-J70-011-194"), node, 4, "ZJ7009");
        let (check, reason, _) = refused(
            elsewhere
                .admit(
                    &submit(&record, &domain.node).unwrap(),
                    "data",
                    &SortKey::Application,
                    now,
                )
                .unwrap(),
        );
        assert_eq!(check, Check::Authorisation, "{reason}");
        assert!(reason.contains("sequencer"), "{reason}");
    }

    #[test]
    fn a_node_asks_for_a_sub_block_when_half_is_spent_and_moves_on_when_one_is_used_up() {
        use crate::allocator::SubBlockAllocator;
        // A sub-Block of 1,024 IDs, `Z-J70-010-0XX`, so that half is soon spent.
        let block = "0000000000000000ZJ700100";
        let domain = domain_with(block);
        let ids = domain.ids;
        let mut allocator =
            SubBlockAllocator::open(&domain.storage, ids.node, ids.node_sc, &domain.node, ids.sub_blocks).unwrap();
        let first = Range::from_prefix(block).unwrap();
        // The Founding's own IDs and its first reservation are spent.
        assert_eq!(allocator.next().unwrap(), first.nth(RESERVATION).unwrap());
        let mut issued = 1;
        while !allocator.needs_more().unwrap() {
            allocator.next().unwrap();
            issued += 1;
        }
        assert!(issued < 512, "half is 512, of which the Founding spent 128");
        let (_, now) = domain.times();
        accepted(domain.perimeter().request_sub_block(now).unwrap());
        assert!(!allocator.needs_more().unwrap(), "a quarter of the two is spent");

        // The rest of the first is issued, then the second, which the Node was granted, with no gap or repeat.
        let mut last = None;
        loop {
            let id = allocator.next().unwrap();
            let in_first = id.canonical()[1..].starts_with(block);
            if !in_first {
                let granted = owned::of_node(
                    &owned::held(&owned::grants(&domain.storage, &ids.sub_blocks).unwrap()),
                    &ids.node,
                );
                assert_eq!(granted.len(), 2);
                assert!(
                    id.canonical()[1..].starts_with(granted[1].as_str()),
                    "{id} is in the second"
                );
                assert_eq!(
                    id,
                    Range::from_prefix(&granted[1]).unwrap().nth(0).unwrap(),
                    "from its first ID"
                );
                assert!(last.is_some_and(|last: BruceId| last.canonical()[1..].starts_with(block)));
                break;
            }
            last = Some(id);
        }
    }

    #[test]
    fn an_sc_names_the_principal_whose_own_sc_it_is_and_no_other() {
        let domain = domain();
        domain.make_bob();
        let ids = &domain.ids;
        let other = BruceId::from_literal("Z-J70-011-1B0");
        let claim = |sc: BruceId, principal: BruceId| {
            serde_json::to_string(
                &domain
                    .sc_builder(sc, ids.root_sc)
                    .with_principal(principal)
                    .build()
                    .unwrap(),
            )
            .unwrap()
        };
        let (check, reason, _) = refused(domain.write(
            other,
            Index::SecurityContextRecord,
            &other,
            other,
            ids.owner,
            &domain.founder,
            "-",
            claim(other, BOB),
        ));
        assert_eq!(check, Check::Rules, "{reason}");
        assert!(reason.contains("not a Principal whose own SC"), "{reason}");
        // Bob's own SC names him, which is fixed: a new Version of its record may not drop or change it.
        let (record, now) = domain.entry(
            BruceId::from_literal("Z-J70-011-1B1"),
            BOB_SC,
            Some(BOB_SC),
            Index::SecurityContextRecord,
            &BOB_SC,
            BOB_SC,
            ids.owner,
            domain.sc(BOB_SC),
        );
        let (check, reason, _) = refused(domain.submit(&record, &domain.founder, "-", now));
        assert_eq!(check, Check::Rules, "{reason}");
        assert!(reason.contains("fixed"), "{reason}");
    }

    #[test]
    fn a_node_pulls_another_nodes_feed_and_holds_aside_what_it_cannot_yet_verify() {
        use crate::node::Node;
        use crate::storage::{Cursor, Feed};
        let domain = domain();
        let ids = domain.ids;
        let node_a = Node::open(&domain.storage, ids.node, &domain.node).unwrap();
        let generation = domain.storage.generation().unwrap();
        let page = |feed: Feed| match feed {
            Feed::Page { changes, last, .. } => (changes, last),
            other => panic!("not a page: {other:?}"),
        };

        // A second store of the Domain, begun with the Founding's records as joining a Node would begin it, its Cursor of
        // the first Node at the Founding's end.
        let root_b = TestDir::new("replica");
        let reads = domain.clock.clone();
        let storage_b = FileStorage::open_with_clock(
            &root_b.path().join(crate::storage::ROOT),
            &ids.domain,
            Box::new(move || {
                time::OffsetDateTime::from_unix_timestamp(reads.load(std::sync::atomic::Ordering::Relaxed)).unwrap()
            }),
        )
        .unwrap();
        let (founding, founded_last) = page(domain.storage.changes(generation, 0, 1000).unwrap());
        for change in &founding {
            storage_b.put(&change.record, Some(&ids.node.canonical())).unwrap();
        }
        storage_b
            .set_cursor(Cursor {
                node: ids.node,
                generation,
                number: founded_last,
            })
            .unwrap();
        let node_b = Node::open(&storage_b, ids.node, &domain.node).unwrap();

        // On the first Node, Bob is made, with his Key, and, as a member of the Nodes SC, asks for a sub-Block.
        domain.make_bob();
        let nodes = ids.nodes_sc;
        let (id, payload) = domain.membership(nodes, BOB, &[Permission::Read, Permission::Write]);
        accepted(domain.write(
            id,
            Index::SecurityContextMemberships,
            &nodes,
            nodes,
            ids.owner,
            &domain.founder,
            &BOB.canonical(),
            payload,
        ));
        let request_id = BruceId::from_literal("Z-J70-011-1A0");
        let (signed_at, now) = domain.times();
        let request = Record::Object(
            Object::builder()
                .with_id(request_id)
                .with_object_id(request_id)
                .with_predecessors(Vec::<BruceId>::new())
                .with_sequence(ids.sub_block_proposals)
                .with_security_context(nodes)
                .with_author(BOB)
                .with_sort_key(signed_at.to_string())
                .with_signed_at(signed_at)
                .with_content_type("application/json")
                .with_payload(
                    serde_json::to_string(&SubBlockRequest::builder().with_node(BOB).build().unwrap()).unwrap(),
                )
                .build()
                .unwrap(),
        );
        accepted(
            domain
                .perimeter()
                .admit(
                    &submit(&request, &domain.bob).unwrap(),
                    "data",
                    &SortKey::Application,
                    now,
                )
                .unwrap(),
        );

        // The second Node is given the page with Bob's request first, before his Key: it is held aside, and stored once
        // the rest of the page has brought the Key. (Only the request is moved: an Object's later Version before its
        // Predecessors would be taken for a fork, which one writer's feed never gives; replication.md Section 10.)
        let Feed::Page {
            generation: served_generation,
            mut changes,
            last,
            more,
        } = node_a.changes(&ids.node, generation, founded_last, 1000).unwrap()
        else {
            panic!("a page")
        };
        let at = changes
            .iter()
            .position(|change| change.record.value().id() == &request_id)
            .unwrap();
        let moved = changes.remove(at);
        changes.insert(0, moved);
        let count = changes.len();
        let (_, now) = domain.times();
        let received = node_b
            .receive(
                &ids.node,
                Feed::Page {
                    generation: served_generation,
                    changes,
                    last,
                    more,
                },
                now,
            )
            .unwrap();
        assert!(received.held_aside >= 1, "{received:?}");
        assert_eq!(received.released, received.held_aside, "{received:?}");
        assert_eq!(received.stored + received.held_aside, count, "{received:?}");
        assert!(storage_b.held_aside().unwrap().is_empty());
        assert!(
            !storage_b.get_version(&request_id).unwrap().is_empty(),
            "Bob's request is held"
        );
        assert_eq!(storage_b.cursor(&ids.node).unwrap().unwrap().number, last);

        // Pulling again brings nothing; a grant made later on the first Node is brought by the next pull.
        let fetch = |cursor: &Cursor| node_a.changes(&ids.node, cursor.generation, cursor.number, 2);
        let (_, now) = domain.times();
        assert_eq!(node_b.pull(&ids.node, fetch, now).unwrap().stored, 0);
        accepted(domain.perimeter().request_sub_block(now).unwrap());
        let (_, now) = domain.times();
        let pulled = node_b.pull(&ids.node, fetch, now).unwrap();
        assert!(pulled.stored >= 1, "{pulled:?}");
        assert_eq!(owned::grants(&storage_b, &ids.sub_blocks).unwrap().len(), 2);

        // The second Node does not send back what came from the first.
        let (back, _) = page(node_b.changes(&ids.node, generation, 0, 1000).unwrap());
        assert!(back.is_empty(), "{back:?}");

        // A stranger, whom the Domain does not know, is served nothing; Bob, only the records of the SCs he may read:
        // the Public SC, as everyone the Domain knows may (Rule 7), his own and the Nodes SC.
        let (all, _) = page(domain.storage.changes(generation, 0, 1000).unwrap());
        let stranger = BruceId::from_literal("Z-J70-011-1ZZ");
        assert!(
            page(node_a.changes(&stranger, generation, 0, 1000).unwrap())
                .0
                .is_empty()
        );
        let (bobs, _) = page(node_a.changes(&BOB, generation, 0, 1000).unwrap());
        assert!(
            !bobs.is_empty() && bobs.len() < all.len(),
            "{} of {}",
            bobs.len(),
            all.len()
        );
        let mut seen = std::collections::BTreeSet::new();
        for change in &bobs {
            let record: Record = read(change.record.value().submission()).unwrap();
            assert!(
                [ids.public_sc, BOB_SC, nodes].contains(record.security_context()),
                "{record:?}"
            );
            seen.insert(*record.security_context());
        }
        assert!(seen.contains(&ids.public_sc));

        // A record whose signature does not verify against the Key it names is reported and not stored.
        let mut forged = serde_json::to_value(&all[0].record).unwrap();
        let signature = forged["value"]["signature"]["value"].as_str().unwrap().to_string();
        let flipped = if signature.starts_with('A') { "B" } else { "A" };
        forged["value"]["signature"]["value"] = serde_json::Value::String(format!("{flipped}{}", &signature[1..]));
        let forged: Item = serde_json::from_value(forged).unwrap();
        let (_, now) = domain.times();
        let Receipt::Invalid { reported, .. } = domain.perimeter().receive(&forged, &BOB, now).unwrap() else {
            panic!("a forged signature is invalid")
        };
        let Record::Exception(exception) = read::<Record>(reported.value().submission()).unwrap() else {
            panic!("an Exception is reported")
        };
        assert_eq!(*exception.kind(), ExceptionKind::NotarisationInvalid);
    }

    #[test]
    fn a_resubmission_is_answered_and_a_duplicate_reported() {
        let domain = domain();
        let alice = domain.ids.owner;
        let public = domain.ids.public_sc;
        let sort = directory::sort_key(&alice, &alice, "friends").unwrap();
        let id = BruceId::from_literal("Z-J70-011-120");
        let (record, now) = domain.entry(
            id,
            id,
            None,
            Index::SecurityContextDirectory,
            &public,
            public,
            alice,
            name(alice, "friends", "Ali"),
        );
        let first = accepted(domain.submit(&record, &domain.founder, &sort, now));
        let Answer::Resubmitted(again) = domain.submit(&record, &domain.founder, &sort, now) else {
            panic!("the same bytes again are a resubmission")
        };
        assert_eq!(again.value(), first.value());

        // Another record with the ID is refused, and reported to the Exceptions SC, which handles the Public SC's.
        let other_sort = directory::sort_key(&alice, &alice, "work").unwrap();
        let (other, now) = domain.entry(
            id,
            id,
            None,
            Index::SecurityContextDirectory,
            &public,
            public,
            alice,
            name(alice, "work", "A."),
        );
        let (check, _, reported) = refused(domain.submit(&other, &domain.founder, &other_sort, now));
        assert_eq!(check, Check::Identifiers);
        assert_eq!(reported.len(), 1);
        let Record::Exception(exception) = read::<Record>(reported[0].value().submission()).unwrap() else {
            panic!("an Exception is reported")
        };
        assert_eq!(
            (*exception.kind(), *exception.subject()),
            (ExceptionKind::DuplicateId, id)
        );
        assert_eq!(
            *exception.security_context(),
            domain.ids.exceptions_sc,
            "the Exceptions SC handles the Public SC's Exceptions, not the Root SC"
        );

        // An ID outside the Domain's Blocks is refused.
        let foreign = BruceId::from_literal("Z-K00-000-120");
        let (record, now) = domain.entry(
            foreign,
            foreign,
            None,
            Index::SecurityContextDirectory,
            &public,
            public,
            alice,
            name(alice, "x", "A"),
        );
        let sort = directory::sort_key(&alice, &alice, "x").unwrap();
        assert_eq!(
            refused(domain.submit(&record, &domain.founder, &sort, now)).0,
            Check::Identifiers
        );
    }

    #[test]
    fn security_records_keep_their_rules() {
        let domain = domain();
        domain.make_bob();
        let alice = domain.ids.owner;
        let root = domain.ids.root_sc;

        // An index's record in the wrong SC is refused.
        let (membership, payload) = domain.membership(root, BOB, &[Permission::Read]);
        let (check, _, _) = refused(domain.write(
            membership,
            Index::SecurityContextMemberships,
            &root,
            domain.ids.public_sc,
            alice,
            &domain.founder,
            &BOB.canonical(),
            payload,
        ));
        assert_eq!(check, Check::Form);

        // Alice may not leave the Root SC with no Admin (Rule 2): her Membership's next Version names its head.
        let (id, payload) = domain.membership(root, alice, &[Permission::Read, Permission::Write]);
        let head = *domain
            .storage
            .get(
                &hash_key(
                    &domain.ids.domain,
                    "security",
                    &Index::SecurityContextMemberships.sequence(&root).unwrap(),
                ),
                &alice.canonical(),
            )
            .unwrap()
            .unwrap()
            .value()
            .id();
        let version = BruceId::from_literal("Z-J70-011-130");
        let (record, now) = domain.entry(
            version,
            id,
            Some(head),
            Index::SecurityContextMemberships,
            &root,
            root,
            alice,
            payload.clone(),
        );
        let (check, reason, _) = refused(domain.submit(&record, &domain.founder, &alice.canonical(), now));
        assert_eq!(check, Check::Rules, "{reason}");

        // A change which names an earlier head than the current one is refused, so an offline change cannot undo one.
        let (record, now) = domain.entry(
            version,
            id,
            None,
            Index::SecurityContextMemberships,
            &root,
            root,
            alice,
            payload,
        );
        assert_eq!(
            refused(domain.submit(&record, &domain.founder, &alice.canonical(), now)).0,
            Check::Authorisation
        );

        // Bob, no Admin of the Root SC, may not make himself one.
        let (membership, payload) = domain.membership(root, BOB, &[Permission::Admin]);
        let (check, _, _) = refused(domain.write(
            membership,
            Index::SecurityContextMemberships,
            &root,
            root,
            BOB,
            &domain.bob,
            &BOB.canonical(),
            payload,
        ));
        assert_eq!(check, Check::Authorisation);
    }

    #[test]
    fn an_authority_is_governed_by_the_admins_of_its_sc_and_holds_no_keys() {
        let domain = domain();
        domain.make_bob();
        domain.make_principal(TREASURY, TREASURY_SC, PrincipalType::Authority);
        let alice = domain.ids.owner;
        let public = domain.ids.public_sc;
        let to_alice = serde_json::to_string(
            &Delegation::builder()
                .with_subject(TREASURY)
                .with_actor(alice)
                .with_permissions([Permission::Write])
                .with_security_contexts([TREASURY_SC])
                .build()
                .unwrap(),
        )
        .unwrap();
        let id = delegation::delegation_id(&TREASURY, &alice).unwrap();
        let sort = alice.canonical();

        // Bob governs nothing yet; once Alice makes him an Admin of the treasury's SC, he grants its Delegations.
        let (check, _, _) = refused(domain.write(
            id,
            Index::PrincipalDelegations,
            &TREASURY,
            public,
            BOB,
            &domain.bob,
            &sort,
            to_alice.clone(),
        ));
        assert_eq!(check, Check::Rules);
        let (membership, payload) = domain.membership(TREASURY_SC, BOB, &[Permission::Admin]);
        accepted(domain.write(
            membership,
            Index::SecurityContextMemberships,
            &TREASURY_SC,
            TREASURY_SC,
            alice,
            &domain.founder,
            &BOB.canonical(),
            payload,
        ));
        let granted = accepted(domain.write(
            id,
            Index::PrincipalDelegations,
            &TREASURY,
            public,
            BOB,
            &domain.bob,
            &sort,
            to_alice,
        ));

        // Alice now writes in the treasury's name in its SC, and the Notarisation names the Delegation.
        let (record, now) = domain.entry(
            BruceId::from_literal("Z-J70-011-140"),
            BruceId::from_literal("Z-J70-011-140"),
            None,
            Index::SecurityContextDirectory,
            &TREASURY_SC,
            TREASURY_SC,
            TREASURY,
            name(BOB, "FX", "Bob"),
        );
        let Record::Object(object) = record else { unreachable!() };
        let mut object = object.into_builder();
        object.set_actor(alice);
        let record = Record::Object(object.build().unwrap());
        let sort = directory::sort_key(&BOB, &TREASURY, "FX").unwrap();
        let written = accepted(domain.submit(&record, &domain.founder, &sort, now));
        let statement: crate::records::NotaryStatement =
            read(written.metadata().notarisations()[0].statement()).unwrap();
        assert_eq!(statement.admitted().delegation(), Some(granted.value().id()));

        // A Key for the treasury is refused, whoever writes it.
        let key = Key::builder()
            .with_id(BruceId::from_literal("Z-J70-011-141"))
            .with_principal(TREASURY)
            .with_cipher_suite(SUITE_1)
            .with_use(KeyUse::Signing)
            .with_recovery(false)
            .with_public_key(domain.bob.public_key())
            .with_status(KeyStatus::Current)
            .build()
            .unwrap();
        let key_id = BruceId::from_literal("Z-J70-011-141");
        let (check, _, _) = refused(domain.write(
            key_id,
            Index::PrincipalRecord,
            &TREASURY,
            public,
            alice,
            &domain.founder,
            &key_id.canonical(),
            serde_json::to_string(&key).unwrap(),
        ));
        assert_eq!(check, Check::Rules);
    }

    /// A Sequence's Descriptor, its first record, by Alice, in the SC given.
    fn descriptor(domain: &Domain, id: BruceId, sc: BruceId, kind: SequenceType) -> (Record, Time) {
        let (signed_at, now) = domain.times();
        let descriptor = Descriptor::builder()
            .with_security_context(sc)
            .with_sequence_type(kind)
            .with_data_set_type(crate::records::DataSetType::List)
            .build()
            .unwrap();
        let record = Record::Object(
            Object::builder()
                .with_id(id)
                .with_object_id(id)
                .with_predecessors(Vec::<BruceId>::new())
                .with_sequence(id)
                .with_security_context(sc)
                .with_author(domain.ids.owner)
                .with_signed_at(signed_at)
                .with_content_type("application/json")
                .with_payload(serde_json::to_string(&descriptor).unwrap())
                .build()
                .unwrap(),
        );
        (record, now)
    }

    #[test]
    fn versions_under_an_observation_sequence_admitted_before_its_descriptor_are_reported() {
        let domain = domain();
        let alice = domain.ids.owner;
        accepted(domain.write(
            SHARED,
            Index::SecurityContextRecord,
            &SHARED,
            SHARED,
            alice,
            &domain.founder,
            "-",
            domain.sc(SHARED),
        ));
        let notes = BruceId::from_literal("Z-J70-011-150");
        let readings = BruceId::from_literal("Z-J70-011-151");
        let (record, now) = descriptor(&domain, notes, SHARED, SequenceType::Application);
        accepted(domain.submit(&record, &domain.founder, "-", now));

        // A note whose ID an application allocated under the readings' ID, before the readings' Descriptor is held.
        let stray = BruceId::new_allocated(
            readings.as_base().unwrap(),
            bruce_graphql::bruce_id::BaseId::from_u128(5),
        );
        let note = |id: BruceId, domain: &Domain| {
            let (signed_at, now) = domain.times();
            let record = Record::Object(
                Object::builder()
                    .with_id(id)
                    .with_object_id(id)
                    .with_predecessors(Vec::<BruceId>::new())
                    .with_sequence(notes)
                    .with_security_context(SHARED)
                    .with_author(alice)
                    .with_sort_key("a note")
                    .with_signed_at(signed_at)
                    .with_content_type("application/json")
                    .with_payload(r#"{"text":"hello"}"#)
                    .build()
                    .unwrap(),
            );
            domain
                .perimeter()
                .admit(
                    &submit(&record, &domain.founder).unwrap(),
                    "data",
                    &SortKey::Application,
                    now,
                )
                .unwrap()
        };
        accepted(note(stray, &domain));

        // When the readings' Descriptor arrives, the stray is reported to the Exceptions SC, which handles SHARED's
        // Exceptions, and another such Version is refused.
        let (record, now) = descriptor(&domain, readings, SHARED, SequenceType::Observation);
        let Answer::Accepted { reported, .. } = domain.submit(&record, &domain.founder, "-", now) else {
            panic!("the Descriptor is admitted")
        };
        assert_eq!(reported.len(), 1);
        let Record::Exception(exception) = read::<Record>(reported[0].value().submission()).unwrap() else {
            panic!("an Exception is reported")
        };
        assert_eq!(
            (*exception.kind(), *exception.subject(), *exception.security_context()),
            (
                ExceptionKind::VersionUnderObservationSequence,
                readings,
                domain.ids.exceptions_sc
            )
        );
        let another = BruceId::new_allocated(
            readings.as_base().unwrap(),
            bruce_graphql::bruce_id::BaseId::from_u128(6),
        );
        assert_eq!(refused(note(another, &domain)).0, Check::Form);
    }

    #[test]
    fn anyone_makes_an_sc_under_a_parent_they_administer() {
        let domain = domain();
        domain.make_bob();
        let mine = BruceId::from_literal("Z-J70-011-160");
        let theirs = BruceId::from_literal("Z-J70-011-161");

        // Bob is an Admin of his own SC, so he makes an SC under it, and holds Admin in it through its parent.
        accepted(domain.write(
            mine,
            Index::SecurityContextRecord,
            &mine,
            mine,
            BOB,
            &domain.bob,
            "-",
            domain.sc_under(mine, BOB_SC),
        ));
        assert!(domain.perimeter().holds(&BOB, &mine, Permission::Admin).unwrap());
        assert!(
            domain
                .perimeter()
                .holds(&domain.ids.owner, &mine, Permission::Admin)
                .unwrap(),
            "an Owner holds Admin everywhere"
        );

        // He holds no Admin in the Root SC, so he may not make an SC under it, nor one with no parent.
        let (check, _, _) = refused(domain.write(
            theirs,
            Index::SecurityContextRecord,
            &theirs,
            theirs,
            BOB,
            &domain.bob,
            "-",
            domain.sc(theirs),
        ));
        assert_eq!(check, Check::Authorisation);
        let orphan = serde_json::to_string(
            &SecurityContext::builder()
                .with_id(theirs)
                .with_domain(domain.ids.domain)
                .with_cipher_suite(SUITE_1)
                .with_encrypted(false)
                .with_conflict_resolution(ConflictResolutionPolicy::Settle)
                .with_handles_exceptions(false)
                .with_exceptions_parent(domain.ids.root_sc)
                .build()
                .unwrap(),
        )
        .unwrap();
        let (check, _, _) = refused(domain.write(
            theirs,
            Index::SecurityContextRecord,
            &theirs,
            theirs,
            BOB,
            &domain.bob,
            "-",
            orphan,
        ));
        assert_eq!(check, Check::Rules);

        // An SC's parent is fixed: a later Version which moves it is refused.
        let head = *domain
            .storage
            .get(
                &hash_key(
                    &domain.ids.domain,
                    "security",
                    &Index::SecurityContextRecord.sequence(&mine).unwrap(),
                ),
                "-",
            )
            .unwrap()
            .unwrap()
            .value()
            .id();
        let (record, now) = domain.entry(
            BruceId::from_literal("Z-J70-011-162"),
            mine,
            Some(head),
            Index::SecurityContextRecord,
            &mine,
            mine,
            BOB,
            domain.sc_under(mine, domain.ids.root_sc),
        );
        assert_eq!(refused(domain.submit(&record, &domain.bob, "-", now)).0, Check::Rules);
    }

    /// The IndexEntry at a place, read.
    fn entry_at(domain: &Domain, index: Index, owner: &BruceId, sort: &BruceId) -> (Item, Object, IndexEntry) {
        let hash = hash_key(&domain.ids.domain, index.kind(), &index.sequence(owner).unwrap());
        let item = domain
            .storage
            .get(&hash, &sort.canonical())
            .unwrap()
            .unwrap_or_else(|| panic!("no entry in {} of {owner} at {sort}", index.name()));
        let Record::Object(object) = read::<Record>(item.value().submission()).unwrap() else {
            panic!("an IndexEntry is an Object's Version")
        };
        let entry = serde_json::from_str(object.payload()).unwrap();
        (item, object, entry)
    }

    #[test]
    fn the_node_lists_what_it_admits_in_the_indexes_beside_it() {
        let domain = domain();
        domain.make_bob();
        let alice = domain.ids.owner;
        let node = domain.ids.node;

        // Bob's record is listed in the Domain's Principals, and his SC's in the Domain's SCs, by the Node.
        let (item, object, entry) = entry_at(&domain, Index::DomainPrincipals, &domain.ids.directory_sc, &BOB);
        assert_eq!((*object.author(), *entry.object_id()), (node, BOB));
        assert_eq!(
            object.id().base_id(),
            node.as_base(),
            "a Type 1 ID, an Index under the Node's own Base ID"
        );
        assert!(
            item.metadata().notarisations().is_empty(),
            "the Node's own record needs no Notarisation"
        );
        let (_, _, entry) = entry_at(
            &domain,
            Index::DomainSecurityContexts,
            &domain.ids.directory_sc,
            &BOB_SC,
        );
        assert_eq!(*entry.object_id(), BOB_SC);

        // Bob's Membership of SHARED has its reverse entry in his own SC, which follows each change of it.
        accepted(domain.write(
            SHARED,
            Index::SecurityContextRecord,
            &SHARED,
            SHARED,
            alice,
            &domain.founder,
            "-",
            domain.sc(SHARED),
        ));
        let (membership_id, payload) = domain.membership(SHARED, BOB, &[Permission::Read]);
        let first = accepted(domain.write(
            membership_id,
            Index::SecurityContextMemberships,
            &SHARED,
            SHARED,
            alice,
            &domain.founder,
            &BOB.canonical(),
            payload,
        ));
        let (entry_item, object, entry) = entry_at(&domain, Index::PrincipalMemberships, &BOB, &SHARED);
        assert_eq!(*object.security_context(), BOB_SC);
        assert_eq!(
            (entry.indexed(), entry.object_id()),
            (first.value().id(), &membership_id)
        );
        assert!(entry.payload().contains("READ") && !entry.payload().contains("WRITE"));

        let (_, payload) = domain.membership(SHARED, BOB, &[Permission::Read, Permission::Write]);
        let (record, now) = domain.entry(
            BruceId::from_literal("Z-J70-011-170"),
            membership_id,
            Some(*first.value().id()),
            Index::SecurityContextMemberships,
            &SHARED,
            SHARED,
            alice,
            payload,
        );
        let second = accepted(domain.submit(&record, &domain.founder, &BOB.canonical(), now));
        let (_, object, entry) = entry_at(&domain, Index::PrincipalMemberships, &BOB, &SHARED);
        assert_eq!(entry.indexed(), second.value().id());
        assert_eq!(
            *object.object_id(),
            *entry_item.value().object_id().unwrap(),
            "the same entry, a later Version"
        );
        assert_eq!(object.predecessors(), &[*entry_item.value().id()]);
        assert!(entry.payload().contains("WRITE"));

        // A Descriptor is listed in its SC's Sequences.
        let notes = BruceId::from_literal("Z-J70-011-171");
        let (record, now) = descriptor(&domain, notes, SHARED, SequenceType::Application);
        accepted(domain.submit(&record, &domain.founder, "-", now));
        let (_, _, entry) = entry_at(&domain, Index::SecurityContextSequences, &SHARED, &notes);
        assert_eq!(*entry.object_id(), notes);

        // A Client may not write an index's entry itself, not even an Owner.
        let forged = serde_json::to_string(
            &IndexEntry::builder()
                .with_indexed(membership_id)
                .with_object_id(membership_id)
                .with_payload("{}")
                .build()
                .unwrap(),
        )
        .unwrap();
        let elsewhere = BruceId::from_literal("Z-J70-011-172");
        let (check, _, _) = refused(domain.write(
            BruceId::from_literal("Z-J70-011-173"),
            Index::PrincipalMemberships,
            &alice,
            domain.ids.owner_sc,
            alice,
            &domain.founder,
            &elsewhere.canonical(),
            forged,
        ));
        assert_eq!(check, Check::Authorisation);
    }
}
