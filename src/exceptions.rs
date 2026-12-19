//! Domain Exceptions (exceptions.md Section 3): the ID every Node builds alike for one Exception, the records of one,
//! and its state, worked out from the reports and resolutions a Node holds.
//!
//! An Exception's records are never Versions of one another and have no owner: every report and resolution is kept, and
//! the state is a function of the set of them, so that every Node holding the same records sees the same state,
//! whatever order they arrived in (exceptions.md Section 3.3).

use anyhow::{Context, bail, ensure};
use bruce_graphql::bruce_id::BruceId;
use sha2::{Digest, Sha256};

use crate::record::{framed, read, tie_break};
use crate::records::{Evidence, Exception, ExceptionKind, ExceptionReport, ExceptionResolution, Item, Record};
use crate::scalars::Time;

/// An Exception's kind as the schema writes it, e.g. `DUPLICATE_ID`, which its ID's digest covers.
pub fn kind_name(kind: ExceptionKind) -> anyhow::Result<String> {
    match serde_json::to_value(kind).context("Unable to write an Exception's kind")? {
        serde_json::Value::String(name) => Ok(name),
        other => bail!("An Exception's kind is written as {other}, not a string"),
    }
}

/// The Type 9 ID of the Exception of this kind about this subject, handled in the Domain Exceptions Sequence given
/// (exceptions.md Section 3.2): the Sequence's Base ID, and the SHA-256 digest of the kind and the subject's Canonical
/// form, each framed by its length.
pub fn exception_id(sequence: &BruceId, kind: ExceptionKind, subject: &BruceId) -> anyhow::Result<BruceId> {
    let Some(base) = sequence.as_base() else {
        bail!("{sequence} is not a Base ID, so it is no Domain Exceptions Sequence");
    };
    let name = kind_name(kind)?;
    let digest: [u8; 32] = Sha256::digest(framed(&[name.as_bytes(), subject.canonical().as_bytes()])).into();
    Ok(BruceId::new_digest(base, digest))
}

/// A stored record named as evidence: its ID, its signing Key and its `signedAt`, which tell apart records sharing an
/// ID.
pub fn evidence(record: &Item) -> anyhow::Result<Evidence> {
    let submission: Record = read(record.value().submission())?;
    Evidence::builder()
        .with_id(*record.value().id())
        .with_key(*record.value().signature().key())
        .with_signed_at(*submission.signed_at())
        .build()
        .context("Unable to make the evidence")
}

/// What an Exception's record holds: a report of what a Node found, or an Admin's resolution.
pub enum Content {
    Report(ExceptionReport),
    Resolution(ExceptionResolution),
}

/// An Exception's report or resolution, for its writer to submit: the Exception of this kind about this subject, in the
/// Domain Exceptions Sequence `sequence` of the SC `handler` which handles it.
pub fn exception_record(
    handler: BruceId,
    sequence: &BruceId,
    author: BruceId,
    signed_at: Time,
    kind: ExceptionKind,
    subject: BruceId,
    content: Content,
) -> anyhow::Result<Record> {
    let mut exception = Exception::builder()
        .with_id(exception_id(sequence, kind, &subject)?)
        .with_security_context(handler)
        .with_author(author)
        .with_signed_at(signed_at)
        .with_kind(kind)
        .with_subject(subject);
    match content {
        Content::Report(report) => exception.set_report(report),
        Content::Resolution(resolution) => exception.set_resolution(resolution),
    };
    Ok(Record::Exception(
        exception.build().context("Unable to make the Exception")?,
    ))
}

/// One record of an Exception's evidence, and what covers it.
#[derive(Debug, Clone)]
pub struct EvidenceState {
    pub evidence: Evidence,
    /// The resolution which counts for it: of those which cover it, the winner of the standard tie-break.
    pub resolution: Option<Item>,
    /// The resolutions which cover it and did not count, whose Admins see that they were overruled.
    pub overruled: Vec<Item>,
    /// Whether a Version names it as a Predecessor, which covers several heads (records.md Section 6.2).
    pub superseded: bool,
}

impl EvidenceState {
    /// Whether it is covered, by a resolution or by a Version which names it as a Predecessor.
    pub fn covered(&self) -> bool {
        self.resolution.is_some() || self.superseded
    }
}

/// An Exception's state (exceptions.md Section 3.3), worked out from the records of it a Node holds.
#[derive(Debug, Clone)]
pub struct ExceptionState {
    pub id: BruceId,
    pub kind: ExceptionKind,
    pub subject: BruceId,
    /// Every record any report names, in the order of their IDs, Keys and signing times.
    pub evidence: Vec<EvidenceState>,
    pub reports: Vec<Item>,
    pub resolutions: Vec<Item>,
    /// Whether the Node holds a record the Exception concerns which no report needed to name: for
    /// `VERSION_UNDER_OBSERVATION_SEQUENCE`, a stray under the subject which it has not dropped (exceptions.md Section
    /// 6.1).
    pub outstanding: bool,
}

impl ExceptionState {
    /// Whether the Exception is open: some record of its evidence is not covered, or the Node holds one outstanding.
    pub fn open(&self) -> bool {
        self.outstanding || self.evidence.iter().any(|state| !state.covered())
    }

    /// Of the records a Node found, those which no report of the Exception names, which are all it reports: nothing,
    /// if another Node reported them already (exceptions.md Section 3.3).
    pub fn unreported(&self, found: &[Evidence]) -> Vec<Evidence> {
        found
            .iter()
            .filter(|found| !self.evidence.iter().any(|state| state.evidence == **found))
            .cloned()
            .collect()
    }
}

/// Works out an Exception's state from its records, all of which have its ID, and from two things only the store knows:
/// `superseded`, whether a Version the Node holds names a record as a Predecessor, and `outstanding`, whether it holds
/// a record the Exception concerns which its reports need not name, as a stray is (exceptions.md Section 6.1).
pub fn state(
    records: &[Item],
    superseded: &dyn Fn(&Evidence) -> bool,
    outstanding: bool,
) -> anyhow::Result<ExceptionState> {
    let mut read_records = Vec::new();
    for record in records {
        let Record::Exception(exception) = read::<Record>(record.value().submission())? else {
            bail!("{} is not an Exception's record", record.value().id());
        };
        read_records.push((record, exception));
    }
    let Some((_, first)) = read_records.first() else {
        bail!("An Exception's state needs at least one of its records");
    };
    let (id, kind, subject) = (*first.id(), *first.kind(), *first.subject());
    let mut evidence: Vec<Evidence> = Vec::new();
    let mut reports = Vec::new();
    let mut resolutions = Vec::new();
    for (record, exception) in &read_records {
        ensure!(
            *exception.id() == id && *exception.kind() == kind && *exception.subject() == subject,
            "The records given are of more than one Exception"
        );
        if let Some(report) = exception.report() {
            for named in report.evidence() {
                if !evidence.contains(named) {
                    evidence.push(named.clone());
                }
            }
            reports.push((*record).clone());
        }
        if exception.resolution().is_some() {
            resolutions.push(((*record).clone(), exception.clone()));
        }
    }
    evidence
        .sort_by(|a, b| (a.id(), a.key(), a.signed_at().instant()).cmp(&(b.id(), b.key(), b.signed_at().instant())));
    let mut states = Vec::new();
    for named in evidence {
        let mut covering: Vec<&Item> = resolutions
            .iter()
            .filter(|(_, exception)| {
                exception
                    .resolution()
                    .is_some_and(|resolution| resolution.covers().contains(&named))
            })
            .map(|(record, _)| record)
            .collect();
        // The winner first, the overruled after it.
        let mut failed = None;
        covering.sort_by(|a, b| {
            tie_break(b, a).unwrap_or_else(|error| {
                failed = Some(error);
                std::cmp::Ordering::Equal
            })
        });
        if let Some(error) = failed {
            return Err(error.context("Unable to choose between an Exception's resolutions"));
        }
        let mut covering = covering.into_iter().cloned();
        states.push(EvidenceState {
            resolution: covering.next(),
            overruled: covering.collect(),
            superseded: superseded(&named),
            evidence: named,
        });
    }
    Ok(ExceptionState {
        id,
        kind,
        subject,
        evidence: states,
        reports,
        resolutions: resolutions.into_iter().map(|(record, _)| record).collect(),
        outstanding,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::SortKey;
    use crate::testing::{ALICE, BOB, NODE, SC, World, time};

    /// The Root SC's Domain Exceptions Sequence in the examples, `Z-J70-000-00S`.
    const SEQUENCE: BruceId = BruceId::from_literal("Z-J70-000-00S");

    #[test]
    fn the_id_is_the_one_record_types_py_builds() {
        let subject = BruceId::parse_str("10000000000000000ZJ7000000200000000000000000000000CR7").unwrap();
        assert_eq!(
            exception_id(&SEQUENCE, ExceptionKind::Heads, &subject)
                .unwrap()
                .canonical(),
            "90000000000000000ZJ7000000S1NN0LDYBARRHTQ9K2F37R1QSXRLYQKW76Z2JPBLJPFQ790Y72HRP"
        );
        assert!(exception_id(&subject, ExceptionKind::Heads, &subject).is_err());
    }

    fn named(id: &str, key: &str, at: &str) -> Evidence {
        Evidence::builder()
            .with_id(BruceId::from_literal(id))
            .with_key(BruceId::from_literal(key))
            .with_signed_at(time(at))
            .build()
            .unwrap()
    }

    /// A report or resolution of the duplicate of `subject`, admitted.
    fn record(world: &World, author: BruceId, at: &str, content: Content) -> Item {
        let subject = BruceId::from_literal("Z-J70-000-0A0");
        let record = exception_record(
            SC,
            &SEQUENCE,
            author,
            time(at),
            ExceptionKind::DuplicateId,
            subject,
            content,
        );
        world.admit(&record.unwrap(), SortKey::Application)
    }

    fn report(evidence: &[&Evidence]) -> Content {
        Content::Report(
            ExceptionReport::builder()
                .with_evidence(evidence.iter().map(|named| (*named).clone()).collect::<Vec<_>>())
                .with_carried(Vec::<crate::records::Version>::new())
                .with_concerned(Vec::<BruceId>::new())
                .with_referring(Vec::<BruceId>::new())
                .build()
                .unwrap(),
        )
    }

    fn resolution(covers: &[&Evidence], decision: &str) -> Content {
        Content::Resolution(
            ExceptionResolution::builder()
                .with_covers(covers.iter().map(|named| (*named).clone()).collect::<Vec<_>>())
                .with_decision(decision)
                .build()
                .unwrap(),
        )
    }

    #[test]
    fn the_state_is_worked_out_from_every_report_and_resolution() {
        let world = World::new();
        let a = named("Z-J70-000-0A0", "Z-J70-000-008", "2026-12-11T09:00:00Z");
        let b = named("Z-J70-000-0A0", "Z-J70-000-009", "2026-12-11T09:01:00Z");
        let c = named("Z-J70-000-0A0", "Z-J70-000-00F", "2026-12-11T09:02:00Z");
        let nobody = |_: &Evidence| false;

        // Two Nodes' reports, of A and B, then of A and C, are one Exception of A, B and C.
        let first = record(&world, NODE, "2026-12-11T10:00:00Z", report(&[&a, &b]));
        let second = record(&world, NODE, "2026-12-11T10:05:00Z", report(&[&a, &c]));
        let state = state(&[first.clone(), second.clone()], &nobody, false).unwrap();
        assert_eq!(state.evidence.len(), 3);
        assert!(state.open());
        assert_eq!(state.unreported(&[a.clone(), b.clone()]), Vec::<Evidence>::new());

        // Alice covers A and B, Bob later covers A differently, and his counts for A.
        let alice = record(
            &world,
            ALICE,
            "2026-12-11T11:00:00Z",
            resolution(&[&a, &b], "A keeps the ID"),
        );
        let bob = record(
            &world,
            BOB,
            "2026-12-11T11:30:00Z",
            resolution(&[&a], "Nobody keeps it"),
        );
        let records = [first.clone(), second.clone(), alice.clone(), bob.clone()];
        let state = super::state(&records, &nobody, false).unwrap();
        assert!(state.open(), "C is not covered");
        let of = |named: &Evidence| state.evidence.iter().find(|s| s.evidence == *named).unwrap().clone();
        assert_eq!(of(&a).resolution.as_ref(), Some(&bob));
        assert_eq!(of(&a).overruled, vec![alice.clone()]);
        assert_eq!(of(&b).resolution.as_ref(), Some(&alice));

        // The same state whatever order the records came in.
        let reversed: Vec<Item> = records.iter().rev().cloned().collect();
        let again = super::state(&reversed, &nobody, false).unwrap();
        assert_eq!(
            again.evidence.iter().map(|s| s.resolution.clone()).collect::<Vec<_>>(),
            state.evidence.iter().map(|s| s.resolution.clone()).collect::<Vec<_>>()
        );

        // C covered by a Version naming it as a Predecessor closes the Exception.
        let closed = super::state(&records, &|named: &Evidence| *named == c, false).unwrap();
        assert!(!closed.open());

        // A record the Node holds which no report named, as a stray is, keeps it open.
        assert!(
            super::state(&records, &|named: &Evidence| *named == c, true)
                .unwrap()
                .open()
        );
    }
}
