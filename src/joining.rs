//! Joining a Node to a Domain (domains.md Section 2.7): a machine with no Domain waits, advertising itself; an Owner,
//! from their own application, asks it for its public key and a commitment to a nonce, and sends it an offer of the
//! Domain; the machine reveals its nonce, and both show a code made from its key, its nonce and the offer, which the
//! Owner compares on the two screens, so that one comparison proves the machine to the Owner and the offer to the
//! machine. The Owner's application then writes the Node's records and grants or requests its sub-Block; the machine's
//! user confirms on the machine, and the machine is given the Founding's records, which it checks against the hash in
//! the offer, and copies the Domain as any Node does.
//!
//! This module holds both sides, independent of any transport: [`Waiting`], the machine's, which answers the requests
//! under `/bruce-db/v1/join` ([`Waiting::handle`]) and keeps the state its own user confirms; and the Owner's,
//! [`Admitted::new`], [`offer`], [`admit`] and [`remove`], which a Trusted Node of the Domain runs for the Owner, with
//! [`Node::joining_records`] answering the new Node's request for its first records. [`handle`] answers a machine's
//! requests as it waits and once it has joined, on one server.

use std::sync::Mutex;
use std::time::{Duration, Instant};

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
use crate::record::{Ed25519Signer, KeyMap, Keys, NodeSigner, SUITE_1, Signer, SortKey, check, framed, read, submit};
use crate::records::{
    Attachment, Attestation, Claim, ConflictResolutionPolicy, DocumentChecked, Endpoint, EndpointService, Item, Key,
    KeyStatus, KeyUse, MemberKind, Membership, MembershipStatus, Object, Permission, Principal, PrincipalType, Record,
    SecurityContext, SubBlockGrant, SubBlockRequest,
};
use crate::scalars::{PublicKey, Time};
use crate::storage::FileStorage;
use crate::transport::{self, Request, Response};

/// How many digits the code has, as Bluetooth pairing's does.
pub const CODE_DIGITS: usize = 6;

/// The path under which a waiting machine answers, before it has a Domain.
pub const JOIN: &str = "/bruce-db/v1/join";

/// How long a machine whose user confirmed waits for the Owner's application to write its records, asking the Trusted
/// Node for them again each [`ASK_AGAIN`], before it gives up.
pub const SEEDING_PATIENCE: Duration = Duration::from_secs(300);

/// How often a confirmed machine asks the Trusted Node again for its records, which it answers once they are written.
const ASK_AGAIN: Duration = Duration::from_secs(1);

/// What a machine waiting to join tells whoever asks: the name it would be known by, its public key, and the SHA-256,
/// in hex, of a fresh nonce, which it reveals only in answer to an offer. Nothing in it is secret, and nothing in it is
/// trusted but by the code. The commitment is what makes the code hard to forge: whoever sends an offer has fixed it
/// before learning the nonce, so cannot try offer after offer until six digits match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    pub name: String,
    pub public_key: Vec<PublicKey>,
    pub commitment: String,
}

impl Hello {
    /// The code the Owner's application shows, once the machine has answered its offer with the nonce: an error if the
    /// nonce is not the one the machine committed to, since then the machine, or someone between, is not playing fair.
    pub fn code(&self, revealed: &Revealed, offer: &[u8]) -> anyhow::Result<String> {
        ensure!(
            commitment(&revealed.nonce) == self.commitment,
            "The machine revealed a nonce other than the one it committed to"
        );
        Ok(code(&self.public_key, &revealed.nonce, offer))
    }
}

/// A waiting machine's answer to an offer: the nonce its [`Hello`] committed to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Revealed {
    pub nonce: String,
}

/// The SHA-256, in hex, of a nonce.
fn commitment(nonce: &str) -> String {
    hex(&Sha256::digest(nonce.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The code both screens show: six digits from a SHA-256 hash of the machine's public key, its nonce and the offer's
/// bytes as sent, each framed by its length, so that a machine which gave the Owner's application another key, an
/// offer changed or replaced on the way, or a machine which is not the one the Owner looks at, shows a code which does
/// not match.
pub fn code(public_key: &[PublicKey], nonce: &str, offer: &[u8]) -> String {
    let mut parts: Vec<&[u8]> = public_key.iter().map(PublicKey::as_slice).collect();
    parts.push(nonce.as_bytes());
    parts.push(offer);
    let hash = Sha256::digest(framed(&parts));
    let number = u64::from_be_bytes(hash[..8].try_into().expect("a SHA-256 hash has eight bytes"));
    format!("{:0CODE_DIGITS$}", number % 10u64.pow(CODE_DIGITS as u32))
}

/// A Trusted Node of the Domain, by its Principal, and the base of its HTTP address, e.g. `http://192.168.4.84:8080`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustedNode {
    pub node: BruceId,
    pub url: String,
}

/// What the Owner's application offers the machine: its Domain, the Principal and Key it is to be, the Trusted Nodes
/// it may fetch from, the hash of the Founding's records it is to be given, and the Owner, with the Key the Owner
/// signs with, by which the machine knows the Owner's later requests, such as a cancellation. The code covers all of
/// it, so the machine trusts it once the two screens' codes match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub domain: BruceId,
    pub domain_name: Option<String>,
    /// The Owner's name, as the Domain's directory gives it, which the machine shows when it asks its user to confirm.
    pub owner_name: String,
    pub owner: BruceId,
    pub owner_key: Key,
    pub node: BruceId,
    pub key: BruceId,
    pub trusted: Vec<TrustedNode>,
    /// The SHA-256 hash, in hex, of the Founding's records ([`founding_hash`]).
    pub founding: String,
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
    /// Offered a Domain, showing the code, waiting for its user to confirm.
    Confirming,
    /// Its user refused the offer; it takes another.
    Refused,
    /// Confirmed, and asking the Trusted Node for its first records, which it is given once the Owner's application
    /// has written its records.
    Seeding,
    /// A Node of the Domain, copying it: the records stored so far, and whether its sub-Block has been granted.
    Copying { stored: usize, granted: bool },
    /// Something went wrong; the Owner cancels, and the machine waits again.
    Failed { reason: String },
}

/// A machine waiting to join a Domain: its key, made before it had an ID, its nonce, and where it has got to. Shared
/// between the HTTP server which answers the Owner's application and the host, which asks its user to confirm and does
/// the joining.
pub struct Waiting {
    name: String,
    seed: Zeroizing<[u8; 32]>,
    public_key: Vec<PublicKey>,
    state: Mutex<WaitingState>,
}

/// What a waiting machine has been told, and where it has got to.
struct WaitingState {
    /// The nonce its hello commits to, made again once revealed and the offer it answered is gone, so that a nonce is
    /// revealed once.
    nonce: String,
    progress: Progress,
    /// The offer, and the code made from it, until the Owner's application forgets it or another is taken.
    offer: Option<(Offer, String)>,
    /// The user's answer to the offer, once given.
    confirmed: Option<bool>,
}

/// A fresh nonce, in Base64.
fn nonce() -> anyhow::Result<String> {
    let mut nonce = [0u8; 16];
    getrandom::getrandom(&mut nonce).map_err(|error| anyhow!("Unable to get randomness for a nonce: {error}"))?;
    Ok(URL_SAFE_NO_PAD.encode(nonce))
}

impl Waiting {
    /// A machine waiting to join, by the name given, with a new key and nonce.
    pub fn new(name: &str) -> anyhow::Result<Waiting> {
        let seed = crate::keystore::new_seed()?;
        // The key's ID is not known yet; the signer is made only for its public key.
        let public_key = Ed25519Signer::from_seed(BruceId::from_literal("0-000-000-000"), &seed).public_key();
        Ok(Waiting {
            name: name.to_string(),
            seed,
            public_key,
            state: Mutex::new(WaitingState {
                nonce: nonce()?,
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

    /// What it tells whoever asks, committing to its current nonce.
    pub fn hello(&self) -> anyhow::Result<Hello> {
        Ok(Hello {
            name: self.name.clone(),
            public_key: self.public_key.clone(),
            commitment: commitment(&self.state()?.nonce),
        })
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

    /// Takes an offer, as its bytes were sent, if the machine is waiting, or refused the last, and answers with the
    /// nonce its hello committed to; it then shows the code, and waits for its user to confirm. Another offer while
    /// one waits is refused, so that one confirmation answers one offer.
    pub fn take_offer(&self, bytes: &[u8]) -> anyhow::Result<Revealed> {
        let offer: Offer = serde_json::from_slice(bytes).context("The offer is not an offer")?;
        let mut state = self.state()?;
        ensure!(
            matches!(state.progress, Progress::Waiting | Progress::Refused),
            "This machine is already being added to a Domain"
        );
        if state.offer.is_some() {
            // A refused offer's nonce was revealed; this one gets a fresh one, committed to before it is revealed.
            bail!("This machine has made a new nonce since its hello; ask it again");
        }
        let code = code(&self.public_key, &state.nonce, bytes);
        state.offer = Some((offer, code));
        state.confirmed = None;
        state.progress = Progress::Confirming;
        Ok(Revealed {
            nonce: state.nonce.clone(),
        })
    }

    /// The offer waiting for the user's confirmation, with the code to show beside it, if there is one.
    pub fn pending(&self) -> anyhow::Result<Option<(Offer, String)>> {
        let state = self.state()?;
        Ok(match state.progress {
            Progress::Confirming if state.confirmed.is_none() => state.offer.clone(),
            _ => None,
        })
    }

    /// The user's answer to the offer waiting, whose code they were shown: yes, after which the host joins, or no,
    /// after which the machine says it refused, makes a new nonce, and takes another offer. An error if the offer shown
    /// is no longer the one waiting, as when the Owner cancelled it and another came while the user read the first, so
    /// that an answer never goes to an offer whose code was not shown.
    pub fn confirm(&self, code: &str, yes: bool) -> anyhow::Result<Option<Offer>> {
        let mut state = self.state()?;
        ensure!(
            state.progress == Progress::Confirming,
            "No offer is waiting to be confirmed"
        );
        ensure!(
            state.offer.as_ref().is_some_and(|(_, shown)| shown == code),
            "The offer whose code was shown is no longer the one waiting"
        );
        state.confirmed = Some(yes);
        if yes {
            state.progress = Progress::Seeding;
            Ok(state.offer.as_ref().map(|(offer, _)| offer.clone()))
        } else {
            state.progress = Progress::Refused;
            state.offer = None;
            state.nonce = nonce()?;
            Ok(None)
        }
    }

    /// Forgets the offer, at the Owner's request, as when the Owner cancels or has seen a failure, makes a new nonce,
    /// and waits again. A machine which has begun its store is not stopped by it: the Owner's removal of the Node
    /// shuts it out.
    fn forget(&self) -> anyhow::Result<()> {
        let mut state = self.state()?;
        if matches!(
            state.progress,
            Progress::Confirming | Progress::Refused | Progress::Seeding | Progress::Failed { .. }
        ) {
            state.progress = Progress::Waiting;
            state.offer = None;
            state.confirmed = None;
            state.nonce = nonce()?;
        }
        Ok(())
    }

    /// Whether a request is the Owner's, signed by the Key the offer named, at the time `now`.
    fn check_owners(&self, request: &Request, now: Time) -> anyhow::Result<()> {
        let state = self.state()?;
        let (offer, _) = state
            .offer
            .as_ref()
            .context("No offer is waiting; there is nothing to forget")?;
        let mut keys = KeyMap::default();
        keys.0.insert(*offer.owner_key.id(), offer.owner_key.clone());
        let principal = transport::authenticate(&keys, request, now)?;
        ensure!(principal == offer.owner, "The request is not the Owner's");
        Ok(())
    }

    /// Once its user confirmed, asks the Trusted Node for its first records with `fetch`, again each second until the
    /// Owner's application has written the Node's records and the Trusted Node answers: the records, or `None` if the
    /// Owner cancels meanwhile, or an error once [`SEEDING_PATIENCE`] is up.
    pub fn wait_for_records(
        &self,
        mut fetch: impl FnMut() -> anyhow::Result<JoiningRecords>,
    ) -> anyhow::Result<Option<JoiningRecords>> {
        let started = Instant::now();
        loop {
            if self.progress()? != Progress::Seeding {
                return Ok(None);
            }
            match fetch() {
                Ok(records) => return Ok(Some(records)),
                Err(error) if started.elapsed() >= SEEDING_PATIENCE => {
                    return Err(error.context("The Owner's application did not write this Node's records"));
                }
                Err(_) => std::thread::sleep(ASK_AGAIN),
            }
        }
    }

    /// Answers a request under [`JOIN`], at the time `now`: `GET /bruce-db/v1/join` for its [`Hello`], `GET
    /// /join/progress`, `POST /join/offer` with the [`Offer`]'s JSON, answered with the [`Revealed`] nonce, and `POST
    /// /join/forget`, which only the Owner the offer named may send, signed. The others are unsigned, since the machine
    /// has no Domain yet, and the code covers what they carry. Anything else is not this machine's to answer, and is
    /// given back as `None`.
    pub fn handle(&self, request: &Request, now: Time) -> Option<Response> {
        let path = request.target.split_once('?').map_or(request.target, |(path, _)| path);
        let rest = path.strip_prefix(JOIN)?;
        let method = match rest {
            "" | "/" | "/progress" => "GET",
            "/offer" | "/forget" => "POST",
            _ => {
                return Some(Response::text(
                    404,
                    format!("{path} is not a request to a waiting machine"),
                ));
            }
        };
        if request.method != method {
            return Some(Response::text(405, format!("{path} is asked for with {method}")));
        }
        let answered = match rest {
            "/progress" => self.progress().and_then(|progress| Response::json(&progress)),
            "/offer" => {
                return Some(
                    match self
                        .take_offer(request.body)
                        .and_then(|revealed| Response::json(&revealed))
                    {
                        Ok(response) => Response {
                            status: 202,
                            ..response
                        },
                        Err(error) => Response::text(409, format!("{error:#}")),
                    },
                );
            }
            "/forget" => {
                if let Err(error) = self.check_owners(request, now) {
                    return Some(Response::text(401, format!("{error:#}")));
                }
                self.forget().map(|()| Response::text(200, "Forgotten".to_string()))
            }
            _ => self.hello().and_then(|hello| Response::json(&hello)),
        };
        Some(answered.unwrap_or_else(|error| Response::text(500, format!("{error:#}"))))
    }
}

/// Answers a request to a machine which is waiting to join, or has joined, on one server: the waiting machine's
/// requests ([`Waiting::handle`]) while there is one, so that the Owner's dialog sees its progress as it copies, and
/// the Node's otherwise, once it has a Node.
pub fn handle(waiting: Option<&Waiting>, node: Option<&Node>, request: &Request) -> Response {
    let now = match node.map_or_else(system_now, Node::now) {
        Ok(now) => now,
        Err(error) => return Response::text(500, format!("{error:#}")),
    };
    if let Some(answer) = waiting.and_then(|waiting| waiting.handle(request, now)) {
        return answer;
    }
    match node {
        Some(node) => node.handle(request, now),
        None => Response::text(503, "This machine has not joined a Domain yet".to_string()),
    }
}

fn system_now() -> anyhow::Result<Time> {
    Time::new(time::OffsetDateTime::now_utc()).context("The clock is not in UTC")
}

/// Whether the Node holds a sub-Block, granted to it, so that it gives out IDs of its own.
pub fn granted(node: &Node) -> anyhow::Result<bool> {
    let grants = owned::grants(node.storage(), node.perimeter().domain().sub_blocks())?;
    Ok(!owned::of_node(&owned::held(&grants), node.perimeter().node()).is_empty())
}

/// Where a joining Node has got to once it has copied as much as given: copying, and whether its sub-Block has been
/// granted, which the Owner's dialog waits for.
pub fn copying(node: &Node, stored: usize) -> anyhow::Result<Progress> {
    Ok(Progress::Copying {
        stored,
        granted: granted(node)?,
    })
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
    hex(&Sha256::digest(framed(&parts)))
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

impl Admitted {
    /// The IDs a Node being added is given, from the Trusted Node's own, before anything is written, so that the offer
    /// can name them before the Owner has checked the code.
    pub fn new(node: &Node) -> anyhow::Result<Admitted> {
        Ok(Admitted {
            node: node.next_id()?,
            key: node.next_id()?,
            own_sc: node.next_id()?,
            granted: None,
            principal: None,
            memberships: Vec::new(),
        })
    }
}

/// Writes, for the Owner, through the Trusted Node given, the records of a Node being added (domains.md Section 2.7),
/// under the IDs `admitted` gave it: its system Principal, its Key, from the public key the machine gave, its own SC,
/// its Memberships, its record in the Domain's Nodes, with the address it was reached at, and the Owner's statement of
/// its name; then its sub-Block, granted at once if this Node is the sequencer, or else requested, for the sequencer to
/// grant. What is written is added to `admitted` as it is written, so that, whatever happens, the Owner's application
/// can remove it ([`remove`]).
#[allow(clippy::too_many_arguments)]
pub fn admit(
    node: &Node,
    owner: &BruceId,
    owner_signer: &dyn Signer,
    hello: &Hello,
    url: &str,
    role: &Role,
    now: Time,
    admitted: &mut Admitted,
) -> anyhow::Result<()> {
    admit_into(node, owner, owner_signer, hello, url, role, now, admitted)
}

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

/// The offer the Owner's application sends the machine, before anything is written: the IDs `admitted` gave it, the
/// Trusted Node given as the one to fetch from, the hash of the Founding's records as that Node holds them, and the
/// Owner, with the Key the Owner signs with, which the store holds.
pub fn offer(
    node: &Node,
    admitted: &Admitted,
    owner: &BruceId,
    owner_name: &str,
    owner_signer: &dyn Signer,
    trusted: Vec<TrustedNode>,
) -> anyhow::Result<Offer> {
    let perimeter = node.perimeter();
    let records = founding_records(node.storage(), perimeter.domain().sub_blocks())?;
    let owner_key = perimeter
        .keys()
        .key(owner_signer.key())
        .with_context(|| format!("The store holds no Key {} of the Owner", owner_signer.key()))?;
    Ok(Offer {
        domain: *perimeter.domain().id(),
        domain_name: perimeter.domain().name().cloned(),
        owner_name: owner_name.to_string(),
        owner: *owner,
        owner_key,
        node: admitted.node,
        key: admitted.key,
        trusted,
        founding: founding_hash(&records),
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

    /// The Owner's offer to a machine waiting to join, as Alice, through her Node, and her admission of it as a full
    /// Node.
    fn admitted(fixture: &Fixture, node: &Node, waiting: &Waiting) -> (Admitted, Offer) {
        let hello = waiting.hello().unwrap();
        let now = fixture.storage.now().unwrap();
        let mut admitted = Admitted::new(node).unwrap();
        let offer = offer(
            node,
            &admitted,
            &fixture.ids.owner,
            "Alice",
            &fixture.founder,
            vec![TrustedNode {
                node: fixture.ids.node,
                url: "http://192.0.2.1:8080".to_string(),
            }],
        )
        .unwrap();
        admit(
            node,
            &fixture.ids.owner,
            &fixture.founder,
            &hello,
            "http://192.0.2.7:8080",
            &Role::Full,
            now,
            &mut admitted,
        )
        .unwrap();
        (admitted, offer)
    }

    fn bytes(offer: &Offer) -> Vec<u8> {
        serde_json::to_vec(offer).unwrap()
    }

    #[test]
    fn one_code_proves_the_machine_to_the_owner_and_the_offer_to_the_machine() {
        let fixture = fixture("join-code");
        let node = fixture.node();
        let waiting = Waiting::new("Mac mini").unwrap();
        let hello = waiting.hello().unwrap();
        let admitted = Admitted::new(&node).unwrap();
        let offer = offer(
            &node,
            &admitted,
            &fixture.ids.owner,
            "Alice",
            &fixture.founder,
            Vec::new(),
        )
        .unwrap();
        let sent = bytes(&offer);

        // The machine reveals the nonce it committed to; both screens show the same code.
        let revealed = waiting.take_offer(&sent).unwrap();
        let owners = hello.code(&revealed, &sent).unwrap();
        let (pending, machines) = waiting.pending().unwrap().unwrap();
        assert_eq!((pending, machines.as_str()), (offer.clone(), owners.as_str()));
        assert_eq!(owners.len(), CODE_DIGITS);

        // An offer changed on the way, another machine's key, or a nonce not committed to, shows another code or fails.
        let mut changed = offer.clone();
        changed.owner_name = "Mallory".to_string();
        assert_ne!(code(&hello.public_key, &revealed.nonce, &bytes(&changed)), owners);
        let other = Waiting::new("Mac mini").unwrap().hello().unwrap();
        assert_ne!(code(&other.public_key, &revealed.nonce, &sent), owners);
        let wrong = Revealed {
            nonce: "not the nonce".to_string(),
        };
        assert!(hello.code(&wrong, &sent).is_err());

        // One offer at a time; a refusal makes a new nonce, and the machine takes another offer.
        assert!(waiting.take_offer(&sent).is_err(), "one offer at a time");
        assert!(
            waiting.confirm("not the code", false).is_err(),
            "only the offer whose code was shown"
        );
        assert_eq!(waiting.confirm(&machines, false).unwrap(), None);
        assert_eq!(waiting.progress().unwrap(), Progress::Refused);
        let again = waiting.hello().unwrap();
        assert_ne!(again.commitment, hello.commitment, "a revealed nonce is not used again");
        let revealed = waiting.take_offer(&sent).unwrap();
        assert!(again.code(&revealed, &sent).is_ok());
    }

    #[test]
    fn only_the_owner_the_offer_names_may_cancel_and_the_requests_are_posts_where_they_change_things() {
        let fixture = fixture("join-forget");
        let node = fixture.node();
        let waiting = Waiting::new("Mac mini").unwrap();
        let admitted = Admitted::new(&node).unwrap();
        let offer = offer(
            &node,
            &admitted,
            &fixture.ids.owner,
            "Alice",
            &fixture.founder,
            Vec::new(),
        )
        .unwrap();
        let now = fixture.storage.now().unwrap();
        let ask = |method: &str, target: &str, authorization: Option<&str>, body: &[u8]| {
            waiting
                .handle(
                    &Request {
                        method,
                        target,
                        authorization,
                        body,
                    },
                    now,
                )
                .unwrap()
        };
        let offer_target = format!("{JOIN}/offer");
        let forget = format!("{JOIN}/forget");
        assert_eq!(ask("GET", &offer_target, None, &[]).status, 405);
        assert_eq!(ask("GET", &forget, None, &[]).status, 405);
        let answer = ask("POST", &offer_target, None, &bytes(&offer));
        assert_eq!(answer.status, 202, "{}", String::from_utf8_lossy(&answer.body));
        let (_, code) = waiting.pending().unwrap().unwrap();
        assert_eq!(waiting.confirm(&code, true).unwrap(), Some(offer.clone()));

        // Unsigned, or signed by a Key other than the Owner's, it is refused; the Owner's is taken.
        assert_eq!(ask("POST", &forget, None, &[]).status, 401);
        let stranger = transport::authorization(&fixture.node, "POST", &forget, &[], now).unwrap();
        assert_eq!(ask("POST", &forget, Some(&stranger), &[]).status, 401);
        assert_eq!(waiting.progress().unwrap(), Progress::Seeding);
        let owners = transport::authorization(&fixture.founder, "POST", &forget, &[], now).unwrap();
        assert_eq!(ask("POST", &forget, Some(&owners), &[]).status, 200);
        assert_eq!(waiting.progress().unwrap(), Progress::Waiting);

        // A machine waiting for its records stops when the Owner cancels.
        assert!(waiting.wait_for_records(|| bail!("not written yet")).unwrap().is_none());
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
        waiting.take_offer(&bytes(&offer)).unwrap();
        let (_, code) = waiting.pending().unwrap().unwrap();
        let offer = waiting.confirm(&code, true).unwrap().unwrap();

        // The machine is given its first records by the Trusted Node, as its Key, and begins its store.
        let signer = MonotonicSigner::new(waiting.signer(offer.key));
        let records = waiting
            .wait_for_records(|| node_a.joining_records(&offer.node))
            .unwrap()
            .unwrap();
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
