//! Joining a Node to a Domain (domains.md Section 2.7): a machine with no Domain waits, showing a code made from its
//! public key; an Owner, from their own application, checks the code, and their application writes the Node's records
//! and grants or requests its sub-Block; the machine is told its Domain, confirms on itself, is given the Founding's
//! records, which it checks against the hash it was told, and then copies the Domain as any Node does.
//!
//! This module holds both sides, independent of any transport: [`Waiting`], the machine's, which answers the requests
//! under `/bruce-db/v1/join` ([`Waiting::handle`]) and keeps the state its own user confirms; and the Owner's,
//! [`admit`], [`offer`] and [`remove`], which a Trusted Node of the Domain runs for the Owner, with
//! [`Node::joining_records`] answering the new Node's request for its first records.

use std::sync::Mutex;

use anyhow::{Context, anyhow, bail, ensure};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bruce_graphql::bruce_id::BruceId;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::allocator::{NodeAllocator, Range, StoreMarks};
use crate::directory::{self, claim, policy};
use crate::founding::{FoundingIds, PUBLIC_LABEL};
use crate::index::Index;
use crate::node::Node;
use crate::owned;
use crate::perimeter::Answer;
use crate::record::{Ed25519Signer, KeyMap, NodeSigner, SUITE_1, Signer, SortKey, check, framed, read, submit};
use crate::records::{
    Attachment, Attestation, Claim, ConflictResolutionPolicy, DocumentChecked, Endpoint, EndpointService, Item, Key,
    KeyStatus, KeyUse, MemberKind, Membership, MembershipStatus, Object, Permission, Principal, PrincipalType, Record,
    SecurityContext, SubBlockGrant, SubBlockRequest,
};
use crate::scalars::{PublicKey, Time};
use crate::storage::FileStorage;
use crate::transport::Response;

/// How many digits the code a waiting machine shows has, as Bluetooth pairing's does.
pub const CODE_DIGITS: usize = 6;

/// The path under which a waiting machine answers, before it has a Domain.
pub const JOIN: &str = "/bruce-db/v1/join";

/// What a machine waiting to join tells whoever asks: the name it would be known by, its public key and a fresh
/// nonce, from which its code is made. Nothing in it is secret, and nothing in it is trusted but by the code.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    pub name: String,
    pub public_key: Vec<PublicKey>,
    pub nonce: String,
}

impl Hello {
    /// The code the machine shows and the Owner checks: six digits from a SHA-256 hash of its public key and nonce, so
    /// that a machine which gave the Owner's application another key, or which is not the one the Owner looks at, shows
    /// a code which does not match.
    pub fn code(&self) -> String {
        let mut parts: Vec<&[u8]> = self.public_key.iter().map(PublicKey::as_slice).collect();
        parts.push(self.nonce.as_bytes());
        let hash = Sha256::digest(framed(&parts));
        let number = u64::from_be_bytes(hash[..8].try_into().expect("a SHA-256 hash has eight bytes"));
        format!("{:0CODE_DIGITS$}", number % 10u64.pow(CODE_DIGITS as u32))
    }
}

/// A Trusted Node of the Domain, by its Principal, and the base of its HTTP address, e.g. `http://192.168.4.84:8080`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustedNode {
    pub node: BruceId,
    pub url: String,
}

/// What the Owner's application tells the machine once its records are admitted: its Domain, the Principal and Key it
/// is, the Trusted Nodes it may fetch from, and the hash of the Founding's records it is to be given, with the code the
/// Owner checked, which the machine compares with its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub domain: BruceId,
    pub domain_name: Option<String>,
    /// The Owner's name, as the Domain's directory gives it, which the machine shows when it asks its user to confirm.
    pub owner_name: String,
    pub node: BruceId,
    pub key: BruceId,
    pub trusted: Vec<TrustedNode>,
    /// The SHA-256 hash, in hex, of the Founding's records ([`founding_hash`]).
    pub founding: String,
    pub code: String,
}

/// What a machine is to be in the Domain: a full Node, a Trusted Node and Replica of everything, as every Smart Home
/// machine is; or a reader of the SCs given. A capture device joins as a full Node until what sets it apart is decided.
#[derive(Debug, Clone, PartialEq)]
pub enum Role {
    Full,
    Reader(Vec<BruceId>),
}

/// Where a waiting machine has got to, which the Owner's dialog shows (domains.md Section 2.7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Progress {
    /// Waiting to be added, by anyone.
    Waiting,
    /// Told its Domain, waiting for its user to confirm.
    Confirming,
    /// Its user refused the offer; it waits again once the Owner's application has seen this.
    Refused,
    /// Confirmed, and being given its first records.
    Seeding,
    /// A Node of the Domain, copying it: the records stored so far, and whether its sub-Block has been granted.
    Copying { stored: usize, granted: bool },
    /// Something went wrong; the Owner cancels, and the machine waits again.
    Failed { reason: String },
}

/// A machine waiting to join a Domain: its key, made before it had an ID, its nonce, its code, and where it has got to.
/// Shared between the HTTP server which answers the Owner's application and the host, which asks its user to confirm
/// and does the joining.
pub struct Waiting {
    name: String,
    seed: Zeroizing<[u8; 32]>,
    hello: Hello,
    state: Mutex<WaitingState>,
}

/// What a waiting machine has been told, and where it has got to.
struct WaitingState {
    progress: Progress,
    offer: Option<Offer>,
    /// The user's answer to the offer, once given.
    confirmed: Option<bool>,
}

impl Waiting {
    /// A machine waiting to join, by the name given, with a new key and nonce.
    pub fn new(name: &str) -> anyhow::Result<Waiting> {
        let seed = crate::keystore::new_seed()?;
        let mut nonce = [0u8; 16];
        getrandom::getrandom(&mut nonce).map_err(|error| anyhow!("Unable to get randomness for a nonce: {error}"))?;
        // The key's ID is not known yet; the signer is made only for its public key.
        let public_key = Ed25519Signer::from_seed(BruceId::from_literal("0-000-000-000"), &seed).public_key();
        let hello = Hello {
            name: name.to_string(),
            public_key,
            nonce: URL_SAFE_NO_PAD.encode(nonce),
        };
        Ok(Waiting {
            name: name.to_string(),
            seed,
            hello,
            state: Mutex::new(WaitingState {
                progress: Progress::Waiting,
                offer: None,
                confirmed: None,
            }),
        })
    }

    /// The name the machine would be known by.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What it tells whoever asks.
    pub fn hello(&self) -> &Hello {
        &self.hello
    }

    /// The code it shows.
    pub fn code(&self) -> String {
        self.hello.code()
    }

    /// The machine's key, once the offer has given its ID: what its Key Store keeps.
    pub fn seed(&self) -> Zeroizing<[u8; 32]> {
        self.seed.clone()
    }

    /// A signer for the machine's key, as the Key the offer names.
    pub fn signer(&self, key: BruceId) -> Ed25519Signer {
        Ed25519Signer::from_seed(key, &self.seed)
    }

    fn state(&self) -> anyhow::Result<std::sync::MutexGuard<'_, WaitingState>> {
        self.state
            .lock()
            .map_err(|_| anyhow!("The waiting machine's lock was poisoned by a panic"))
    }

    /// Where it has got to.
    pub fn progress(&self) -> anyhow::Result<Progress> {
        Ok(self.state()?.progress.clone())
    }

    /// Records where it has got to, for the Owner's dialog.
    pub fn set_progress(&self, progress: Progress) -> anyhow::Result<()> {
        self.state()?.progress = progress;
        Ok(())
    }

    /// Takes an offer, if the machine is waiting and the code the Owner checked is its own; it then waits for its
    /// user to confirm. Any other offer is refused, so that one confirmation answers one offer.
    pub fn take_offer(&self, offer: Offer) -> anyhow::Result<()> {
        let mut state = self.state()?;
        ensure!(
            state.progress == Progress::Waiting,
            "This machine is already being added to a Domain"
        );
        ensure!(
            offer.code == self.code(),
            "The code checked, {}, is not this machine's",
            offer.code
        );
        state.offer = Some(offer);
        state.confirmed = None;
        state.progress = Progress::Confirming;
        Ok(())
    }

    /// The offer waiting for the user's confirmation, if there is one.
    pub fn pending(&self) -> anyhow::Result<Option<Offer>> {
        let state = self.state()?;
        Ok(match state.progress {
            Progress::Confirming if state.confirmed.is_none() => state.offer.clone(),
            _ => None,
        })
    }

    /// The user's answer to the offer waiting: yes, after which the host joins, or no, after which the machine says
    /// it refused and waits again.
    pub fn confirm(&self, yes: bool) -> anyhow::Result<Option<Offer>> {
        let mut state = self.state()?;
        ensure!(
            state.progress == Progress::Confirming,
            "No offer is waiting to be confirmed"
        );
        state.confirmed = Some(yes);
        if yes {
            state.progress = Progress::Seeding;
            Ok(state.offer.clone())
        } else {
            state.progress = Progress::Refused;
            state.offer = None;
            Ok(None)
        }
    }

    /// Forgets the offer, as when the Owner cancels or has seen a refusal or a failure, and waits again. A machine
    /// which has begun joining is not stopped by it: the Owner's removal of the Node shuts it out.
    pub fn forget(&self) -> anyhow::Result<()> {
        let mut state = self.state()?;
        if matches!(
            state.progress,
            Progress::Confirming | Progress::Refused | Progress::Failed { .. }
        ) {
            state.progress = Progress::Waiting;
            state.offer = None;
            state.confirmed = None;
        }
        Ok(())
    }

    /// Answers a request under [`JOIN`], unsigned, since the machine has no Domain yet: `GET /bruce-db/v1/join` for its
    /// [`Hello`], `/join/offer?offer=<Base64 of the Offer's JSON>`, `/join/progress` and `/join/forget`. Anything else
    /// is not this machine's to answer, and is given back as `None`.
    pub fn handle(&self, method: &str, target: &str) -> Option<Response> {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let rest = path.strip_prefix(JOIN)?;
        if method != "GET" {
            return Some(Response::text(405, format!("{path} is asked for with GET")));
        }
        let answered = match rest {
            "" | "/" => Response::json(&self.hello),
            "/progress" => self.progress().and_then(|progress| Response::json(&progress)),
            "/forget" => self.forget().map(|()| Response::text(200, "Forgotten".to_string())),
            "/offer" => {
                let offer = query
                    .split('&')
                    .find_map(|pair| pair.strip_prefix("offer="))
                    .context("The offer is missing")
                    .and_then(|text| URL_SAFE_NO_PAD.decode(text).context("The offer is not Base64"))
                    .and_then(|bytes| serde_json::from_slice::<Offer>(&bytes).context("The offer is not an offer"));
                return Some(match offer.and_then(|offer| self.take_offer(offer)) {
                    Ok(()) => Response::text(202, "Waiting for confirmation on the machine".to_string()),
                    Err(error) => Response::text(409, format!("{error:#}")),
                });
            }
            _ => {
                return Some(Response::text(
                    404,
                    format!("{path} is not a request to a waiting machine"),
                ));
            }
        };
        Some(answered.unwrap_or_else(|error| Response::text(500, format!("{error:#}"))))
    }
}

/// The target of an offer, for the Owner's application.
pub fn offer_target(offer: &Offer) -> anyhow::Result<String> {
    let json = serde_json::to_vec(offer).context("Unable to write the offer")?;
    Ok(format!("{JOIN}/offer?offer={}", URL_SAFE_NO_PAD.encode(json)))
}

/// The Founding's IDs of the Domain whose store is given, from its Domain's ID and its first sub-Block grant, which
/// the Founding wrote at the Domain's sub-Blocks' first position.
pub fn founding_ids(storage: &FileStorage, sub_blocks: &BruceId) -> anyhow::Result<FoundingIds> {
    let domain = storage.domain();
    let first = domain
        .as_base()
        .with_context(|| format!("The Domain's ID {domain} is not a Base ID"))?;
    let (_, item) = owned::versions(storage, sub_blocks)?
        .into_iter()
        .next()
        .context("The store holds no grant of the Domain's first sub-Block")?;
    let Record::Object(object) = read::<Record>(item.value().submission())? else {
        bail!("The first sub-Block grant is not an Object's Version");
    };
    let grant: SubBlockGrant = serde_json::from_str(object.payload()).context("The first grant does not parse")?;
    let sub_block_first = Range::from_prefix(grant.sub_block())?
        .nth(0)?
        .as_base()
        .with_context(|| format!("{} is not a Base ID's Prefix", grant.sub_block()))?;
    FoundingIds::new(first, sub_block_first)
}

/// The Founding's Objects at their current Versions, as the store holds them, in the order of their IDs: what a
/// joining Node is first given.
pub fn founding_records(storage: &FileStorage, sub_blocks: &BruceId) -> anyhow::Result<Vec<Item>> {
    let mut records = Vec::new();
    for object in founding_ids(storage, sub_blocks)?.objects()? {
        for item in storage.get_by_id(&object)? {
            if item.value().object_id() == Some(&object) {
                records.push(item);
            }
        }
    }
    records.sort_by_key(|item| item.value().id().canonical());
    records.dedup_by(|a, b| a.value().id() == b.value().id());
    Ok(records)
}

/// The hash the Owner's application tells a joining machine, by which it checks the Founding's records it is given:
/// SHA-256, in hex, of their submissions, each framed by its length, in the order of their IDs. The submissions are
/// what their Authors signed; the Notarisations on them are checked by their signatures.
pub fn founding_hash(records: &[Item]) -> String {
    let mut sorted: Vec<&Item> = records.iter().collect();
    sorted.sort_by_key(|item| item.value().id().canonical());
    let parts: Vec<&[u8]> = sorted.iter().map(|item| item.value().submission().as_bytes()).collect();
    Sha256::digest(framed(&parts))
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What a Trusted Node gives a joining Node: the Founding's records, and the Node's own, with the public records of
/// whoever wrote them, so that it can open its store and begin its copy.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoiningRecords {
    pub founding: Vec<Item>,
    pub own: Vec<Item>,
}

/// One record the Owner's application wrote for a Node being added, with where it went, so that it can be undone.
#[derive(Debug, Clone)]
struct Written {
    item: Item,
    kind: &'static str,
    sort: SortKey,
}

/// What the Owner's application has written for a Node being added, so far: its IDs, and the records, so that a
/// cancellation removes exactly what was done, however far it got.
#[derive(Debug, Clone)]
pub struct Admitted {
    pub node: BruceId,
    pub key: BruceId,
    pub own_sc: BruceId,
    /// The sub-Block granted to it, if this Node, the sequencer, granted one.
    pub granted: Option<String>,
    principal: Option<Written>,
    memberships: Vec<Written>,
}

impl Admitted {
    /// Whether anything has been admitted, so that cancelling would delete what was done.
    pub fn anything(&self) -> bool {
        self.principal.is_some() || !self.memberships.is_empty() || self.granted.is_some()
    }

    /// What has been done, for the Owner's warning before cancelling deletes it.
    pub fn done(&self) -> Vec<String> {
        let mut done = Vec::new();
        if self.principal.is_some() {
            done.push(format!("the Node {} and its Key", self.node));
        }
        if !self.memberships.is_empty() {
            done.push(format!("{} Memberships", self.memberships.len()));
        }
        if let Some(prefix) = &self.granted {
            done.push(format!("its sub-Block {prefix}"));
        }
        done
    }
}

/// Writes the records of an Owner, signing them, through a Trusted Node, each a nanosecond after the last, since one
/// Key's signing times strictly increase.
struct OwnerWriter<'n, 'a> {
    node: &'n Node<'a>,
    owner: BruceId,
    signer: &'n dyn Signer,
    now: Time,
    count: i64,
}

impl OwnerWriter<'_, '_> {
    /// Writes a Version, first or later, at the place given, in the index or Sequence given, and gives it as stored.
    #[allow(clippy::too_many_arguments)]
    fn write(
        &mut self,
        id: BruceId,
        object_id: BruceId,
        predecessor: Option<BruceId>,
        sequence: BruceId,
        security_context: BruceId,
        kind: &'static str,
        sort: SortKey,
        sort_key: Option<String>,
        payload: String,
    ) -> anyhow::Result<Written> {
        self.count += 1;
        let signed_at = Time::new(self.now.instant() + time::Duration::nanoseconds(self.count))
            .context("A signing time is not in UTC")?;
        let mut object = Object::builder()
            .with_id(id)
            .with_object_id(object_id)
            .with_predecessors(predecessor.into_iter().collect::<Vec<_>>())
            .with_sequence(sequence)
            .with_security_context(security_context)
            .with_author(self.owner)
            .with_signed_at(signed_at)
            .with_content_type("application/json")
            .with_payload(payload);
        if let Some(sort_key) = sort_key {
            object.set_sort_key(sort_key);
        }
        let record = Record::Object(object.build().context("Unable to make a record")?);
        let answer = self
            .node
            .perimeter()
            .admit(&submit(&record, self.signer)?, kind, &sort, self.now)?;
        match answer {
            Answer::Accepted { record, .. } | Answer::Resubmitted(record) => Ok(Written {
                item: record,
                kind,
                sort,
            }),
            Answer::Rejected { check, reason, .. } => bail!("The Node refused {id}, by {check:?}: {reason}"),
        }
    }

    /// Writes an index entry's record: in the index of the owner given, in the SC given, at the entry's key.
    #[allow(clippy::too_many_arguments)]
    fn entry(
        &mut self,
        id: BruceId,
        object_id: BruceId,
        predecessor: Option<BruceId>,
        index: Index,
        owner: &BruceId,
        security_context: BruceId,
        key: String,
        payload: String,
    ) -> anyhow::Result<Written> {
        self.write(
            id,
            object_id,
            predecessor,
            index.sequence(owner)?,
            security_context,
            index.kind(),
            SortKey::Entry(key),
            None,
            payload,
        )
    }
}

/// The Compound ID of two Base IDs, a Membership's or a Node record's.
fn compound(first: &BruceId, second: &BruceId) -> anyhow::Result<BruceId> {
    match (first.as_base(), second.as_base()) {
        (Some(first), Some(second)) => Ok(BruceId::new_compound(first, second)),
        _ => bail!("{first} and {second} are not both Base IDs"),
    }
}

fn json<T: Serialize>(value: &T) -> anyhow::Result<String> {
    serde_json::to_string(value).context("Unable to write a record's payload")
}

fn membership(sc: BruceId, member: BruceId, permissions: &[Permission]) -> anyhow::Result<String> {
    json(
        &Membership::builder()
            .with_security_context(sc)
            .with_member(member)
            .with_member_kind(MemberKind::Principal)
            .with_permissions(permissions.to_vec())
            .with_status(MembershipStatus::Active)
            .build()
            .context("Unable to make a Membership")?,
    )
}

/// Writes, for the Owner, through the Trusted Node given, the records of a Node being added (domains.md Section 2.7):
/// its system Principal, its Key, from the public key the machine gave, its own SC, its Memberships, its record in the
/// Domain's Nodes, with the address it was reached at, and the Owner's statement of its name; then its sub-Block,
/// granted at once if this Node is the sequencer, or else requested, for the sequencer to grant. What is written is
/// added to `admitted` as it is written, so that whatever happens the Owner's application can remove it.
#[allow(clippy::too_many_arguments)]
pub fn admit(
    node: &Node,
    owner: &BruceId,
    owner_signer: &dyn Signer,
    hello: &Hello,
    url: &str,
    role: &Role,
    now: Time,
) -> anyhow::Result<Admitted> {
    let mut admitted = Admitted {
        node: node.next_id()?,
        key: node.next_id()?,
        own_sc: node.next_id()?,
        granted: None,
        principal: None,
        memberships: Vec::new(),
    };
    match admit_into(node, owner, owner_signer, hello, url, role, now, &mut admitted) {
        Ok(()) => Ok(admitted),
        Err(error) => Err(AdmitError { admitted, error }.into()),
    }
}

/// A Node's admission which stopped part way, with what it had written, which the Owner's application removes.
#[derive(Debug)]
pub struct AdmitError {
    pub admitted: Admitted,
    pub error: anyhow::Error,
}

impl std::fmt::Display for AdmitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Adding the Node stopped part way: {:#}", self.error)
    }
}

impl std::error::Error for AdmitError {}

#[allow(clippy::too_many_arguments)]
fn admit_into(
    node: &Node,
    owner: &BruceId,
    owner_signer: &dyn Signer,
    hello: &Hello,
    url: &str,
    role: &Role,
    now: Time,
    admitted: &mut Admitted,
) -> anyhow::Result<()> {
    let perimeter = node.perimeter();
    let domain = *perimeter.domain().id();
    let (root, public, directory_sc, nodes_sc) = (
        *perimeter.root_sc(),
        *perimeter.public_sc(),
        *perimeter.directory_sc(),
        *perimeter.nodes_sc(),
    );
    let exceptions_sc = *perimeter
        .security_context(&public)?
        .context("The store holds no record of the Public SC")?
        .exceptions_parent()
        .context("The Public SC names no SC to handle its Exceptions")?;
    let (id, key_id, own_sc) = (admitted.node, admitted.key, admitted.own_sc);
    let mut writer = OwnerWriter {
        node,
        owner: *owner,
        signer: owner_signer,
        now,
        count: 0,
    };

    let principal = Principal::builder()
        .with_id(id)
        .with_domain(domain)
        .with_type(PrincipalType::System)
        .with_security_context(own_sc)
        .with_description("node")
        .build()
        .context("Unable to make the Node's Principal")?;
    admitted.principal = Some(writer.entry(
        id,
        id,
        None,
        Index::PrincipalRecord,
        &id,
        public,
        "-".to_string(),
        json(&principal)?,
    )?);
    let key = Key::builder()
        .with_id(key_id)
        .with_principal(id)
        .with_cipher_suite(SUITE_1)
        .with_use(KeyUse::Signing)
        .with_recovery(false)
        .with_public_key(hello.public_key.clone())
        .with_status(KeyStatus::Current)
        .build()
        .context("Unable to make the Node's Key")?;
    writer.entry(
        key_id,
        key_id,
        None,
        Index::PrincipalRecord,
        &id,
        public,
        key_id.canonical(),
        json(&key)?,
    )?;
    let sc = SecurityContext::builder()
        .with_id(own_sc)
        .with_principal(id)
        .with_domain(domain)
        .with_cipher_suite(SUITE_1)
        .with_encrypted(false)
        .with_conflict_resolution(ConflictResolutionPolicy::Settle)
        .with_parent(root)
        .with_handles_exceptions(false)
        .with_exceptions_parent(exceptions_sc)
        .build()
        .context("Unable to make the Node's own SC")?;
    writer.entry(
        own_sc,
        own_sc,
        None,
        Index::SecurityContextRecord,
        &own_sc,
        own_sc,
        "-".to_string(),
        json(&sc)?,
    )?;

    // Its Memberships: Admin, Read and Write in its own SC, as every Principal holds; Read and Write in the Nodes SC,
    // as every Node; and Serve and Replicate on the Root SC for a full Node, or Read in each SC for a reader.
    let mut memberships = vec![
        (own_sc, vec![Permission::Admin, Permission::Read, Permission::Write]),
        (nodes_sc, vec![Permission::Read, Permission::Write]),
    ];
    match role {
        Role::Full => memberships.push((root, vec![Permission::Serve, Permission::Replicate])),
        Role::Reader(scs) => memberships.extend(scs.iter().map(|sc| (*sc, vec![Permission::Read]))),
    }
    for (sc, permissions) in memberships {
        let object = compound(&sc, &id)?;
        let written = writer.entry(
            object,
            object,
            None,
            Index::SecurityContextMemberships,
            &sc,
            sc,
            id.canonical(),
            membership(sc, id, &permissions)?,
        )?;
        admitted.memberships.push(written);
    }

    let record = crate::records::Node::builder()
        .with_domain(domain)
        .with_principal(id)
        .with_generation(1)
        .with_endpoints([Endpoint::builder()
            .with_url(url.to_string())
            .with_serves([EndpointService::Pull])])
        .build()
        .context("Unable to make the Node's record")?;
    let object = compound(&domain, &id)?;
    writer.entry(
        object,
        object,
        None,
        Index::DomainNodes,
        &directory_sc,
        directory_sc,
        id.canonical(),
        json(&record)?,
    )?;

    // The Owner's statement of the Node's name, in the Public SC's directory, as the Founding writes the founding
    // Node's (domains.md Section 3.6).
    let named = Attestation::builder()
        .with_subject(id)
        .with_label(PUBLIC_LABEL)
        .with_claims([Claim::builder()
            .with_name(claim::DISPLAY_NAME)
            .with_value(hello.name.clone())])
        .with_documents(Vec::<DocumentChecked>::new())
        .with_attachments(Vec::<Attachment>::new())
        .with_basis(Vec::<Item>::new())
        .with_policy(policy::THE_ISSUERS_RECORDS)
        .build()
        .context("Unable to make the Node's name")?;
    let named_id = node.next_id()?;
    writer.entry(
        named_id,
        named_id,
        None,
        Index::SecurityContextDirectory,
        &public,
        public,
        directory::sort_key(&id, owner, PUBLIC_LABEL)?,
        json(&named)?,
    )?;

    // Its sub-Block: granted at once by this Node if it is the sequencer, or requested, in the Owner's name, for the
    // sequencer to grant as it tends.
    if perimeter.is_sub_block_sequencer()? {
        match perimeter.grant_sub_block(&id, None, now)? {
            Answer::Accepted { record, .. } | Answer::Resubmitted(record) => {
                let Record::Object(object) = read::<Record>(record.value().submission())? else {
                    bail!("The sub-Block grant is not an Object's Version");
                };
                let grant: SubBlockGrant = serde_json::from_str(object.payload())?;
                admitted.granted = Some(grant.sub_block().clone());
            }
            Answer::Rejected { check, reason, .. } => bail!("The sub-Block grant was refused, by {check:?}: {reason}"),
        }
    } else {
        let request = SubBlockRequest::builder()
            .with_node(id)
            .build()
            .context("Unable to make a sub-Block request")?;
        let request_id = node.next_id()?;
        let sort_key = Time::new(now.instant() + time::Duration::nanoseconds(writer.count + 1))
            .context("A signing time is not in UTC")?
            .to_string();
        writer.write(
            request_id,
            request_id,
            None,
            *perimeter.domain().sub_block_proposals(),
            nodes_sc,
            "data",
            SortKey::Application,
            Some(sort_key),
            json(&request)?,
        )?;
    }
    Ok(())
}

/// The offer the Owner's application sends the machine once its records are admitted: the Trusted Node given as the
/// one to fetch from, and the hash of the Founding's records as that Node holds them.
pub fn offer(
    node: &Node,
    admitted: &Admitted,
    owner_name: &str,
    code: &str,
    trusted: Vec<TrustedNode>,
) -> anyhow::Result<Offer> {
    let perimeter = node.perimeter();
    let records = founding_records(node.storage(), perimeter.domain().sub_blocks())?;
    Ok(Offer {
        domain: *perimeter.domain().id(),
        domain_name: perimeter.domain().name().cloned(),
        owner_name: owner_name.to_string(),
        node: admitted.node,
        key: admitted.key,
        trusted,
        founding: founding_hash(&records),
        code: code.to_string(),
    })
}

/// Removes a Node which was being added, as cancelling does once anything was admitted (domains.md Section 2.7): ends
/// its Memberships, revokes its Principal and, if this Node granted it a sub-Block, withdraws it. A request for one not
/// yet answered is left, which the sequencer no longer grants, the Node being no member of the Nodes SC.
pub fn remove(
    node: &Node,
    owner: &BruceId,
    owner_signer: &dyn Signer,
    admitted: &Admitted,
    now: Time,
) -> anyhow::Result<()> {
    let mut writer = OwnerWriter {
        node,
        owner: *owner,
        signer: owner_signer,
        now,
        count: 0,
    };
    let later = |writer: &mut OwnerWriter, written: &Written, payload: String| -> anyhow::Result<()> {
        let Record::Object(object) = read::<Record>(written.item.value().submission())? else {
            bail!("{} is not an Object's Version", written.item.value().id());
        };
        let id = writer.node.next_id()?;
        writer.write(
            id,
            *object.object_id(),
            Some(*object.id()),
            *object.sequence(),
            *object.security_context(),
            written.kind,
            written.sort.clone(),
            object.sort_key().cloned(),
            payload,
        )?;
        Ok(())
    };
    for written in &admitted.memberships {
        let Record::Object(object) = read::<Record>(written.item.value().submission())? else {
            continue;
        };
        let mut ended: Membership = serde_json::from_str(object.payload())?;
        ended = ended.into_builder().with_status(MembershipStatus::Removed).build()?;
        later(&mut writer, written, json(&ended)?)?;
    }
    if let Some(written) = &admitted.principal {
        let Record::Object(object) = read::<Record>(written.item.value().submission())? else {
            bail!("The Node's Principal is not an Object's Version");
        };
        let principal: Principal = serde_json::from_str(object.payload())?;
        let revoked = principal.into_builder().with_revoked(now).build()?;
        later(&mut writer, written, json(&revoked)?)?;
    }
    if let Some(prefix) = &admitted.granted {
        match node.perimeter().withdraw_sub_block(&admitted.node, prefix, now)? {
            Answer::Accepted { .. } | Answer::Resubmitted(_) => {}
            Answer::Rejected { check, reason, .. } => {
                bail!("The withdrawal of {prefix} was refused, by {check:?}: {reason}")
            }
        }
    }
    Ok(())
}

impl Node<'_> {
    /// What a Node being added is first given, at its request, signed by its own Key, which the Owner's application
    /// had admitted: the Founding's records, and its own, with the public records of their Authors and of this Node.
    pub fn joining_records(&self, reader: &BruceId) -> anyhow::Result<JoiningRecords> {
        let perimeter = self.perimeter();
        let principal = perimeter
            .principal(reader)?
            .with_context(|| format!("{reader} is not a Principal of this Domain"))?;
        let founding = founding_records(self.storage(), perimeter.domain().sub_blocks())?;
        let domain = *self.storage().domain();
        let all = |own: &mut Vec<Item>, index: Index, owner: &BruceId| -> anyhow::Result<()> {
            self.storage().query(
                &crate::record::hash_key(&domain, index.kind(), &index.sequence(owner)?),
                "".."\u{10FFFF}",
                &mut |item| {
                    own.push(item);
                    Ok(crate::storage::Flow::Continue)
                },
            )
        };
        let mut own = Vec::new();
        all(&mut own, Index::PrincipalRecord, reader)?;
        all(&mut own, Index::SecurityContextRecord, principal.security_context())?;
        all(
            &mut own,
            Index::SecurityContextMemberships,
            principal.security_context(),
        )?;
        let mut authors = vec![*perimeter.node()];
        for item in &own {
            let author = *read::<Record>(item.value().submission())?.author();
            if !authors.contains(&author) && author != *reader {
                authors.push(author);
            }
        }
        for author in authors {
            all(&mut own, Index::PrincipalRecord, &author)?;
        }
        Ok(JoiningRecords { founding, own })
    }
}

/// Begins a joining Node's store, once its user confirmed the offer and its first records came: checks the Founding's
/// against the offer's hash and every record against the Keys among them, stores them, as from the Trusted Node they
/// came from, and writes the Node's first ID mark, of the Indexes it allocates, so that its store opens as any Node's
/// does. Its sub-Block comes by its copy, once granted. The store must be new.
pub fn begin(
    storage: &FileStorage,
    offer: &Offer,
    from: &BruceId,
    records: &JoiningRecords,
    signer: &dyn NodeSigner,
) -> anyhow::Result<()> {
    ensure!(
        storage.domain() == &offer.domain,
        "The store is of {}, not the Domain offered, {}",
        storage.domain(),
        offer.domain
    );
    ensure!(
        storage.hash_keys()?.is_empty(),
        "The store already holds records; a joining Node begins a new one"
    );
    ensure!(
        founding_hash(&records.founding) == offer.founding,
        "The Founding's records given are not those the Owner's application named: the Node would join another Domain"
    );
    let keys = KeyMap::from_records(records.founding.iter().chain(&records.own));
    for item in records.founding.iter().chain(&records.own) {
        check(item, &keys).with_context(|| format!("{} does not check", item.value().id()))?;
    }
    let own_sc = records
        .own
        .iter()
        .find_map(|item| {
            let Ok(Record::Object(object)) = read::<Record>(item.value().submission()) else {
                return None;
            };
            let principal: Principal = serde_json::from_str(object.payload()).ok()?;
            (*principal.id() == offer.node).then_some(*principal.security_context())
        })
        .context("The Node's own records do not include its Principal")?;
    let from = from.canonical();
    for item in records.founding.iter().chain(&records.own) {
        storage.put(item, Some(&from))?;
    }
    let mut indexes = NodeAllocator::fresh(
        offer.node,
        Range::indexes(&offer.node)?,
        StoreMarks::new(storage, own_sc, signer),
    );
    indexes.reserve()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::tests::{Fixture, fixture};
    use crate::record::MonotonicSigner;
    use crate::storage::Feed;
    use crate::testing::TestDir;

    /// A machine waiting to join, and the Owner's admission of it as a full Node, as Alice, through her Node.
    fn admitted(fixture: &Fixture, node: &Node, waiting: &Waiting) -> (Admitted, Offer) {
        let hello = waiting.hello().clone();
        let now = fixture.storage.now().unwrap();
        let admitted = admit(
            node,
            &fixture.ids.owner,
            &fixture.founder,
            &hello,
            "http://192.0.2.7:8080",
            &Role::Full,
            now,
        )
        .unwrap();
        let offer = offer(
            node,
            &admitted,
            "Alice",
            &hello.code(),
            vec![TrustedNode {
                node: fixture.ids.node,
                url: "http://192.0.2.1:8080".to_string(),
            }],
        )
        .unwrap();
        (admitted, offer)
    }

    #[test]
    fn a_machine_confirms_only_an_offer_with_its_own_code() {
        let fixture = fixture("join-code");
        let node = fixture.node();
        let waiting = Waiting::new("Mac mini").unwrap();
        assert_eq!(waiting.code().len(), CODE_DIGITS);
        let (_, offer) = admitted(&fixture, &node, &waiting);

        let mut wrong = offer.clone();
        wrong.code = if offer.code == "000000" { "000001" } else { "000000" }.to_string();
        assert!(waiting.take_offer(wrong).is_err(), "another machine's code");
        assert_eq!(waiting.progress().unwrap(), Progress::Waiting);

        waiting.take_offer(offer.clone()).unwrap();
        assert!(waiting.take_offer(offer.clone()).is_err(), "one offer at a time");
        assert_eq!(waiting.pending().unwrap(), Some(offer.clone()));
        assert_eq!(waiting.confirm(false).unwrap(), None);
        assert_eq!(waiting.progress().unwrap(), Progress::Refused);
        waiting.forget().unwrap();
        assert_eq!(waiting.progress().unwrap(), Progress::Waiting);
    }

    #[test]
    fn a_new_node_is_admitted_begins_from_the_founding_and_replicates_both_ways() {
        let fixture = fixture("join-a");
        let node_a = fixture.node();
        let waiting = Waiting::new("Mac mini").unwrap();
        let (admitted, offer) = admitted(&fixture, &node_a, &waiting);
        assert!(
            admitted.granted.is_some(),
            "the founding Node, the sequencer, grants at once"
        );
        waiting.take_offer(offer.clone()).unwrap();
        let offer = waiting.confirm(true).unwrap().unwrap();

        // The machine is given its first records by the Trusted Node, as its Key, and begins its store.
        let signer = MonotonicSigner::new(waiting.signer(offer.key));
        let records = node_a.joining_records(&offer.node).unwrap();
        let ids = founding_ids(&fixture.storage, &fixture.ids.sub_blocks).unwrap();
        assert_eq!(ids, fixture.ids);
        assert_eq!(
            records.founding.len(),
            ids.objects().unwrap().len(),
            "every Object of the Founding, at its current Version"
        );
        let root = TestDir::new("join-b");
        let storage_b = FileStorage::open(&root.path().join(crate::storage::ROOT), &offer.domain).unwrap();
        begin(&storage_b, &offer, &fixture.ids.node, &records, &signer).unwrap();

        // It opens as any Node, copies the Domain and has its sub-Block.
        let node_b = Node::open(&storage_b, offer.node, &signer).unwrap();
        let now = fixture.storage.now().unwrap();
        let reader = offer.node;
        node_b
            .replicate(
                &fixture.ids.node,
                |cursor| node_a.changes(&reader, cursor.generation, cursor.number, 1000),
                |token| node_a.copy_page(&reader, token, 1000),
                now,
            )
            .unwrap();
        let first = node_b.next_id().unwrap();
        assert!(
            first.canonical()[1..].starts_with(admitted.granted.as_ref().unwrap().as_str()),
            "{first} ({}) is from its sub-Block {:?}",
            first.canonical(),
            admitted.granted
        );

        // What the new Node writes, its ID mark among it, reaches the first by its feed.
        let a = fixture.ids.node;
        let received = node_a
            .pull(
                &offer.node,
                |cursor| node_b.changes(&a, cursor.generation, cursor.number, 1000),
                now,
            )
            .unwrap();
        assert!(received.stored > 0, "{received:?}");
        assert_eq!(received.invalid, 0, "{received:?}");
        let Feed::Page { .. } = node_b.changes(&a, 1, 0, 10).unwrap() else {
            panic!("a page")
        };
    }

    #[test]
    fn a_founding_changed_on_the_way_is_refused() {
        let fixture = fixture("join-tampered");
        let node = fixture.node();
        let waiting = Waiting::new("Mac mini").unwrap();
        let (_, mut offer) = admitted(&fixture, &node, &waiting);
        offer.founding = "00".repeat(32);
        let signer = MonotonicSigner::new(waiting.signer(offer.key));
        let records = node.joining_records(&offer.node).unwrap();
        let root = TestDir::new("join-tampered-b");
        let storage = FileStorage::open(&root.path().join(crate::storage::ROOT), &offer.domain).unwrap();
        let error = begin(&storage, &offer, &fixture.ids.node, &records, &signer).unwrap_err();
        assert!(format!("{error:#}").contains("another Domain"), "{error:#}");
        assert!(storage.hash_keys().unwrap().is_empty(), "nothing is stored");
    }

    #[test]
    fn cancelling_after_admission_removes_the_node_and_withdraws_its_sub_block() {
        let fixture = fixture("join-cancel");
        let node = fixture.node();
        let waiting = Waiting::new("Mac mini").unwrap();
        let (admitted, _) = admitted(&fixture, &node, &waiting);
        assert!(admitted.anything());
        let perimeter = node.perimeter();
        assert!(
            perimeter
                .holds(&admitted.node, perimeter.root_sc(), Permission::Serve)
                .unwrap()
        );

        remove(
            &node,
            &fixture.ids.owner,
            &fixture.founder,
            &admitted,
            fixture.storage.now().unwrap(),
        )
        .unwrap();
        assert!(
            perimeter
                .permissions(&admitted.node, perimeter.root_sc())
                .unwrap()
                .is_empty()
        );
        assert!(
            perimeter
                .permissions(&admitted.node, perimeter.nodes_sc())
                .unwrap()
                .is_empty()
        );
        assert!(
            perimeter
                .principal(&admitted.node)
                .unwrap()
                .unwrap()
                .revoked()
                .is_some()
        );
        let held = owned::held(&owned::grants(&fixture.storage, perimeter.domain().sub_blocks()).unwrap());
        assert!(
            owned::of_node(&held, &admitted.node).is_empty(),
            "its sub-Block is withdrawn"
        );
    }
}
