//! A chat in the terminal between machines on one network, each a Node of one Domain: a test of bruce-db with a real
//! application, before Bruce's Smart Home moves onto it. Each line typed is a message, a record in the Domain's Chat
//! SC, written by the machine's Node, and reaches the other machines by Replication. No encryption: it tests joining,
//! the feed and the Full Copy, not protection.
//!
//! - `chat found --dir <dir> --name <your name>` founds a Domain on this machine, with you as its Owner, and a Chat SC
//!   every Node of the Domain may read and write, then chats.
//! - `chat join --dir <dir> --name <this machine's name>` waits to be added, advertising itself by mDNS and showing a
//!   code; on the Owner's machine, `/add` lists the machines waiting and adds one, as domains.md Section 2.7 says.
//! - `chat run --dir <dir>` chats again, after a restart.
//!
//! In the chat: a line is a message; `/add` lists the machines waiting to join and `/add <n>` adds one; `/peers` lists
//! the Nodes this one replicates with; `/quit` ends it. Run it with
//! `cargo run --example chat --features cli,http,mdns -- found --dir /tmp/alice --name Alice`.

use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow, bail, ensure};
use bruce_db::bruce_id::BruceId;
use bruce_db::founding::{Founding, FoundingIds, found, store_founded};
use bruce_db::http::{HttpServer, WaitingClient, copier, fetch_joining, fetcher};
use bruce_db::index::Index;
use bruce_db::joining::{self, Admitted, Progress, Role, TrustedNode, Waiting};
use bruce_db::keystore::{Argon2Costs, PassphraseKeyStore};
use bruce_db::mdns::{Advertised, Advertiser, browse, instance_name};
use bruce_db::node::Node;
use bruce_db::owned;
use bruce_db::perimeter::Answer;
use bruce_db::record::{MonotonicSigner, NodeSigner, Signer, SortKey, hash_key, read, submit};
use bruce_db::records::{
    ConflictResolutionPolicy, DataSetType, Descriptor, MemberKind, Membership, MembershipStatus, Object, Permission,
    Record, SecurityContext, SequenceType,
};
use bruce_db::scalars::Time;
use bruce_db::storage::{FileStorage, Flow, ROOT};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};

/// How often a Node pulls from each peer.
const PULL_EVERY: Duration = Duration::from_secs(2);

/// How often a Node tends itself: grants sub-Blocks as the sequencer, asks for more, retries what it held aside.
const TEND_EVERY: Duration = Duration::from_secs(5);

/// How long `/add` listens for machines waiting to join.
const BROWSE_FOR: Duration = Duration::from_secs(3);

/// How long the Owner's dialog waits for the machine at any one step before it says it is still waiting.
const STEP_PATIENCE: Duration = Duration::from_secs(60);

/// A chat between machines on one network, each a bruce-db Node of one Domain.
#[derive(Parser)]
struct Command {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Founds a Domain on this machine, with you as its Owner, and chats.
    Found {
        #[arg(long)]
        dir: PathBuf,
        /// Your name, which the Domain's directory and your messages give.
        #[arg(long)]
        name: String,
        /// The port this Node serves on.
        #[arg(long, default_value_t = 7171)]
        port: u16,
    },
    /// Waits to be added to a Domain by its Owner, then chats.
    Join {
        #[arg(long)]
        dir: PathBuf,
        /// This machine's name, which it shows the Owner and its messages give.
        #[arg(long)]
        name: String,
        #[arg(long, default_value_t = 7171)]
        port: u16,
    },
    /// Chats again, after a restart.
    Run {
        #[arg(long)]
        dir: PathBuf,
    },
}

/// What a chat keeps of itself, in `chat.json` in its directory, beside its Key Store and its store.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    name: String,
    port: u16,
    domain: BruceId,
    node: BruceId,
    key: BruceId,
    /// The Owner's Principal and Key, on the machine where the Domain was founded, which alone may add machines.
    owner: Option<(BruceId, BruceId)>,
    /// The Chat SC and its Messages Sequence, once this Node holds them: a joining Node finds them by its copy.
    chat: Option<(BruceId, BruceId)>,
    peers: Vec<TrustedNode>,
}

impl Settings {
    fn path(dir: &Path) -> PathBuf {
        dir.join("chat.json")
    }

    fn load(dir: &Path) -> anyhow::Result<Settings> {
        let path = Self::path(dir);
        let bytes = std::fs::read(&path).with_context(|| format!("Unable to read {}", path.display()))?;
        serde_json::from_slice(&bytes).with_context(|| format!("{} is not a chat's settings", path.display()))
    }

    fn save(&self, dir: &Path) -> anyhow::Result<()> {
        let path = Self::path(dir);
        std::fs::write(&path, serde_json::to_vec_pretty(self)?)
            .with_context(|| format!("Unable to write {}", path.display()))
    }
}

/// A message's payload: who wrote it, by name, and what.
#[derive(Debug, Serialize, Deserialize)]
struct Message {
    name: String,
    text: String,
}

fn main() {
    if let Err(error) = run_command(Command::parse()) {
        eprintln!("chat: {error:#}");
        std::process::exit(1);
    }
}

fn run_command(command: Command) -> anyhow::Result<()> {
    match command.action {
        Action::Found { dir, name, port } => found_chat(&dir, &name, port),
        Action::Join { dir, name, port } => join_chat(&dir, &name, port),
        Action::Run { dir } => {
            let settings = Settings::load(&dir)?;
            let keys = unlock(&dir, false)?;
            chat(&dir, settings, &keys, None, lines())
        }
    }
}

/// The Key Store's passphrase, from `CHAT_PASSPHRASE` if set, as for a script, or asked for.
fn passphrase(new: bool) -> anyhow::Result<String> {
    if let Ok(passphrase) = std::env::var("CHAT_PASSPHRASE") {
        return Ok(passphrase);
    }
    let first = rpassword::prompt_password("Key Store passphrase: ").context("Unable to read the passphrase")?;
    if new {
        let again = rpassword::prompt_password("Again: ").context("Unable to read the passphrase")?;
        ensure!(first == again, "The two passphrases differ");
    }
    Ok(first)
}

/// The chat's Key Store, made new, or opened and unlocked.
fn unlock(dir: &Path, new: bool) -> anyhow::Result<PassphraseKeyStore> {
    let path = dir.join("keys.cose");
    if new {
        std::fs::create_dir_all(dir)?;
        ensure!(
            !dir.join("chat.json").exists(),
            "{} already holds a chat; use `chat run`",
            dir.display()
        );
        ensure!(
            !path.exists(),
            "{} holds an unfinished chat from an earlier try; delete it to start again",
            dir.display()
        );
        return PassphraseKeyStore::create(&path, &passphrase(true)?, Argon2Costs::RECOMMENDED);
    }
    let mut keys = PassphraseKeyStore::open(&path)?;
    keys.unlock(&passphrase(false)?)?;
    Ok(keys)
}

/// Checks that the port is free before anything is saved, so that a chat which cannot listen leaves nothing behind.
fn port_free(port: u16) -> anyhow::Result<()> {
    std::net::TcpListener::bind(("0.0.0.0", port))
        .map(drop)
        .with_context(|| format!("Unable to listen on port {port}; give another with --port"))
}

fn now() -> anyhow::Result<Time> {
    Time::new(time::OffsetDateTime::now_utc()).context("The clock is not in UTC")
}

/// Founds a Domain under a Private range, with this machine's Node, and as its Owner sets up the chat: a Chat SC, which
/// the Nodes SC is a member of with Read and Write, by an Edge, so that every Node the Owner adds may chat, and the
/// Messages Sequence in it.
fn found_chat(dir: &Path, name: &str, port: u16) -> anyhow::Result<()> {
    port_free(port)?;
    let keys = unlock(dir, true)?;
    let mut keys = keys;
    let founding = Founding::private("Chat", name, &format!("{name}'s machine"), now()?)?;
    let ids = FoundingIds::new(founding.first, founding.sub_block_first)?;
    keys.generate(ids.founder_key, ids.owner, Some(ids.device))?;
    keys.generate(ids.node_key, ids.node, None)?;
    let founded = found(
        &founding,
        &ids,
        &keys.signer(&ids.founder_key)?,
        &keys.signer(&ids.node_key)?,
    )?;
    let storage = FileStorage::open(&dir.join(ROOT), &ids.domain)?;
    store_founded(&storage, &founded)?;

    let node_signer = MonotonicSigner::new(keys.signer(&ids.node_key)?);
    let node = Node::open(&storage, ids.node, &node_signer)?;
    let owner = keys.signer(&ids.founder_key)?;
    let (chat_sc, messages) = (node.next_id()?, node.next_id()?);
    let perimeter = node.perimeter();
    let now = now()?;
    let mut count = 0;
    let mut write = |id: BruceId, sequence: BruceId, sc: BruceId, sort: SortKey, kind: &str, payload: String| {
        count += 1;
        let signed_at =
            Time::new(now.instant() + time::Duration::nanoseconds(count)).context("The clock is not in UTC")?;
        let record = Record::Object(
            Object::builder()
                .with_id(id)
                .with_object_id(id)
                .with_predecessors(Vec::<BruceId>::new())
                .with_sequence(sequence)
                .with_security_context(sc)
                .with_author(ids.owner)
                .with_signed_at(signed_at)
                .with_content_type("application/json")
                .with_payload(payload)
                .build()?,
        );
        admitted(perimeter.admit(&submit(&record, &owner)?, kind, &sort, now)?)
    };
    let sc = SecurityContext::builder()
        .with_id(chat_sc)
        .with_domain(ids.domain)
        .with_name("Chat")
        .with_cipher_suite(bruce_db::record::SUITE_1)
        .with_encrypted(false)
        .with_conflict_resolution(ConflictResolutionPolicy::Settle)
        .with_parent(ids.root_sc)
        .with_handles_exceptions(false)
        .with_exceptions_parent(ids.exceptions_sc)
        .build()?;
    write(
        chat_sc,
        Index::SecurityContextRecord.sequence(&chat_sc)?,
        chat_sc,
        SortKey::Entry("-".to_string()),
        Index::SecurityContextRecord.kind(),
        serde_json::to_string(&sc)?,
    )?;
    let edge = Membership::builder()
        .with_security_context(chat_sc)
        .with_member(ids.nodes_sc)
        .with_member_kind(MemberKind::SecurityContext)
        .with_permissions([Permission::Read, Permission::Write])
        .with_status(MembershipStatus::Active)
        .build()?;
    let (Some(first), Some(second)) = (chat_sc.as_base(), ids.nodes_sc.as_base()) else {
        bail!("The Chat SC and the Nodes SC are not Base IDs");
    };
    write(
        BruceId::new_compound(first, second),
        Index::SecurityContextMemberships.sequence(&chat_sc)?,
        chat_sc,
        SortKey::Entry(ids.nodes_sc.canonical()),
        Index::SecurityContextMemberships.kind(),
        serde_json::to_string(&edge)?,
    )?;
    let descriptor = Descriptor::builder()
        .with_security_context(chat_sc)
        .with_sequence_type(SequenceType::Application)
        .with_data_set_type(DataSetType::List)
        .build()?;
    write(
        messages,
        messages,
        chat_sc,
        SortKey::Entry("-".to_string()),
        "data",
        serde_json::to_string(&descriptor)?,
    )?;
    drop(node);

    let settings = Settings {
        name: name.to_string(),
        port,
        domain: ids.domain,
        node: ids.node,
        key: ids.node_key,
        owner: Some((ids.owner, ids.founder_key)),
        chat: Some((chat_sc, messages)),
        peers: Vec::new(),
    };
    settings.save(dir)?;
    println!("Founded the Domain {} with you, {name}, as its Owner.", ids.domain);
    chat(dir, settings, &keys, None, lines())
}

/// The record an admission stored, or why it was refused.
fn admitted(answer: Answer) -> anyhow::Result<()> {
    match answer {
        Answer::Accepted { .. } | Answer::Resubmitted(_) => Ok(()),
        Answer::Rejected { check, reason, .. } => bail!("Refused, by {check:?}: {reason}"),
    }
}

/// Lines typed, read on a thread of their own, so that the chat can show messages while it waits for one.
fn lines() -> Receiver<String> {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if send.send(line).is_err() {
                break;
            }
        }
    });
    receive
}

/// Waits to be added to a Domain: advertises itself, shows its code, answers the Owner's application, asks its user to
/// confirm the offer, then begins its store from the Trusted Node and chats, telling the Owner's dialog how far it got.
fn join_chat(dir: &Path, name: &str, port: u16) -> anyhow::Result<()> {
    let server = HttpServer::bind(&format!("0.0.0.0:{port}"))?;
    let mut keys = unlock(dir, true)?;
    let waiting = Waiting::new(name)?;
    let mut advertiser = Advertiser::new(&instance_name(name)?, port)?;
    advertiser.advertise(&Advertised::Waiting { name: name.to_string() })?;
    println!(
        "Waiting to join a Domain as {name}. This machine's code is {}.",
        waiting.code()
    );
    println!("On the Owner's machine, type /add in the chat.");
    let typed = lines();

    let stop = AtomicBool::new(false);
    let offer = std::thread::scope(|scope| -> anyhow::Result<joining::Offer> {
        scope.spawn(|| {
            server.serve_with(
                |request| {
                    waiting
                        .handle(request.method, request.target)
                        .unwrap_or_else(|| bruce_db::transport::Response::text(503, "Not joined yet"))
                },
                &stop,
            )
        });
        let answer = loop {
            match waiting.pending() {
                Ok(Some(offer)) => {
                    println!();
                    println!(
                        "{} offers to add this machine to {} as a Node.",
                        offer.owner_name,
                        offer.domain_name.as_deref().unwrap_or("their Domain")
                    );
                    println!("Check that their screen shows this machine's code, {}.", waiting.code());
                    print!("Join? [y/n] ");
                    std::io::stdout().flush()?;
                    let yes = typed
                        .recv()
                        .map(|line| line.trim().eq_ignore_ascii_case("y"))
                        .unwrap_or(false);
                    match waiting.confirm(yes)? {
                        Some(offer) => break Ok(offer),
                        None => println!("Refused. Waiting again; the code is {}.", waiting.code()),
                    }
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(200)),
                Err(error) => break Err(error),
            }
        };
        stop.store(true, Ordering::Relaxed);
        answer
    })?;

    // The waiting machine's server gives way to the Node's, on the same port, which answers the Owner's dialog too.
    drop(server);

    // Joining: the Key, under the ID the Owner gave it, its first records, from the Trusted Node, and the store.
    let result = (|| -> anyhow::Result<Settings> {
        keys.add(offer.key, offer.node, None, waiting.seed())?;
        let trusted = offer.trusted.first().context("The offer names no Trusted Node")?;
        let signer = MonotonicSigner::new(keys.signer(&offer.key)?);
        println!("Fetching the Domain's first records from {}...", trusted.url);
        let records = fetch_joining(&trusted.url, offer.domain, &signer, now)?;
        let storage = FileStorage::open(&dir.join(ROOT), &offer.domain)?;
        joining::begin(&storage, &offer, &trusted.node, &records, &signer)?;
        Ok(Settings {
            name: name.to_string(),
            port,
            domain: offer.domain,
            node: offer.node,
            key: offer.key,
            owner: None,
            chat: None,
            peers: offer.trusted.clone(),
        })
    })();
    let settings = match result {
        Ok(settings) => settings,
        Err(error) => {
            waiting.set_progress(Progress::Failed {
                reason: format!("{error:#}"),
            })?;
            return Err(error);
        }
    };
    settings.save(dir)?;
    drop(advertiser);
    println!("Joined. Copying the Domain...");
    chat(dir, settings, &keys, Some(&waiting), typed)
}

/// The Chat SC and its Messages Sequence, by reading the Domain's SCs for one named Chat and its Sequences index.
fn chat_ids(node: &Node) -> anyhow::Result<Option<(BruceId, BruceId)>> {
    let storage = node.storage();
    let domain = *storage.domain();
    let directory = *node.perimeter().directory_sc();
    let mut scs = Vec::new();
    storage.query(
        &hash_key(
            &domain,
            Index::DomainSecurityContexts.kind(),
            &Index::DomainSecurityContexts.sequence(&directory)?,
        ),
        "".."\u{10FFFF}",
        &mut |item| {
            if let Ok(id) = BruceId::parse_str(item.sort_key()) {
                scs.push(id);
            }
            Ok(Flow::Continue)
        },
    )?;
    for sc in scs {
        if node
            .perimeter()
            .security_context(&sc)?
            .is_some_and(|record| record.name().map(String::as_str) == Some("Chat"))
        {
            let mut sequences = Vec::new();
            storage.query(
                &hash_key(
                    &domain,
                    Index::SecurityContextSequences.kind(),
                    &Index::SecurityContextSequences.sequence(&sc)?,
                ),
                "".."\u{10FFFF}",
                &mut |item| {
                    if let Ok(id) = BruceId::parse_str(item.sort_key()) {
                        sequences.push(id);
                    }
                    Ok(Flow::Continue)
                },
            )?;
            if let Some(messages) = sequences.first() {
                return Ok(Some((sc, *messages)));
            }
        }
    }
    Ok(None)
}

/// Chats: serves this Node, tends it, pulls from each peer, shows each message once, and writes each line typed.
/// Lines typed come from the reader given, the one thread which reads them, so that none is lost between joining and
/// chatting.
fn chat(
    dir: &Path,
    mut settings: Settings,
    keys: &PassphraseKeyStore,
    waiting: Option<&Waiting>,
    typed: Receiver<String>,
) -> anyhow::Result<()> {
    let storage = FileStorage::open(&dir.join(ROOT), &settings.domain)?;
    let signer = MonotonicSigner::new(keys.signer(&settings.key)?);
    let node = Node::open(&storage, settings.node, &signer)?;
    let server = HttpServer::bind(&format!("0.0.0.0:{}", settings.port))?;
    let mut advertiser = Advertiser::new(&instance_name(&settings.name)?, settings.port)?;
    advertiser.advertise(&Advertised::Joined {
        name: settings.name.clone(),
        domain: settings.domain,
    })?;
    let peers = Mutex::new(settings.peers.clone());
    let stop = AtomicBool::new(false);
    println!(
        "Chatting as {} on port {}. Type a message, /add, /peers or /quit.",
        settings.name, settings.port
    );

    std::thread::scope(|scope| -> anyhow::Result<()> {
        scope.spawn(|| {
            server.serve_with(
                |request| {
                    if let Some(waiting) = waiting
                        && let Some(answer) = waiting.handle(request.method, request.target)
                    {
                        return answer;
                    }
                    match node.now() {
                        Ok(now) => node.handle(request, now),
                        Err(error) => bruce_db::transport::Response::text(500, format!("{error:#}")),
                    }
                },
                &stop,
            )
        });
        scope.spawn(|| node.run(TEND_EVERY, &stop));
        scope.spawn(|| pull_loop(&node, &signer, &settings.domain, &peers, waiting, &stop));

        let mut shown = HashSet::new();
        let mut ids = settings.chat;
        let result = loop {
            if ids.is_none()
                && let Some(found) = chat_ids(&node)?
            {
                settings.chat = Some(found);
                settings.peers = peers.lock().map_err(|_| anyhow!("poisoned"))?.clone();
                settings.save(dir)?;
                ids = Some(found);
            }
            if let Some((_, messages)) = ids {
                show_new(&node, &messages, &mut shown)?;
            }
            let line = match typed.recv_timeout(Duration::from_millis(500)) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break Ok(()),
            };
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if line == "/quit" {
                break Ok(());
            } else if line == "/peers" {
                for peer in peers.lock().map_err(|_| anyhow!("poisoned"))?.iter() {
                    println!("  {} at {}", peer.node, peer.url);
                }
            } else if let Some(rest) = line.strip_prefix("/add") {
                if let Err(error) = add(&node, &settings, keys, rest.trim(), &typed, &peers, dir) {
                    println!("Adding failed: {error:#}");
                }
            } else if let Some((sc, messages)) = ids {
                if let Err(error) = say(&node, &signer, &settings.name, &settings.node, sc, messages, line) {
                    println!("Not sent: {error:#}");
                }
            } else {
                println!("Not sent: this Node has not copied the chat yet.");
            }
        };
        stop.store(true, Ordering::Relaxed);
        result
    })
}

/// Pulls from each peer every [`PULL_EVERY`], with a Full Copy first where the Node has no Cursor of it, telling the
/// Owner's dialog, while this Node joins, how far it got.
fn pull_loop(
    node: &Node,
    signer: &dyn Signer,
    domain: &BruceId,
    peers: &Mutex<Vec<TrustedNode>>,
    waiting: Option<&Waiting>,
    stop: &AtomicBool,
) {
    let mut failing = HashSet::new();
    while !stop.load(Ordering::Relaxed) {
        let started = Instant::now();
        let list = peers.lock().map(|peers| peers.clone()).unwrap_or_default();
        for peer in list {
            let result = now().and_then(|now| {
                node.replicate(
                    &peer.node,
                    fetcher(&peer.url, *domain, signer, 1000, now_fn),
                    copier(&peer.url, *domain, signer, 1000, now_fn),
                    now,
                )
            });
            match result {
                Ok(received) => {
                    if failing.remove(&peer.node) {
                        eprintln!("(reaching {} again)", peer.url);
                    }
                    if let Some(waiting) = waiting {
                        let granted = owned::grants(node.storage(), node.perimeter().domain().sub_blocks())
                            .map(|grants| !owned::of_node(&owned::held(&grants), node.perimeter().node()).is_empty())
                            .unwrap_or(false);
                        let _ = waiting.set_progress(Progress::Copying {
                            stored: received.stored,
                            granted,
                        });
                    }
                }
                Err(error) => {
                    if failing.insert(peer.node) {
                        eprintln!("(unable to pull from {}: {error:#})", peer.url);
                    }
                }
            }
        }
        while !stop.load(Ordering::Relaxed) && started.elapsed() < PULL_EVERY {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn now_fn() -> anyhow::Result<Time> {
    now()
}

/// Shows the messages the store holds which have not been shown, in their order.
fn show_new(node: &Node, messages: &BruceId, shown: &mut HashSet<BruceId>) -> anyhow::Result<()> {
    let storage = node.storage();
    storage.query(
        &hash_key(storage.domain(), "data", messages),
        "".."\u{10FFFF}",
        &mut |item| {
            let id = *item.value().id();
            if id != *messages
                && shown.insert(id)
                && let Ok(Record::Object(object)) = read::<Record>(item.value().submission())
                && let Ok(message) = serde_json::from_str::<Message>(object.payload())
            {
                let at = object.signed_at().to_string();
                let at = at.get(11..19).unwrap_or(&at);
                println!("[{at}] {}: {}", message.name, message.text);
            }
            Ok(Flow::Continue)
        },
    )
}

/// Writes a message, as this machine's Node, in the Messages Sequence.
fn say(
    node: &Node,
    signer: &dyn NodeSigner,
    name: &str,
    author: &BruceId,
    sc: BruceId,
    messages: BruceId,
    text: &str,
) -> anyhow::Result<()> {
    let now = node.now()?;
    let signed_at = signer.signing_time(now)?;
    let id = node.next_id()?;
    let record = Record::Object(
        Object::builder()
            .with_id(id)
            .with_object_id(id)
            .with_predecessors(Vec::<BruceId>::new())
            .with_sequence(messages)
            .with_security_context(sc)
            .with_author(*author)
            .with_sort_key(signed_at.to_string())
            .with_signed_at(signed_at)
            .with_content_type("application/json")
            .with_payload(serde_json::to_string(&Message {
                name: name.to_string(),
                text: text.to_string(),
            })?)
            .build()?,
    );
    admitted(
        node.perimeter()
            .admit(&submit(&record, signer)?, "data", &SortKey::Application, now)?,
    )
}

/// The Owner's dialog for adding a machine (domains.md Section 2.7): lists the machines waiting, or adds the one
/// chosen, step by step, each step shown as it happens; `c` cancels at any step, with a warning, once anything was
/// written, of what cancelling deletes.
fn add(
    node: &Node,
    settings: &Settings,
    keys: &PassphraseKeyStore,
    choice: &str,
    typed: &Receiver<String>,
    peers: &Mutex<Vec<TrustedNode>>,
    dir: &Path,
) -> anyhow::Result<()> {
    let Some((owner, owner_key)) = settings.owner else {
        bail!("only an Owner may add a machine, and this machine holds no Owner's Key");
    };
    let waiting: Vec<_> = browse(BROWSE_FOR)?
        .into_iter()
        .filter(|found| found.is_waiting())
        .collect();
    if choice.is_empty() {
        if waiting.is_empty() {
            println!("No machine is waiting to join.");
        }
        for (n, found) in waiting.iter().enumerate() {
            println!("  {}: {} at {}", n + 1, found.name, found.url);
        }
        println!("Type /add <number> to add one.");
        return Ok(());
    }
    let n: usize = choice.parse().context("/add takes the number of a machine waiting")?;
    let found = waiting
        .get(n.wrapping_sub(1))
        .context("No machine has that number; type /add to list them")?;

    let client = WaitingClient::new(&found.url);
    let hello = client.hello()?;
    let code = hello.code();
    println!("Adding {} as a full Node of this Domain.", hello.name);
    println!("Check that {} shows the code {code}.", hello.name);
    print!("Does it? [y/n] ");
    std::io::stdout().flush()?;
    if !typed.recv()?.trim().eq_ignore_ascii_case("y") {
        println!("Not added.");
        return Ok(());
    }

    let owner_signer = keys.signer(&owner_key)?;
    println!("Writing {}'s records...", hello.name);
    let admitted = match joining::admit(
        node,
        &owner,
        &owner_signer,
        &hello,
        &found.url,
        &Role::Full,
        node.now()?,
    ) {
        Ok(admitted) => admitted,
        Err(error) => {
            if let Some(partial) = error.downcast_ref::<joining::AdmitError>() {
                println!("Adding stopped part way; removing what was written.");
                joining::remove(node, &owner, &owner_signer, &partial.admitted, node.now()?)?;
            }
            return Err(error);
        }
    };
    let my_url = format!("http://{}:{}", local_address(&found.url)?, settings.port);
    let offer = joining::offer(
        node,
        &admitted,
        &settings.name,
        &code,
        vec![TrustedNode {
            node: settings.node,
            url: my_url,
        }],
    )?;
    println!(
        "Telling {} its Domain. Confirm on {}; type c here to cancel.",
        hello.name, hello.name
    );
    client.offer(&offer)?;

    let mut last = None;
    let mut since = Instant::now();
    loop {
        if let Ok(line) = typed.try_recv()
            && line.trim().eq_ignore_ascii_case("c")
            && cancel(node, &owner, &owner_signer, &admitted, &client, typed)?
        {
            return Ok(());
        }
        let progress = client.progress().ok();
        if progress != last {
            since = Instant::now();
            match &progress {
                Some(Progress::Confirming) => println!("Waiting for you to confirm on {}...", hello.name),
                Some(Progress::Seeding) => println!("{} is fetching the Domain's first records...", hello.name),
                Some(Progress::Copying { granted: false, .. }) => {
                    println!("{} is copying; waiting for its ID block...", hello.name)
                }
                Some(Progress::Copying { granted: true, .. }) => {
                    println!("{} has joined and is catching up.", hello.name);
                    let mut peers = peers.lock().map_err(|_| anyhow!("poisoned"))?;
                    peers.push(TrustedNode {
                        node: admitted.node,
                        url: found.url.clone(),
                    });
                    let mut saved = settings.clone();
                    saved.peers = peers.clone();
                    saved.save(dir)?;
                    return Ok(());
                }
                Some(Progress::Refused) => {
                    println!("{} refused. Removing what was written.", hello.name);
                    joining::remove(node, &owner, &owner_signer, &admitted, node.now()?)?;
                    let _ = client.forget();
                    return Ok(());
                }
                Some(Progress::Failed { reason }) => {
                    println!("{} could not join: {reason}", hello.name);
                    println!("Removing what was written.");
                    joining::remove(node, &owner, &owner_signer, &admitted, node.now()?)?;
                    let _ = client.forget();
                    return Ok(());
                }
                Some(Progress::Waiting) | None => {}
            }
            last = progress;
        }
        if since.elapsed() > STEP_PATIENCE {
            println!("Still waiting for {}; type c to cancel.", hello.name);
            since = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Cancels adding a machine, saying whether it did: warns, once anything was written, that part of the work is done
/// and cancelling deletes it, and asks whether to delete it or carry on joining.
fn cancel(
    node: &Node,
    owner: &BruceId,
    owner_signer: &dyn Signer,
    admitted: &Admitted,
    client: &WaitingClient,
    typed: &Receiver<String>,
) -> anyhow::Result<bool> {
    if admitted.anything() {
        println!("Part of the work is done: {}.", admitted.done().join(", "));
        print!("Cancelling now deletes it. Delete it, or carry on joining? [d = delete / j = carry on joining] ");
        std::io::stdout().flush()?;
        if !typed.recv()?.trim().eq_ignore_ascii_case("d") {
            println!("Carrying on; type c to cancel.");
            return Ok(false);
        }
        println!("Deleting what was done...");
        joining::remove(node, owner, owner_signer, admitted, node.now()?)?;
        println!("Deleted.");
    }
    let _ = client.forget();
    Ok(true)
}

/// This machine's address on the network the machine at `url` is on, which it gives as the Trusted Node to fetch from.
fn local_address(url: &str) -> anyhow::Result<std::net::IpAddr> {
    let host = url
        .trim_start_matches("http://")
        .split(['/', ':'])
        .next()
        .context("The machine's address has no host")?;
    let socket = std::net::UdpSocket::bind("0.0.0.0:0")?;
    socket.connect((host, 9))?;
    Ok(socket.local_addr()?.ip())
}
