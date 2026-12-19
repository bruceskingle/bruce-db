//! The directory (domains.md Section 3.6): what one Principal, the issuer, says about another or about itself, its
//! subject, as an [`Attestation`] kept in an SC's directory, whose members are its audience.
//!
//! This module holds the IDs an Attestation names, claim names (bruce-id.md Section 6.5), document Policies and the
//! Policies an Attestation cites (domains.md Section 5.1), with their names for people; composes Attestations,
//! revocation lists and Revocations; states the rules a Perimeter applies when it admits them; works out an
//! Attestation's standing from its issuer's revocation list; and verifies an Attestation as anyone who holds it can,
//! against the Keys the verifier already holds, since an Attestation carries none.

use anyhow::{Context, bail, ensure};
use bruce_graphql::bruce_id::BruceId;

use crate::index::Index;
use crate::record::{Keys, SortKey, check, read};
use crate::records::{
    Attestation, CodeSystem, DataSetType, Descriptor, DocumentChecked, Item, Object, Record, Revocation, SequenceType,
};
use crate::scalars::{Date, Time};
use crate::storage::FileStorage;

/// The hash key Kind of every SC's directory and of every revocation list (records.md Section 8).
pub const KIND: &str = "directory";

/// How deep a verifier follows an Attestation's basis, the attestations its issuer's standing rests on, each of which
/// may rest on others: far enough for a professional body's attestation of a solicitor, and no further, so that a
/// record cannot make a verifier work without end.
pub const MAX_BASIS_DEPTH: usize = 4;

/// An ID with its name for people.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Named {
    pub id: BruceId,
    pub name: &'static str,
}

/// The claim names bruce-id.md Section 6.5 assigns, in its order.
pub mod claim {
    use bruce_graphql::bruce_id::BruceId;

    pub const DISPLAY_NAME: BruceId = BruceId::from_literal("1-000-005-000");
    pub const PREFERRED_NAME: BruceId = BruceId::from_literal("1-000-005-001");
    pub const LEGAL_NAME: BruceId = BruceId::from_literal("1-000-005-002");
    pub const GIVEN_NAMES: BruceId = BruceId::from_literal("1-000-005-003");
    pub const SURNAME: BruceId = BruceId::from_literal("1-000-005-004");
    pub const BIRTH_DATE: BruceId = BruceId::from_literal("1-000-005-005");
    pub const PLACE_OF_BIRTH: BruceId = BruceId::from_literal("1-000-005-006");
    pub const AGE_OVER: BruceId = BruceId::from_literal("1-000-005-007");
    pub const NATIONALITY: BruceId = BruceId::from_literal("1-000-005-008");
    pub const SEX: BruceId = BruceId::from_literal("1-000-005-009");
    pub const ADDRESS: BruceId = BruceId::from_literal("1-000-005-00A");
    pub const EMAIL: BruceId = BruceId::from_literal("1-000-005-00B");
    pub const PHONE: BruceId = BruceId::from_literal("1-000-005-00C");
    pub const PHOTOGRAPH: BruceId = BruceId::from_literal("1-000-005-00D");
    pub const DOCUMENT_NUMBER: BruceId = BruceId::from_literal("1-000-005-00F");
    pub const JOB_TITLE: BruceId = BruceId::from_literal("1-000-005-00G");
    pub const EMPLOYER: BruceId = BruceId::from_literal("1-000-005-00H");
    pub const EMPLOYEE_NUMBER: BruceId = BruceId::from_literal("1-000-005-00J");
    pub const AUTHORISED_FOR: BruceId = BruceId::from_literal("1-000-005-00K");
    pub const MEMBER_OF: BruceId = BruceId::from_literal("1-000-005-00L");
    pub const REGISTRATION_NUMBER: BruceId = BruceId::from_literal("1-000-005-00M");
}

/// Every claim name bruce-id.md Section 6.5 assigns, with the name it gives.
pub const CLAIM_NAMES: [Named; 21] = [
    Named {
        id: claim::DISPLAY_NAME,
        name: "displayName",
    },
    Named {
        id: claim::PREFERRED_NAME,
        name: "preferredName",
    },
    Named {
        id: claim::LEGAL_NAME,
        name: "legalName",
    },
    Named {
        id: claim::GIVEN_NAMES,
        name: "givenNames",
    },
    Named {
        id: claim::SURNAME,
        name: "surname",
    },
    Named {
        id: claim::BIRTH_DATE,
        name: "birthDate",
    },
    Named {
        id: claim::PLACE_OF_BIRTH,
        name: "placeOfBirth",
    },
    Named {
        id: claim::AGE_OVER,
        name: "ageOver",
    },
    Named {
        id: claim::NATIONALITY,
        name: "nationality",
    },
    Named {
        id: claim::SEX,
        name: "sex",
    },
    Named {
        id: claim::ADDRESS,
        name: "address",
    },
    Named {
        id: claim::EMAIL,
        name: "email",
    },
    Named {
        id: claim::PHONE,
        name: "phone",
    },
    Named {
        id: claim::PHOTOGRAPH,
        name: "photograph",
    },
    Named {
        id: claim::DOCUMENT_NUMBER,
        name: "documentNumber",
    },
    Named {
        id: claim::JOB_TITLE,
        name: "jobTitle",
    },
    Named {
        id: claim::EMPLOYER,
        name: "employer",
    },
    Named {
        id: claim::EMPLOYEE_NUMBER,
        name: "employeeNumber",
    },
    Named {
        id: claim::AUTHORISED_FOR,
        name: "authorisedFor",
    },
    Named {
        id: claim::MEMBER_OF,
        name: "memberOf",
    },
    Named {
        id: claim::REGISTRATION_NUMBER,
        name: "registrationNumber",
    },
];

/// The document Policies bruce-db publishes (domains.md Section 5.1): kinds of document, whatever the country.
pub mod document {
    use bruce_graphql::bruce_id::BruceId;

    pub const OTHER: BruceId = BruceId::from_literal("1-000-004-000");
    pub const PASSPORT: BruceId = BruceId::from_literal("1-000-004-001");
    pub const DRIVING_LICENCE: BruceId = BruceId::from_literal("1-000-004-002");
    pub const IDENTITY_CARD: BruceId = BruceId::from_literal("1-000-004-003");
    pub const OTHER_GOVERNMENT: BruceId = BruceId::from_literal("1-000-004-004");
    pub const UTILITY_BILL: BruceId = BruceId::from_literal("1-000-004-005");
    pub const BANK_STATEMENT: BruceId = BruceId::from_literal("1-000-004-006");
}

/// Every document Policy bruce-db publishes, with its name.
pub const DOCUMENT_POLICIES: [Named; 7] = [
    Named {
        id: document::OTHER,
        name: "Other document",
    },
    Named {
        id: document::PASSPORT,
        name: "Passport",
    },
    Named {
        id: document::DRIVING_LICENCE,
        name: "Driving licence, government-issued",
    },
    Named {
        id: document::IDENTITY_CARD,
        name: "Identity card, government-issued",
    },
    Named {
        id: document::OTHER_GOVERNMENT,
        name: "Other government-issued document",
    },
    Named {
        id: document::UTILITY_BILL,
        name: "Utility bill",
    },
    Named {
        id: document::BANK_STATEMENT,
        name: "Bank or building society statement",
    },
];

/// The Policies an Attestation cites (domains.md Section 5.1), each a label saying what its issuer did.
pub mod policy {
    use bruce_graphql::bruce_id::BruceId;

    pub const IDENTITY_CHECKED_IN_PERSON: BruceId = BruceId::from_literal("1-000-001-007");
    pub const COPY_OF_A_DOCUMENT: BruceId = BruceId::from_literal("1-000-001-008");
    pub const DOCUMENT_ADDRESSED_TO_THE_SUBJECT: BruceId = BruceId::from_literal("1-000-001-009");
    pub const TELEPHONE_ANSWERED: BruceId = BruceId::from_literal("1-000-001-00A");
    pub const EMAIL_CODE_RETURNED: BruceId = BruceId::from_literal("1-000-001-00B");
    pub const REVOCATION_BEST_EFFORT: BruceId = BruceId::from_literal("1-000-001-00C");
    pub const REVOCATION_MAINTAINED: BruceId = BruceId::from_literal("1-000-001-00D");
    pub const THE_ISSUERS_RECORDS: BruceId = BruceId::from_literal("1-000-001-00F");
    pub const AUTHORISED_FOR_A_PURPOSE: BruceId = BruceId::from_literal("1-000-001-00G");
}

/// Every Policy an Attestation cites, with its name.
pub const ATTESTATION_POLICIES: [Named; 9] = [
    Named {
        id: policy::IDENTITY_CHECKED_IN_PERSON,
        name: "Identity checked in person",
    },
    Named {
        id: policy::COPY_OF_A_DOCUMENT,
        name: "Copy of a document",
    },
    Named {
        id: policy::DOCUMENT_ADDRESSED_TO_THE_SUBJECT,
        name: "Document addressed to the subject",
    },
    Named {
        id: policy::TELEPHONE_ANSWERED,
        name: "Telephone answered",
    },
    Named {
        id: policy::EMAIL_CODE_RETURNED,
        name: "Email code returned",
    },
    Named {
        id: policy::REVOCATION_BEST_EFFORT,
        name: "Revocation, best effort",
    },
    Named {
        id: policy::REVOCATION_MAINTAINED,
        name: "Revocation, maintained",
    },
    Named {
        id: policy::THE_ISSUERS_RECORDS,
        name: "The issuer's records",
    },
    Named {
        id: policy::AUTHORISED_FOR_A_PURPOSE,
        name: "Authorised for a purpose",
    },
];

fn name_in(table: &[Named], id: &BruceId) -> Option<&'static str> {
    table.iter().find(|named| named.id == *id).map(|named| named.name)
}

/// A claim name's name, if bruce-id assigns it.
pub fn claim_name(id: &BruceId) -> Option<&'static str> {
    name_in(&CLAIM_NAMES, id)
}

/// A document Policy's name, if bruce-db publishes it.
pub fn document_name(id: &BruceId) -> Option<&'static str> {
    name_in(&DOCUMENT_POLICIES, id)
}

/// An attestation Policy's name, if bruce-db publishes it.
pub fn policy_name(id: &BruceId) -> Option<&'static str> {
    name_in(&ATTESTATION_POLICIES, id)
}

/// The Sequence ID of an SC's directory, an index (domains.md Section 6).
pub fn directory(security_context: &BruceId) -> anyhow::Result<BruceId> {
    Index::SecurityContextDirectory.sequence(security_context)
}

/// An Attestation's sort key in its directory: its subject, its issuer and the issuer's label, the IDs Canonical, so
/// that a subject's Attestations, and an issuer's about one subject, sort together. A label may not hold `/`, which
/// separates the parts, nor be empty.
pub fn sort_key(subject: &BruceId, issuer: &BruceId, label: &str) -> anyhow::Result<String> {
    ensure!(!label.is_empty(), "An Attestation's label is empty");
    ensure!(!label.contains('/'), "An Attestation's label, {label}, holds a `/`");
    Ok(format!("{}/{}/{label}", subject.canonical(), issuer.canonical()))
}

/// An Attestation's first Version, by its issuer, in the directory of the SC given, as a record to submit and the place
/// to admit it at. Its ID, which is its Object ID, is allocated by the issuer's Node.
pub fn attestation_record(
    id: BruceId,
    security_context: BruceId,
    issuer: BruceId,
    signed_at: Time,
    attestation: &Attestation,
) -> anyhow::Result<(Record, SortKey)> {
    let sort = sort_key(attestation.subject(), &issuer, attestation.label())?;
    let object = Object::builder()
        .with_id(id)
        .with_object_id(id)
        .with_predecessors(Vec::<BruceId>::new())
        .with_sequence(directory(&security_context)?)
        .with_security_context(security_context)
        .with_author(issuer)
        .with_signed_at(signed_at)
        .with_content_type("application/json")
        .with_payload(serde_json::to_string(attestation)?)
        .build()
        .context("Unable to make an Attestation's record")?;
    Ok((Record::Object(object), SortKey::Entry(sort)))
}

/// A later Version of the Attestation held, by its issuer, naming the one held as its Predecessor: what it now says,
/// about the same subject under the same label, or its withdrawal ([`withdrawal`]).
pub fn next_version(
    held: &Item,
    id: BruceId,
    signed_at: Time,
    attestation: &Attestation,
) -> anyhow::Result<(Record, SortKey)> {
    let (object, before) = read_attestation(held)?;
    ensure!(
        attestation.subject() == before.subject() && attestation.label() == before.label(),
        "A later Version of an Attestation keeps its subject and its label"
    );
    let sort = sort_key(attestation.subject(), object.author(), attestation.label())?;
    let next = Object::builder()
        .with_id(id)
        .with_object_id(*object.object_id())
        .with_predecessors(vec![*held.value().id()])
        .with_sequence(*object.sequence())
        .with_security_context(*object.security_context())
        .with_author(*object.author())
        .with_signed_at(signed_at)
        .with_content_type("application/json")
        .with_payload(serde_json::to_string(attestation)?)
        .build()
        .context("Unable to make an Attestation's record")?;
    Ok((Record::Object(next), SortKey::Entry(sort)))
}

/// The issuer's withdrawal of the Attestation held: a later Version saying what it said, marked withdrawn.
pub fn withdrawal(held: &Item, id: BruceId, signed_at: Time) -> anyhow::Result<(Record, SortKey)> {
    let (_, attestation) = read_attestation(held)?;
    let mut withdrawn = attestation.into_builder();
    withdrawn.set_withdrawn(true);
    let withdrawn = withdrawn.build().context("Unable to make a withdrawal")?;
    next_version(held, id, signed_at, &withdrawn)
}

/// A stored Attestation's submission and the Attestation it carries.
pub fn read_attestation(record: &Item) -> anyhow::Result<(Object, Attestation)> {
    let Record::Object(object) = read::<Record>(record.value().submission())? else {
        bail!(
            "{} is not an Object's Version, so not an Attestation",
            record.value().id()
        );
    };
    let attestation = serde_json::from_str(object.payload())
        .with_context(|| format!("{} does not hold an Attestation", record.value().id()))?;
    Ok((object, attestation))
}

/// What a Perimeter knows, beside the submission, when it admits an Attestation (domains.md Section 3.6).
#[derive(Debug, Clone, Copy)]
pub struct Admission<'a> {
    /// The Domain's Public SC.
    pub public_sc: &'a BruceId,
    /// Whether the Author is an Admin of the Public SC or an Owner, who may write a Principal's public records.
    pub admin_of_public_sc: bool,
    /// The Attestation's first Version, if this one is a later Version of it.
    pub first: Option<&'a Object>,
}

/// The rules a Perimeter applies to an Attestation it admits, beside those every record meets: that it is in the
/// directory of its SC, at the sort key its subject, issuer and label give; that every Version is its issuer's; that a
/// subject's public records in the Public SC come only from it, an Admin of the Public SC or an Owner; and that it is
/// well formed: a withdrawal says so, a document of a kind which is described says what it is, one on a revocation list
/// has a Type 0 Object ID and names a list with one, and an attachment's digest is SHA-256's. Gives the Attestation,
/// read. An encrypted SC's payload cannot be read by a Node, so only the record's place and Author are checked there,
/// by [`check_place`].
pub fn check_admission(object: &Object, sort: &SortKey, admission: &Admission) -> anyhow::Result<Attestation> {
    let attestation: Attestation =
        serde_json::from_str(object.payload()).context("The payload is not an Attestation")?;
    let issuer = admission.first.map_or(*object.author(), |first| *first.author());
    check_place(
        object,
        sort,
        attestation.subject(),
        &issuer,
        attestation.label(),
        admission,
    )?;
    ensure!(
        attestation.withdrawn() != Some(&false),
        "An Attestation's `withdrawn` is present only on its withdrawal, and true"
    );
    for checked in attestation.documents() {
        check_document(checked)?;
    }
    if let Some(status) = attestation.status() {
        revocation_id(status.list(), object.object_id())?;
    }
    for attachment in attestation.attachments() {
        ensure!(
            attachment.sha256().as_slice().len() == 32,
            "The attachment {}'s digest is not SHA-256's",
            attachment.blob()
        );
    }
    Ok(attestation)
}

/// The rules [`check_admission`] applies to an Attestation's place and Author, which are in the clear in every SC, so
/// that a Perimeter applies them in an encrypted SC too: the subject, the issuer and the label, read from its sort key.
pub fn check_place(
    object: &Object,
    sort: &SortKey,
    subject: &BruceId,
    issuer: &BruceId,
    label: &str,
    admission: &Admission,
) -> anyhow::Result<()> {
    let security_context = object.security_context();
    ensure!(
        *object.sequence() == directory(security_context)?,
        "An Attestation is in its SC's directory, not in {}",
        object.sequence()
    );
    ensure!(
        *sort == SortKey::Entry(sort_key(subject, issuer, label)?),
        "An Attestation's sort key is its subject's, its issuer's and its label"
    );
    if let Some(first) = admission.first {
        ensure!(
            object.author() == first.author(),
            "Only an Attestation's issuer, {}, writes its Versions, not {}",
            first.author(),
            object.author()
        );
    }
    if security_context == admission.public_sc {
        ensure!(
            subject == object.author() || admission.admin_of_public_sc,
            "In the Public SC, an Attestation about {subject} is written only by it, an Admin or an Owner"
        );
    }
    Ok(())
}

/// That a document checked is described where its kind needs it.
fn check_document(checked: &DocumentChecked) -> anyhow::Result<()> {
    let described = checked.description().is_some_and(|text| !text.trim().is_empty());
    ensure!(
        described || (*checked.policy() != document::OTHER && *checked.policy() != document::OTHER_GOVERNMENT),
        "A document of the kind {} says what it is",
        document_name(checked.policy()).unwrap_or("described")
    );
    Ok(())
}

/// A Revocation's ID: the Compound ID of the revocation list and the Attestation's Object ID, both Type 0 IDs, so that
/// a verifier holding the Attestation finds its Revocation by the two IDs alone, and there is one per Attestation.
pub fn revocation_id(list: &BruceId, attestation: &BruceId) -> anyhow::Result<BruceId> {
    match (list.as_base(), attestation.as_base()) {
        (Some(list), Some(attestation)) => Ok(BruceId::new_compound(list, attestation)),
        (None, _) => bail!("A revocation list's ID, {list}, is a Type 0 ID"),
        (_, None) => bail!("An Attestation on a revocation list has a Type 0 Object ID, not {attestation}"),
    }
}

/// A revocation list's Descriptor, its first record, by its issuer: an Application Sequence of the Kind `directory` in
/// one of the issuer's SCs, whose ID, a Type 0 ID, each Attestation it may revoke names in its status.
pub fn revocation_list(
    list: BruceId,
    security_context: BruceId,
    issuer: BruceId,
    signed_at: Time,
) -> anyhow::Result<(Record, SortKey)> {
    ensure!(
        list.as_base().is_some(),
        "A revocation list's ID, {list}, is a Type 0 ID"
    );
    let descriptor = Descriptor::builder()
        .with_security_context(security_context)
        .with_sequence_type(SequenceType::Application)
        .with_data_set_type(DataSetType::List)
        .build()
        .context("Unable to make a revocation list's Descriptor")?;
    let object = Object::builder()
        .with_id(list)
        .with_object_id(list)
        .with_predecessors(Vec::<BruceId>::new())
        .with_sequence(list)
        .with_security_context(security_context)
        .with_author(issuer)
        .with_signed_at(signed_at)
        .with_content_type("application/json")
        .with_payload(serde_json::to_string(&descriptor)?)
        .build()
        .context("Unable to make a revocation list's Descriptor")?;
    Ok((Record::Object(object), SortKey::Entry("-".to_string())))
}

/// A Revocation, by the list's issuer, of the Attestation whose Object ID is given: an Object whose ID is
/// [`revocation_id`]'s, in the list, at the Attestation's Object ID.
pub fn revocation_record(
    list: &BruceId,
    attestation: &BruceId,
    security_context: BruceId,
    issuer: BruceId,
    signed_at: Time,
    reason: Option<&str>,
) -> anyhow::Result<(Record, SortKey)> {
    let id = revocation_id(list, attestation)?;
    let mut revocation = Revocation::builder().with_list(*list).with_attestation(*attestation);
    if let Some(reason) = reason {
        revocation.set_reason(reason);
    }
    let revocation = revocation.build().context("Unable to make a Revocation")?;
    let object = Object::builder()
        .with_id(id)
        .with_object_id(id)
        .with_predecessors(Vec::<BruceId>::new())
        .with_sequence(*list)
        .with_security_context(security_context)
        .with_author(issuer)
        .with_signed_at(signed_at)
        .with_content_type("application/json")
        .with_payload(serde_json::to_string(&revocation)?)
        .build()
        .context("Unable to make a Revocation's record")?;
    Ok((Record::Object(object), SortKey::Entry(attestation.canonical())))
}

/// The rules a Perimeter applies to a Revocation it admits: it is a first Version, its ID is the Compound ID of the
/// list and the Attestation it names, it is in that list at the Attestation's Object ID, and it is written by the
/// list's owner, the Author of its Descriptor.
pub fn check_revocation(object: &Object, sort: &SortKey, list_owner: &BruceId) -> anyhow::Result<Revocation> {
    let revocation: Revocation = serde_json::from_str(object.payload()).context("The payload is not a Revocation")?;
    let id = revocation_id(revocation.list(), revocation.attestation())?;
    ensure!(
        *object.id() == id && *object.object_id() == id,
        "A Revocation's ID is the Compound ID of its list and the Attestation it names"
    );
    ensure!(
        object.sequence() == revocation.list(),
        "A Revocation is in the list it names"
    );
    ensure!(
        *sort == SortKey::Entry(revocation.attestation().canonical()),
        "A Revocation's sort key is the Object ID of the Attestation it names"
    );
    ensure!(
        object.author() == list_owner,
        "Only the list's owner, {list_owner}, revokes, not {}",
        object.author()
    );
    Ok(revocation)
}

/// What a verifier may conclude of an Attestation from its issuer's revocation list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// It names no list: it is good as signed, until any date it gives, and its issuer promises nothing more.
    NoList,
    /// Its issuer revoked it.
    Revoked { reason: Option<String> },
    /// Not on a list its issuer maintains: to be taken as good.
    Good,
    /// Not on a list its issuer keeps only best effort: it may nonetheless no longer be good.
    NotListed,
    /// Not on a list whose Policy this code does not know, so nothing follows from its absence.
    UnknownPolicy(BruceId),
}

/// An Attestation's standing, given its Object ID and the Revocation of it, if its list holds one.
pub fn standing(attestation: &Attestation, object_id: &BruceId, revocation: Option<&Revocation>) -> Standing {
    let Some(status) = attestation.status() else {
        return Standing::NoList;
    };
    if let Some(revocation) =
        revocation.filter(|revocation| revocation.list() == status.list() && revocation.attestation() == object_id)
    {
        return Standing::Revoked {
            reason: revocation.reason().cloned(),
        };
    }
    match *status.policy() {
        policy::REVOCATION_MAINTAINED => Standing::Good,
        policy::REVOCATION_BEST_EFFORT => Standing::NotListed,
        other => Standing::UnknownPolicy(other),
    }
}

/// The Revocation of the Attestation whose Object ID is given, if the store holds the list and it is there.
pub fn revocation(storage: &FileStorage, list: &BruceId, attestation: &BruceId) -> anyhow::Result<Option<Revocation>> {
    for record in storage.get_version(&revocation_id(list, attestation)?)? {
        let Record::Object(object) = read::<Record>(record.value().submission())? else {
            continue;
        };
        if let Ok(revocation) = serde_json::from_str::<Revocation>(object.payload())
            && revocation.list() == list
            && revocation.attestation() == attestation
        {
            return Ok(Some(revocation));
        }
    }
    Ok(None)
}

/// A page of the Attestations about a subject in an SC's directory, from every issuer, in the order of their issuers
/// and labels, after the cursor given, and the cursor for the next page if there may be more.
pub fn about(
    storage: &FileStorage,
    security_context: &BruceId,
    subject: &BruceId,
    after: Option<&str>,
    limit: usize,
) -> anyhow::Result<(Vec<Item>, Option<String>)> {
    let hash_key = crate::record::hash_key(storage.domain(), KIND, &directory(security_context)?);
    let start = format!("{}/", subject.canonical());
    let end = format!("{}0", subject.canonical());
    storage.query_page(&hash_key, start.as_str()..end.as_str(), after, limit)
}

/// What a verifier found of an Attestation (domains.md Section 3.6).
#[derive(Debug, Clone)]
pub enum Verification {
    /// Its signature and Notarisations check against Keys the verifier holds.
    Checked(Box<Verified>),
    /// It cannot be checked, since the verifier does not hold every Key which signed it or one of its Notarisations,
    /// as when its Domain has no Peering with the issuer's: nothing follows from it, good or bad.
    Unknown {
        /// Its Author, as the record says, which is not shown to be so.
        issuer: BruceId,
        /// The Keys, by ID, which the verifier does not hold.
        keys: Vec<BruceId>,
    },
}

/// An Attestation whose signature and Notarisations check against Keys the verifier holds.
#[derive(Debug, Clone)]
pub struct Verified {
    pub record: Item,
    pub attestation: Attestation,
    /// Its issuer, its Author.
    pub issuer: BruceId,
    /// Who signed it in its issuer's name, where its issuer is an authority, or another Principal which delegated it,
    /// as the Notarisation which admitted it under the Delegation says.
    pub actor: Option<BruceId>,
    /// When its issuer made it.
    pub signed_at: Time,
    /// Whether the date after which its issuer says it is not to be relied on has passed.
    pub lapsed: bool,
    /// The positions, among its documents checked, of those whose validity had ended by the verifier's date.
    pub expired_documents: Vec<usize>,
    /// Whether this Version is its issuer's withdrawal.
    pub withdrawn: bool,
    /// Its basis, each verified in the same way.
    pub basis: Vec<Verification>,
}

/// Verifies an Attestation as anyone who holds it can: its signature and Notarisations, and its basis, each against the
/// Keys the verifier already holds, on the verifier's date. An Attestation carries no Keys, since a Key which came with
/// the record would vouch only for itself; one signed by a Key the verifier does not hold is [`Verification::Unknown`],
/// and one which does not check is an error. What it says, its standing on its issuer's list and whether the verifier
/// accepts its issuer are the verifier's to weigh; this says only what the record shows.
pub fn verify(record: &Item, keys: &dyn Keys, today: Date) -> anyhow::Result<Verification> {
    verify_at_depth(record, keys, today, 0)
}

fn verify_at_depth(record: &Item, keys: &dyn Keys, today: Date, depth: usize) -> anyhow::Result<Verification> {
    ensure!(
        depth <= MAX_BASIS_DEPTH,
        "An Attestation's basis is deeper than {MAX_BASIS_DEPTH}"
    );
    let (object, attestation) = read_attestation(record)?;
    let unknown: Vec<BruceId> = std::iter::once(record.value().signature().key())
        .chain(
            record
                .metadata()
                .notarisations()
                .iter()
                .map(|notarisation| notarisation.signature().key()),
        )
        .filter(|key| keys.key(key).is_none())
        .copied()
        .collect();
    if !unknown.is_empty() {
        return Ok(Verification::Unknown {
            issuer: *object.author(),
            keys: unknown,
        });
    }
    let submission = check(record, keys).context("The Attestation does not check")?;
    let actor = crate::record::actor(&submission).filter(|actor| {
        keys.key(record.value().signature().key())
            .is_some_and(|key| key.principal() == actor)
            && actor != object.author()
    });
    let mut basis = Vec::new();
    for (position, item) in attestation.basis().iter().enumerate() {
        basis.push(
            verify_at_depth(item, keys, today, depth + 1)
                .with_context(|| format!("The Attestation's basis {position} does not verify"))?,
        );
    }
    let date = today.date();
    let expired_documents = attestation
        .documents()
        .iter()
        .enumerate()
        .filter(|(_, checked)| checked.valid_until().is_some_and(|until| until.date() < date))
        .map(|(position, _)| position)
        .collect();
    Ok(Verification::Checked(Box::new(Verified {
        record: record.clone(),
        issuer: *object.author(),
        actor,
        signed_at: *object.signed_at(),
        lapsed: attestation.not_valid_after().is_some_and(|after| after.date() < date),
        expired_documents,
        withdrawn: attestation.withdrawn() == Some(&true),
        basis,
        attestation,
    })))
}

/// A code as people read it: its system and value.
fn code_text(system: &CodeSystem, value: &str) -> String {
    let system = match system {
        CodeSystem::Iso31661Alpha2 => "ISO 3166-1 alpha-2",
        CodeSystem::Iso31661Alpha3 => "ISO 3166-1 alpha-3",
        CodeSystem::Iso31662 => "ISO 3166-2",
        CodeSystem::Icao9303 => "ICAO 9303",
    };
    format!("{value} ({system})")
}

/// An ID as people read it: its name, where this code knows one, and its Short form.
fn id_text(id: &BruceId, name: Option<&str>) -> String {
    let short = id.short().unwrap_or_else(|| id.canonical());
    match name {
        Some(name) => format!("{name} ({short})"),
        None => short,
    }
}

/// An Attestation, as name and value pairs for people: its subject, label and Policy, each claim by its name, each
/// document checked, its attachments, and its dates, status and withdrawal.
pub fn describe(attestation: &Attestation) -> Vec<(String, String)> {
    let mut fields = vec![
        ("Subject".to_string(), id_text(attestation.subject(), None)),
        ("Label".to_string(), attestation.label().clone()),
    ];
    if let Some(cited) = attestation.policy() {
        fields.push(("Policy".to_string(), id_text(cited, policy_name(cited))));
    }
    for claim in attestation.claims() {
        let name = claim_name(claim.name()).map_or_else(|| id_text(claim.name(), None), str::to_string);
        let value = match claim.system() {
            Some(system) => code_text(system, claim.value()),
            None => claim.value().clone(),
        };
        fields.push((name, value));
    }
    for checked in attestation.documents() {
        let mut parts = vec![id_text(checked.policy(), document_name(checked.policy()))];
        if let Some(code) = checked.jurisdiction() {
            parts.push(code_text(code.system(), code.value()));
        }
        if let Some(authority) = checked.authority() {
            parts.push(authority.clone());
        }
        match (checked.valid_from(), checked.valid_until()) {
            (Some(from), Some(until)) => parts.push(format!("valid {from} to {until}")),
            (Some(from), None) => parts.push(format!("valid from {from}")),
            (None, Some(until)) => parts.push(format!("valid until {until}")),
            (None, None) => {}
        }
        if let Some(description) = checked.description() {
            parts.push(description.clone());
        }
        fields.push(("Document checked".to_string(), parts.join(", ")));
    }
    for attachment in attestation.attachments() {
        let description = attachment.description().cloned().unwrap_or_default();
        fields.push((
            "Attachment".to_string(),
            format!(
                "{} {}, {description}",
                id_text(attachment.blob(), None),
                attachment.content_type()
            ),
        ));
    }
    if !attestation.basis().is_empty() {
        fields.push(("Basis".to_string(), format!("{} records", attestation.basis().len())));
    }
    if let Some(after) = attestation.not_valid_after() {
        fields.push(("Not valid after".to_string(), after.to_string()));
    }
    if let Some(status) = attestation.status() {
        fields.push((
            "Status".to_string(),
            format!(
                "{}, on the list {}",
                id_text(status.policy(), policy_name(status.policy())),
                id_text(status.list(), None)
            ),
        ));
    }
    if attestation.withdrawn() == Some(&true) {
        fields.push(("Withdrawn".to_string(), "by its issuer".to_string()));
    }
    fields
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use bruce_graphql::bruce_id::BaseId;

    use crate::record::{Ed25519Signer, KeyMap, Notary, SUITE_1, Signer, submit};
    use crate::records::{Claim, Code, Key, KeyStatus, KeyUse, Status};
    use crate::scalars::SignedText;
    use crate::testing::{ALICE, BOB, DOMAIN, NODE, TestDir, World, time};

    /// The solicitors' Domain, SS: the solicitor, a professional body which registers them, and SS's Trusted Node.
    const SS: BruceId = BruceId::from_literal("Z-K00-000-000");
    const SOLICITOR: BruceId = BruceId::from_literal("Z-K00-000-001");
    const SS_NODE: BruceId = BruceId::from_literal("Z-K00-000-002");
    const BODY: BruceId = BruceId::from_literal("Z-K00-000-004");
    const REGISTER_SC: BruceId = BruceId::from_literal("Z-K00-000-005");
    const LIST: BruceId = BruceId::from_literal("Z-K00-000-006");
    /// AA's Public SC, and the SC Alice made for one attestation.
    const PUBLIC_SC: BruceId = BruceId::from_literal("Z-J70-000-003");
    const ALICE_SC: BruceId = BruceId::from_literal("Z-J70-000-00T");

    /// SS's Principals and their Keys, which a verifier holds only under a Peering with SS.
    struct Solicitors {
        solicitor: Ed25519Signer,
        body: Ed25519Signer,
        node: Ed25519Signer,
        keys: KeyMap,
    }

    fn key(signer: &Ed25519Signer, principal: BruceId) -> Key {
        Key::builder()
            .with_id(*signer.key())
            .with_principal(principal)
            .with_cipher_suite(SUITE_1)
            .with_use(KeyUse::Signing)
            .with_recovery(false)
            .with_public_key(signer.public_key())
            .with_status(KeyStatus::Current)
            .build()
            .unwrap()
    }

    impl Solicitors {
        fn new() -> Solicitors {
            let solicitor = Ed25519Signer::generate(BruceId::from_literal("Z-K00-000-008")).unwrap();
            let body = Ed25519Signer::generate(BruceId::from_literal("Z-K00-000-009")).unwrap();
            let node = Ed25519Signer::generate(BruceId::from_literal("Z-K00-000-00F")).unwrap();
            let mut keys = HashMap::new();
            for (signer, principal) in [(&solicitor, SOLICITOR), (&body, BODY), (&node, SS_NODE)] {
                keys.insert(*signer.key(), key(signer, principal));
            }
            Solicitors {
                solicitor,
                body,
                node,
                keys: KeyMap(keys),
            }
        }

        fn notary(&self) -> Notary<'_> {
            Notary {
                principal: SS_NODE,
                domain: SS,
                signer: &self.node,
                keys: &self.keys,
                delegations: &crate::delegation::NoDelegations,
            }
        }

        /// The professional body's register entry for the solicitor, in SS.
        fn registration(&self) -> Item {
            let attestation = Attestation::builder()
                .with_subject(SOLICITOR)
                .with_label("register")
                .with_claims([
                    Claim::builder()
                        .with_name(claim::MEMBER_OF)
                        .with_value("The Example Law Society"),
                    Claim::builder()
                        .with_name(claim::REGISTRATION_NUMBER)
                        .with_value("123456"),
                ])
                .with_policy(policy::THE_ISSUERS_RECORDS)
                .with_documents(Vec::<DocumentChecked>::new())
                .with_attachments(Vec::<crate::records::Attachment>::new())
                .with_basis(Vec::<Item>::new())
                .build()
                .unwrap();
            let id = BruceId::from_literal("Z-K00-000-00G");
            let (record, sort) =
                attestation_record(id, REGISTER_SC, BODY, time("2026-12-02T09:00:00Z"), &attestation).unwrap();
            self.notary()
                .admit(
                    &submit(&record, &self.body).unwrap(),
                    KIND,
                    &sort,
                    time("2026-12-02T09:00:00Z"),
                )
                .unwrap()
        }
    }

    /// The solicitor's statement that Alice is over 18, from her passport and driving licence, on a list kept best
    /// effort, resting on the body's registration of the solicitor.
    fn over_18(ss: &Solicitors) -> Attestation {
        let passport = DocumentChecked::builder()
            .with_policy(document::PASSPORT)
            .with_jurisdiction(Code::builder().with_system(CodeSystem::Icao9303).with_value("GBR"))
            .with_authority("HMPO")
            .with_valid_from(Date::parse("2022-03-01").unwrap())
            .with_valid_until(Date::parse("2032-03-01").unwrap());
        let licence = DocumentChecked::builder()
            .with_policy(document::DRIVING_LICENCE)
            .with_jurisdiction(Code::builder().with_system(CodeSystem::Iso31661Alpha2).with_value("GB"))
            .with_authority("DVLA")
            .with_valid_from(Date::parse("2017-06-15").unwrap())
            .with_valid_until(Date::parse("2027-06-14").unwrap());
        Attestation::builder()
            .with_subject(ALICE)
            .with_label("identity check, over 18")
            .with_claims([Claim::builder().with_name(claim::AGE_OVER).with_value("18")])
            .with_policy(policy::IDENTITY_CHECKED_IN_PERSON)
            .with_documents([passport, licence])
            .with_attachments(Vec::<crate::records::Attachment>::new())
            .with_basis([ss.registration()])
            .with_status(
                Status::builder()
                    .with_list(LIST)
                    .with_policy(policy::REVOCATION_BEST_EFFORT),
            )
            .build()
            .unwrap()
    }

    /// AA's Trusted Node, admitting a record by a Principal of AA or the solicitor, a Foreign Member of Alice's SC.
    fn admit_in_aa(world: &World, ss: &Solicitors, record: &Record, sort: &SortKey, signer: &dyn Signer) -> Item {
        let mut keys = world.keys.0.clone();
        keys.extend(ss.keys.0.clone());
        let keys = KeyMap(keys);
        Notary {
            principal: NODE,
            domain: DOMAIN,
            signer: &world.node,
            keys: &keys,
            delegations: &crate::delegation::NoDelegations,
        }
        .admit(
            &submit(record, signer).unwrap(),
            KIND,
            sort,
            time("2026-12-18T10:00:00Z"),
        )
        .unwrap()
    }

    fn object(record: &Record) -> &Object {
        let Record::Object(object) = record else {
            panic!("an Attestation is an Object's Version")
        };
        object
    }

    #[test]
    fn every_name_is_known_once_and_a_label_holds_no_slash() {
        for table in [&CLAIM_NAMES[..], &DOCUMENT_POLICIES[..], &ATTESTATION_POLICIES[..]] {
            let ids: std::collections::HashSet<BruceId> = table.iter().map(|named| named.id).collect();
            assert_eq!(ids.len(), table.len());
        }
        assert_eq!(claim_name(&claim::AGE_OVER), Some("ageOver"));
        assert_eq!(document_name(&document::PASSPORT), Some("Passport"));
        assert_eq!(
            policy_name(&policy::REVOCATION_MAINTAINED),
            Some("Revocation, maintained")
        );
        assert!(sort_key(&ALICE, &BOB, "a/b").is_err());
        assert!(sort_key(&ALICE, &BOB, "").is_err());
        assert!(sort_key(&ALICE, &BOB, "friends").unwrap().ends_with("/friends"));
    }

    #[test]
    fn a_perimeter_admits_an_attestation_only_from_its_issuer_and_well_formed() {
        let ss = Solicitors::new();
        let attestation = over_18(&ss);
        let id = BruceId::from_literal("Z-K00-010-000");
        let (record, sort) =
            attestation_record(id, ALICE_SC, SOLICITOR, time("2026-12-18T09:00:00Z"), &attestation).unwrap();
        let admission = Admission {
            public_sc: &PUBLIC_SC,
            admin_of_public_sc: false,
            first: None,
        };
        assert_eq!(
            check_admission(object(&record), &sort, &admission).unwrap(),
            attestation
        );
        let elsewhere = SortKey::Entry(sort_key(&ALICE, &BOB, "identity check, over 18").unwrap());
        assert!(
            check_admission(object(&record), &elsewhere, &admission).is_err(),
            "its place says who issued it"
        );

        // A later Version by anyone but the issuer is refused, even by its subject.
        let mut by_alice = object(&record).clone().into_builder();
        by_alice.set_author(ALICE);
        let by_alice = by_alice.build().unwrap();
        let later = Admission {
            first: Some(object(&record)),
            ..admission
        };
        assert!(check_admission(&by_alice, &sort, &later).is_err());
        assert!(check_admission(object(&record), &sort, &later).is_ok());

        // In the Public SC a Principal's DirectoryInfo is its own, or an Admin's.
        let name = Attestation::builder()
            .with_subject(ALICE)
            .with_label("public")
            .with_claims([Claim::builder().with_name(claim::DISPLAY_NAME).with_value("Alice")])
            .with_documents(Vec::<DocumentChecked>::new())
            .with_attachments(Vec::<crate::records::Attachment>::new())
            .with_basis(Vec::<Item>::new())
            .build()
            .unwrap();
        let at = time("2026-12-18T09:00:00Z");
        let (own, own_sort) = attestation_record(id, PUBLIC_SC, ALICE, at, &name).unwrap();
        assert!(check_admission(object(&own), &own_sort, &admission).is_ok());
        let (bobs, bobs_sort) = attestation_record(id, PUBLIC_SC, BOB, at, &name).unwrap();
        assert!(check_admission(object(&bobs), &bobs_sort, &admission).is_err());
        let as_admin = Admission {
            admin_of_public_sc: true,
            ..admission
        };
        assert!(check_admission(object(&bobs), &bobs_sort, &as_admin).is_ok());

        // An undescribed document of a kind which must be described, and a withdrawal which says false, are refused.
        let mut undescribed = attestation.clone().into_builder();
        undescribed.set_documents([DocumentChecked::builder().with_policy(document::OTHER)]);
        let undescribed = undescribed.build().unwrap();
        let (record, sort) = attestation_record(id, ALICE_SC, SOLICITOR, at, &undescribed).unwrap();
        assert!(check_admission(object(&record), &sort, &admission).is_err());
        let mut not_withdrawn = attestation.clone().into_builder();
        not_withdrawn.set_withdrawn(false);
        let (record, sort) = attestation_record(id, ALICE_SC, SOLICITOR, at, &not_withdrawn.build().unwrap()).unwrap();
        assert!(check_admission(object(&record), &sort, &admission).is_err());

        // One on a revocation list has a Type 0 Object ID, which the list's Revocation of it is named from.
        let compound = BruceId::new_compound(ALICE.as_base().unwrap(), BOB.as_base().unwrap());
        let (record, sort) = attestation_record(compound, ALICE_SC, SOLICITOR, at, &attestation).unwrap();
        assert!(check_admission(object(&record), &sort, &admission).is_err());
    }

    /// The Keys of AA's Domain, and, under a Peering with SS, SS's too.
    fn peered(world: &World, ss: &Solicitors) -> KeyMap {
        let mut keys = world.keys.0.clone();
        keys.extend(ss.keys.0.clone());
        KeyMap(keys)
    }

    fn checked(verification: Verification) -> Verified {
        match verification {
            Verification::Checked(verified) => *verified,
            Verification::Unknown { keys, .. } => panic!("the verifier does not hold {keys:?}"),
        }
    }

    #[test]
    fn a_verifier_checks_an_attestation_only_with_keys_it_holds() {
        let world = World::new();
        let ss = Solicitors::new();
        let attestation = over_18(&ss);
        let (record, sort) = attestation_record(
            BruceId::from_literal("Z-K00-010-000"),
            ALICE_SC,
            SOLICITOR,
            time("2026-12-18T09:00:00Z"),
            &attestation,
        )
        .unwrap();
        let held = admit_in_aa(&world, &ss, &record, &sort, &ss.solicitor);
        let today = Date::parse("2026-12-18").unwrap();

        // A shop in a Domain peered with AA alone holds AA's Keys, not SS's, so it cannot check it, and says so.
        match verify(&held, &world.keys, today).unwrap() {
            Verification::Unknown { issuer, keys } => {
                assert_eq!(issuer, SOLICITOR);
                assert_eq!(
                    keys,
                    vec![*ss.solicitor.key()],
                    "AA's Notarisation is by a Key it holds"
                );
            }
            Verification::Checked(_) => panic!("SS's Keys are not the shop's"),
        }

        // Peered with SS too, it checks the Attestation and its basis, the body's registration of the solicitor.
        let keys = peered(&world, &ss);
        let verified = checked(verify(&held, &keys, today).unwrap());
        assert_eq!(verified.issuer, SOLICITOR);
        assert!(!verified.lapsed && !verified.withdrawn);
        assert!(verified.expired_documents.is_empty());
        let [Verification::Checked(basis)] = &verified.basis[..] else {
            panic!("the basis is one record, which checks")
        };
        assert_eq!(basis.issuer, BODY);
        assert_eq!(*basis.attestation.subject(), SOLICITOR);

        // After the driving licence's end, the record shows it; the passport is still in date.
        let later = checked(verify(&held, &keys, Date::parse("2028-01-01").unwrap()).unwrap());
        assert_eq!(later.expired_documents, vec![1]);

        // A record changed after it was signed does not check, though the verifier holds every Key.
        let mut forged = held.clone().into_builder();
        let mut value = held.value().clone().into_builder();
        value.set_submission(
            SignedText::parse(&held.value().submission().as_str().replace("\\\"18\\\"", "\\\"21\\\"")).unwrap(),
        );
        forged.set_value(value.build().unwrap());
        assert!(verify(&forged.build().unwrap(), &keys, today).is_err());

        // The issuer's withdrawal is a later Version which says so.
        let (record, sort) = withdrawal(
            &held,
            BruceId::from_literal("Z-K00-010-002"),
            time("2026-12-18T09:30:00Z"),
        )
        .unwrap();
        let withdrawn = admit_in_aa(&world, &ss, &record, &sort, &ss.solicitor);
        assert_eq!(withdrawn.value().object_id(), held.value().object_id());
        assert!(checked(verify(&withdrawn, &keys, today).unwrap()).withdrawn);
    }

    #[test]
    fn a_revocation_list_says_what_its_policy_promises() {
        let ss = Solicitors::new();
        let root = TestDir::new("revocations");
        let storage = FileStorage::open(root.path(), &SS).unwrap();
        let at = time("2026-12-18T09:00:00Z");
        let (descriptor, sort) = revocation_list(LIST, REGISTER_SC, SOLICITOR, at).unwrap();
        let admit = |record: &Record, sort: &SortKey| {
            ss.notary()
                .admit(&submit(record, &ss.solicitor).unwrap(), KIND, sort, at)
                .unwrap()
        };
        storage.put(&admit(&descriptor, &sort), None).unwrap();

        let revoked = BruceId::from_literal("Z-K00-010-000");
        let kept = BruceId::from_literal("Z-K00-010-001");
        let (record, sort) =
            revocation_record(&LIST, &revoked, REGISTER_SC, SOLICITOR, at, Some("Issued in error")).unwrap();
        assert_eq!(
            check_revocation(object(&record), &sort, &SOLICITOR)
                .unwrap()
                .attestation(),
            &revoked
        );
        assert_eq!(*object(&record).id(), revocation_id(&LIST, &revoked).unwrap());
        assert!(
            check_revocation(object(&record), &sort, &BODY).is_err(),
            "only the list's owner revokes"
        );
        let elsewhere = SortKey::Entry(kept.canonical());
        assert!(check_revocation(object(&record), &elsewhere, &SOLICITOR).is_err());
        storage.put(&admit(&record, &sort), None).unwrap();

        let best_effort = over_18(&ss);
        let found = revocation(&storage, &LIST, &revoked).unwrap();
        assert_eq!(
            standing(&best_effort, &revoked, found.as_ref()),
            Standing::Revoked {
                reason: Some("Issued in error".to_string())
            }
        );
        assert_eq!(
            standing(&best_effort, &kept, found.as_ref()),
            Standing::NotListed,
            "a Revocation of another Attestation is not this one's"
        );
        assert_eq!(revocation(&storage, &LIST, &kept).unwrap(), None);
        assert_eq!(standing(&best_effort, &kept, None), Standing::NotListed);
        let mut maintained = best_effort.clone().into_builder();
        maintained.set_status(
            Status::builder()
                .with_list(LIST)
                .with_policy(policy::REVOCATION_MAINTAINED),
        );
        assert_eq!(standing(&maintained.build().unwrap(), &kept, None), Standing::Good);
        let mut no_list = best_effort.into_builder();
        no_list.clear_status();
        assert_eq!(standing(&no_list.build().unwrap(), &kept, None), Standing::NoList);
    }

    #[test]
    fn a_subjects_attestations_are_read_a_page_at_a_time() {
        let world = World::new();
        let ss = Solicitors::new();
        let root = TestDir::new("directory");
        let storage = FileStorage::open(root.path(), &DOMAIN).unwrap();
        for (n, label) in ["a", "b", "c"].iter().enumerate() {
            let mut attestation = over_18(&ss).into_builder();
            attestation.set_label(*label);
            let (record, sort) = attestation_record(
                BruceId::new_allocated(SS.as_base().unwrap(), BaseId::from_u128(n as u128 + 1)),
                ALICE_SC,
                SOLICITOR,
                time("2026-12-18T09:00:00Z"),
                &attestation.build().unwrap(),
            )
            .unwrap();
            storage
                .put(&admit_in_aa(&world, &ss, &record, &sort, &ss.solicitor), None)
                .unwrap();
        }
        let (first, next) = about(&storage, &ALICE_SC, &ALICE, None, 2).unwrap();
        assert_eq!(first.len(), 2);
        let (rest, next) = about(&storage, &ALICE_SC, &ALICE, next.as_deref(), 2).unwrap();
        assert_eq!((rest.len(), next), (1, None));
        let labels: Vec<String> = first
            .iter()
            .chain(&rest)
            .map(|record| read_attestation(record).unwrap().1.label().clone())
            .collect();
        assert_eq!(labels, ["a", "b", "c"]);
        assert!(about(&storage, &ALICE_SC, &BOB, None, 2).unwrap().0.is_empty());

        let described = describe(&read_attestation(&rest[0]).unwrap().1);
        assert!(described.contains(&("ageOver".to_string(), "18".to_string())));
        assert!(described.iter().any(|(name, value)| name == "Document checked"
            && value.starts_with("Passport")
            && value.contains("GBR (ICAO 9303)")));
    }
}
