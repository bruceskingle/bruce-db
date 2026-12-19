//! Delegations (domains.md Section 3.4): a Subject's permission for an Actor to write in its name, for a machine while
//! its person is away, or for a person acting for an authority, a Principal which holds no Keys and signs nothing.
//!
//! This module composes a Delegation's record, states the rules a Perimeter applies when it admits one, and when it
//! admits a Key for a Principal, and says whether a Delegation is in force for a write; [`crate::record::Notary`]
//! applies that to a write signed by an Actor, and records the Delegation in its Notarisation.

use std::collections::HashMap;

use anyhow::{Context, bail, ensure};
use bruce_graphql::bruce_id::BruceId;

use crate::index::Index;
use crate::record::{SortKey, read};
use crate::records::{Delegation, Item, Object, Permission, PrincipalType, Record};
use crate::scalars::Time;

/// The Delegations a Node holds, from its Domain's Public SC: for each Subject and Actor, the Version ID of the
/// Delegation's latest Version and the Delegation.
pub trait Delegations {
    fn delegation(&self, subject: &BruceId, actor: &BruceId) -> Option<(BruceId, Delegation)>;
}

/// No Delegations, for a Node which admits only writes signed by their Authors, as at a Founding.
pub struct NoDelegations;

impl Delegations for NoDelegations {
    fn delegation(&self, _subject: &BruceId, _actor: &BruceId) -> Option<(BruceId, Delegation)> {
        None
    }
}

/// Delegations held in memory, by Subject and Actor.
#[derive(Debug, Clone, Default)]
pub struct DelegationMap(pub HashMap<(BruceId, BruceId), (BruceId, Delegation)>);

impl DelegationMap {
    /// The Delegations among the stored records given, the latest signed of each Subject's to each Actor kept, as the
    /// Public SC's Delegations index holds them; other records are passed over.
    pub fn from_records<'a>(records: impl IntoIterator<Item = &'a Item>) -> DelegationMap {
        let mut latest: HashMap<(BruceId, BruceId), (Time, BruceId, Delegation)> = HashMap::new();
        for record in records {
            let Ok(Record::Object(object)) = read::<Record>(record.value().submission()) else {
                continue;
            };
            let Ok(delegation) = serde_json::from_str::<Delegation>(object.payload()) else {
                continue;
            };
            let key = (*delegation.subject(), *delegation.actor());
            let newer = latest
                .get(&key)
                .is_none_or(|(signed_at, _, _)| object.signed_at().instant() > signed_at.instant());
            if newer {
                latest.insert(key, (*object.signed_at(), *object.id(), delegation));
            }
        }
        DelegationMap(
            latest
                .into_iter()
                .map(|(key, (_, version, delegation))| (key, (version, delegation)))
                .collect(),
        )
    }
}

impl Delegations for DelegationMap {
    fn delegation(&self, subject: &BruceId, actor: &BruceId) -> Option<(BruceId, Delegation)> {
        self.0.get(&(*subject, *actor)).cloned()
    }
}

/// A Delegation's Object ID: the Compound ID of its Subject and its Actor, so that a Subject has one to each Actor.
pub fn delegation_id(subject: &BruceId, actor: &BruceId) -> anyhow::Result<BruceId> {
    match (subject.as_base(), actor.as_base()) {
        (Some(subject), Some(actor)) => Ok(BruceId::new_compound(subject, actor)),
        _ => bail!("{subject} and {actor} are not both Base IDs"),
    }
}

/// A Delegation's first Version, by its writer, in the Subject's Delegations in the Public SC at the Actor's ID: the
/// Subject itself, or, for an authority, an Admin of the authority's SC or an Owner.
pub fn delegation_record(
    delegation: &Delegation,
    public_sc: BruceId,
    writer: BruceId,
    signed_at: Time,
) -> anyhow::Result<(Record, SortKey)> {
    let id = delegation_id(delegation.subject(), delegation.actor())?;
    let object = Object::builder()
        .with_id(id)
        .with_object_id(id)
        .with_predecessors(Vec::<BruceId>::new())
        .with_sequence(Index::PrincipalDelegations.sequence(delegation.subject())?)
        .with_security_context(public_sc)
        .with_author(writer)
        .with_signed_at(signed_at)
        .with_content_type("application/json")
        .with_payload(serde_json::to_string(delegation)?)
        .build()
        .context("Unable to make a Delegation's record")?;
    Ok((Record::Object(object), SortKey::Entry(delegation.actor().canonical())))
}

/// What a Perimeter knows, beside the submission, when it admits a Delegation.
#[derive(Debug, Clone, Copy)]
pub struct Admission {
    /// The Subject's PrincipalType.
    pub subject_type: PrincipalType,
    /// Whether the writer holds Admin in the Subject's own SC, as those who govern an authority do.
    pub admin_of_subjects_sc: bool,
    /// Whether the writer is an Owner of the Domain.
    pub owner: bool,
}

/// The rules a Perimeter applies to a Delegation it admits, beside those every public record meets: its Object ID is
/// the Compound ID of its Subject and Actor; it grants no Admin, so that an Actor cannot pass on more than it was
/// given; and its writer is the Subject, or an Owner, or, for an authority, which signs nothing, an Admin of the
/// authority's SC. Gives the Delegation, read.
pub fn check_admission(object: &Object, admission: &Admission) -> anyhow::Result<Delegation> {
    let delegation: Delegation = serde_json::from_str(object.payload()).context("The payload is not a Delegation")?;
    ensure!(
        *object.object_id() == delegation_id(delegation.subject(), delegation.actor())?,
        "A Delegation's Object ID is the Compound ID of its Subject and Actor"
    );
    ensure!(
        !delegation.permissions().contains(&Permission::Admin),
        "A Delegation never grants Admin"
    );
    ensure!(
        delegation.subject() != delegation.actor(),
        "A Principal needs no Delegation to act as itself"
    );
    let writer = object.author();
    let allowed = match admission.subject_type {
        PrincipalType::Authority => admission.admin_of_subjects_sc || admission.owner,
        _ => writer == delegation.subject() || admission.owner,
    };
    ensure!(
        allowed,
        "{writer} may not write {}'s Delegations: {}",
        delegation.subject(),
        match admission.subject_type {
            PrincipalType::Authority => "an authority's are written by an Admin of its SC or an Owner",
            _ => "a Principal's are its own, or an Owner's",
        }
    );
    Ok(delegation)
}

/// The rule a Perimeter applies to a Key it admits: an authority holds none, so that nothing is ever signed by it, only
/// in its name by an Actor holding its Delegation.
pub fn check_key_admission(principal_type: &PrincipalType) -> anyhow::Result<()> {
    ensure!(
        *principal_type != PrincipalType::Authority,
        "An authority holds no Keys: it acts only through Actors holding its Delegations"
    );
    Ok(())
}

/// Whether a Delegation lets its Actor write in its Subject's name in the SC given, at the Node's time `now`: it is not
/// revoked, it grants Write, and it covers the SC. Whether the Subject itself still holds Write there is the
/// Perimeter's authorisation, which follows.
pub fn in_force(delegation: &Delegation, security_context: &BruceId, now: Time) -> anyhow::Result<()> {
    if let Some(revoked) = delegation.revoked() {
        ensure!(
            revoked.instant() > now.instant(),
            "{}'s Delegation to {} was revoked at {revoked}",
            delegation.subject(),
            delegation.actor()
        );
    }
    ensure!(
        delegation.permissions().contains(&Permission::Write),
        "{}'s Delegation to {} does not grant Write",
        delegation.subject(),
        delegation.actor()
    );
    ensure!(
        delegation.security_contexts().is_empty() || delegation.security_contexts().contains(security_context),
        "{}'s Delegation to {} does not cover the SC {security_context}",
        delegation.subject(),
        delegation.actor()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::directory::{self, Verification};
    use crate::record::{Notary, check, submit};
    use crate::records::{Attestation, Claim, DocumentChecked};
    use crate::testing::{ALICE, BOB, DOMAIN, NODE, SC, SEQUENCE, World, time};

    /// AA's treasury, an authority, and the SC of its list of those it authorises to trade with BB.
    const TREASURY: BruceId = BruceId::from_literal("Z-J70-000-00Y");
    const MANDATES: BruceId = BruceId::from_literal("Z-J70-000-00Z");
    const PUBLIC_SC: BruceId = BruceId::from_literal("Z-J70-000-00A");

    fn grant(subject: BruceId, actor: BruceId, permissions: &[Permission], scs: &[BruceId]) -> Delegation {
        Delegation::builder()
            .with_subject(subject)
            .with_actor(actor)
            .with_permissions(permissions.to_vec())
            .with_security_contexts(scs.to_vec())
            .build()
            .unwrap()
    }

    fn object(record: &Record) -> &Object {
        let Record::Object(object) = record else {
            panic!("a Delegation is an Object's Version")
        };
        object
    }

    fn notary<'a>(world: &'a World, delegations: &'a dyn Delegations) -> Notary<'a> {
        Notary {
            principal: NODE,
            domain: DOMAIN,
            signer: &world.node,
            keys: &world.keys,
            delegations,
        }
    }

    /// A record in the treasury's name, naming `actor` beside it, in the SC given.
    fn in_treasurys_name(actor: Option<BruceId>, security_context: BruceId, id: &str) -> Record {
        let id = BruceId::from_literal(id);
        let mut object = Object::builder()
            .with_id(id)
            .with_object_id(id)
            .with_predecessors(Vec::<BruceId>::new())
            .with_sequence(SEQUENCE)
            .with_security_context(security_context)
            .with_author(TREASURY)
            .with_sort_key("Bob")
            .with_signed_at(time("2026-12-18T09:00:00Z"))
            .with_content_type("application/json")
            .with_payload(r#"{"authorised":"Bob"}"#);
        if let Some(actor) = actor {
            object.set_actor(actor);
        }
        Record::Object(object.build().unwrap())
    }

    #[test]
    fn an_authoritys_delegations_are_written_by_those_who_govern_it_and_it_has_no_keys() {
        let at = time("2026-12-18T08:00:00Z");
        let to_alice = grant(TREASURY, ALICE, &[Permission::Write], &[MANDATES]);
        let (record, _) = delegation_record(&to_alice, PUBLIC_SC, BOB, at).unwrap();
        let by_admin = Admission {
            subject_type: PrincipalType::Authority,
            admin_of_subjects_sc: true,
            owner: false,
        };
        assert_eq!(check_admission(object(&record), &by_admin).unwrap(), to_alice);
        let by_another = Admission {
            admin_of_subjects_sc: false,
            ..by_admin
        };
        assert!(check_admission(object(&record), &by_another).is_err());

        // A person's Delegation is their own, not an Admin's of their SC.
        let to_node = grant(ALICE, NODE, &[Permission::Read, Permission::Write], &[]);
        let person = Admission {
            subject_type: PrincipalType::User,
            ..by_admin
        };
        let (by_bob, _) = delegation_record(&to_node, PUBLIC_SC, BOB, at).unwrap();
        assert!(check_admission(object(&by_bob), &person).is_err());
        let (by_alice, _) = delegation_record(&to_node, PUBLIC_SC, ALICE, at).unwrap();
        assert!(check_admission(object(&by_alice), &person).is_ok());

        // Admin is never delegated, and an authority holds no Keys.
        let admin = grant(TREASURY, ALICE, &[Permission::Admin], &[]);
        let (record, _) = delegation_record(&admin, PUBLIC_SC, BOB, at).unwrap();
        assert!(check_admission(object(&record), &by_admin).is_err());
        assert!(check_key_admission(&PrincipalType::Authority).is_err());
        assert!(check_key_admission(&PrincipalType::User).is_ok());
    }

    #[test]
    fn an_actor_writes_in_an_authoritys_name_only_under_its_delegation() {
        let world = World::new();
        let now = time("2026-12-18T09:00:01Z");
        let to_alice = grant(TREASURY, ALICE, &[Permission::Write], &[MANDATES]);
        let (record, sort) = delegation_record(&to_alice, PUBLIC_SC, BOB, time("2026-12-18T08:00:00Z")).unwrap();
        let granted = notary(&world, &NoDelegations)
            .admit(&submit(&record, &world.bob).unwrap(), "principal", &sort, now)
            .unwrap();
        let delegations = DelegationMap::from_records([&granted]);
        assert_eq!(
            delegations.delegation(&TREASURY, &ALICE).map(|(version, _)| version),
            Some(*granted.value().id())
        );

        // Alice signs the treasury's record; the Notarisation says under which Delegation, and it checks.
        let mandate = in_treasurys_name(Some(ALICE), MANDATES, "Z-J70-000-010");
        let signed = submit(&mandate, &world.alice).unwrap();
        let stored = notary(&world, &delegations)
            .admit(&signed, "data", &SortKey::Application, now)
            .unwrap();
        let statement: crate::records::NotaryStatement =
            read(stored.metadata().notarisations()[0].statement()).unwrap();
        assert_eq!(statement.admitted().actor(), Some(&ALICE));
        assert_eq!(statement.admitted().delegation(), Some(granted.value().id()));
        assert_eq!(check(&stored, &world.keys).unwrap(), mandate);

        // Without the Delegation, outside its SCs, after its revocation, or with no Actor named, it is refused.
        assert!(
            notary(&world, &NoDelegations)
                .admit(&signed, "data", &SortKey::Application, now)
                .is_err()
        );
        let elsewhere = in_treasurys_name(Some(ALICE), SC, "Z-J70-000-011");
        assert!(
            notary(&world, &delegations)
                .admit(
                    &submit(&elsewhere, &world.alice).unwrap(),
                    "data",
                    &SortKey::Application,
                    now
                )
                .is_err()
        );
        let mut revoked = to_alice.clone().into_builder();
        revoked.set_revoked(time("2026-12-18T08:30:00Z"));
        let revoked = DelegationMap(
            [((TREASURY, ALICE), (*granted.value().id(), revoked.build().unwrap()))]
                .into_iter()
                .collect(),
        );
        assert!(
            notary(&world, &revoked)
                .admit(&signed, "data", &SortKey::Application, now)
                .is_err()
        );
        let unnamed = in_treasurys_name(None, MANDATES, "Z-J70-000-012");
        assert!(
            notary(&world, &delegations)
                .admit(
                    &submit(&unnamed, &world.alice).unwrap(),
                    "data",
                    &SortKey::Application,
                    now
                )
                .is_err()
        );

        // A reader takes Alice's signature as the treasury's only on the Notarisation's word.
        let mut bare = stored.clone().into_builder();
        let mut metadata = stored.metadata().clone().into_builder();
        metadata.set_notarisations(Vec::<crate::records::Notarisation>::new());
        bare.set_metadata(metadata.build().unwrap());
        assert!(check(&bare.build().unwrap(), &world.keys).is_err());
    }

    #[test]
    fn an_authoritys_attestation_names_who_signed_it() {
        let world = World::new();
        let now = time("2026-12-18T09:00:01Z");
        let to_alice = grant(TREASURY, ALICE, &[Permission::Write], &[MANDATES]);
        let (record, sort) = delegation_record(&to_alice, PUBLIC_SC, BOB, time("2026-12-18T08:00:00Z")).unwrap();
        let granted = notary(&world, &NoDelegations)
            .admit(&submit(&record, &world.bob).unwrap(), "principal", &sort, now)
            .unwrap();
        let delegations = DelegationMap::from_records([&granted]);

        let attestation = Attestation::builder()
            .with_subject(BOB)
            .with_label("FX execution")
            .with_claims([Claim::builder()
                .with_name(directory::claim::AUTHORISED_FOR)
                .with_value("Execute foreign exchange trades with BB")])
            .with_policy(directory::policy::AUTHORISED_FOR_A_PURPOSE)
            .with_documents(Vec::<DocumentChecked>::new())
            .with_attachments(Vec::<crate::records::Attachment>::new())
            .with_basis(Vec::<Item>::new())
            .build()
            .unwrap();
        let (record, sort) = directory::attestation_record(
            BruceId::from_literal("Z-J70-000-013"),
            MANDATES,
            TREASURY,
            time("2026-12-18T09:00:00Z"),
            &attestation,
        )
        .unwrap();
        let Record::Object(object) = record else { unreachable!() };
        let mut object = object.into_builder();
        object.set_actor(ALICE);
        let record = Record::Object(object.build().unwrap());
        let stored = notary(&world, &delegations)
            .admit(&submit(&record, &world.alice).unwrap(), directory::KIND, &sort, now)
            .unwrap();
        let Verification::Checked(verified) =
            directory::verify(&stored, &world.keys, crate::scalars::Date::parse("2026-12-18").unwrap()).unwrap()
        else {
            panic!("AA holds Alice's Key and its Node's")
        };
        assert_eq!((verified.issuer, verified.actor), (TREASURY, Some(ALICE)));
    }
}
