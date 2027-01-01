//! A chat in the terminal between machines on one network, each a Node of one Domain: a test of bruce-db with a real
//! application, before Bruce's Smart Home moves onto it. Each line typed is a message, a record in the Domain's Chat
//! SC, written by the machine's Node, and reaches the other machines by Replication. No encryption: it tests joining,
//! the feed and the Full Copy, not protection.
//!
//! - `chat found --dir <dir> --name <your name>` founds a Domain on this machine, with you as its Owner, and a Chat SC
//!   every Node of the Domain may read and write, then chats.
//! - `chat join --dir <dir> --name <this machine's name>` waits to be added, advertising itself by mDNS and showing a
//!   code; on the Owner's machine, `/scan` lists the machines waiting and `/add <n>` adds one, as domains.md Section
//!   2.7 says.
//! - `chat run --dir <dir>` chats again, after a restart.
//!
//! In the chat: a line is a message; `/scan` lists the machines waiting to join and `/add <n>` adds the one numbered n
//! in that list, or `/add <address>[:<port>]` the one at that address, for one mDNS does not reach; `/peers` lists the
//! Nodes this one replicates with; `/quit` ends it. Messages are shown as they arrive, by following the Messages
//! Sequence in the Node's store ([`Node::follow`]). Run it with
//! `cargo run --example chat --features cli,http,mdns -- found --dir /tmp/alice --name Alice`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow, bail, ensure};
use bruce_db::bruce_id::BruceId;
use bruce_db::founding::{Founding, FoundingIds, found, store_founded};
use bruce_db::http::{HttpServer, WaitingClient, copier, fetch_joining, waiting_fetcher};
use bruce_db::index::Index;
use bruce_db::joining::{self, Admitted, Progress, Role, TrustedNode, Waiting};
use bruce_db::keystore::{Argon2Costs, PassphraseKeyStore};
use bruce_db::mdns::{Advertised, Advertiser, Found, browse, instance_name};
use bruce_db::node::{Followed, Following, Node, Pace};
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

/// How the chat pulls from each peer: each pull held by the peer for up to 25 seconds until there is something new,
/// so that a message reaches the other machines within a round trip of being written, since people are watching
/// (replication.md Section 3.5).
const PACE: Pace = Pace {
    wait: Duration::from_secs(25),
    interval: Duration::ZERO,
};

/// How a joining Node pulls until its sub-Block is granted: without waiting, once a second, so that it tells the
/// Owner's dialog after each pull how far it got.
const JOINING_PACE: Pace = Pace {
    wait: Duration::ZERO,
    interval: Duration::from_secs(1),
};

/// How often a Node tends itself: grants sub-Blocks as the sequencer, asks for more, retries what it held aside.
const TEND_EVERY: Duration = Duration::from_secs(5);

/// How long the chat's follower of the Messages Sequence waits for a message before it asks again: it is answered at
/// once when one arrives, so this only bounds how long it waits on nothing.
const FOLLOW_WAIT: Duration = Duration::from_secs(30);

/// The port a chat serves on unless told otherwise, and the one `/add` assumes for an address given without one.
const DEFAULT_PORT: u16 = 7171;

/// How long `/scan` listens for machines waiting to join.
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
        #[arg(long, default_value_t = DEFAULT_PORT)]
        port: u16,
    },
    /// Waits to be added to a Domain by its Owner, then chats.
    Join {
        #[arg(long)]
        dir: PathBuf,
        /// This machine's name, which it shows the Owner and its messages give.
        #[arg(long)]
        name: String,
        #[arg(long, default_value_t = DEFAULT_PORT)]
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

/// What the chat's main thread waits for, from the one channel it waits on: so that it wakes as soon as there is
/// something to do, a line typed or a message arrived, and does nothing between.
enum Event {
    /// A line typed.
    Typed(String),
    /// No more lines will be typed, as at the end of a script's input.
    Ended,
    /// A message which arrived, as it is to be shown.
    Message(String),
    /// The Chat SC and its Messages Sequence, found once a joining Node's copy brought them.
    Chat((BruceId, BruceId)),
}

/// The chat's input: the channel its main thread waits on, fed by a thread reading what is typed and one following
/// the Messages Sequence, and the events put aside by a question, which wants only lines typed, for the main thread
/// to take next.
struct Input {
    events: Receiver<Event>,
    sender: Sender<Event>,
    aside: RefCell<VecDeque<Event>>,
}

impl Input {
    /// The next event, waiting for one.
    fn next(&self) -> Event {
        if let Some(event) = self.aside.borrow_mut().pop_front() {
            return event;
        }
        self.events.recv().unwrap_or(Event::Ended)
    }

    /// The next line typed, waiting for one, showing each message which arrives meanwhile; `None` when no more lines
    /// will be typed.
    fn typed(&self) -> Option<String> {
        if self.aside.borrow().iter().any(|event| matches!(event, Event::Ended)) {
            return None;
        }
        loop {
            match self.events.recv().unwrap_or(Event::Ended) {
                Event::Typed(line) => return Some(line),
                Event::Ended => {
                    self.aside.borrow_mut().push_back(Event::Ended);
                    return None;
                }
                Event::Message(line) => println!("{line}"),
                chat @ Event::Chat(_) => self.aside.borrow_mut().push_back(chat),
            }
        }
    }

    /// A line typed already, without waiting, showing each message which arrived meanwhile.
    fn typed_now(&self) -> Option<String> {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Typed(line) => return Some(line),
                Event::Message(line) => println!("{line}"),
                other => self.aside.borrow_mut().push_back(other),
            }
        }
        None
    }
}

/// Asks a question and waits for one of the answers offered, ignoring case, and gives it in lower case. Anything typed
/// before the question was asked, e.g. Return pressed while waiting, is thrown away, so that it cannot answer a
/// question nobody had seen; any other answer asks again, as does a message shown meanwhile. With no more input, e.g.
/// the end of a script's, the answer is the last offered, which is always the one that changes nothing.
fn ask(input: &Input, question: &str, answers: &[&str]) -> anyhow::Result<String> {
    while input.typed_now().is_some() {}
    loop {
        print!("{question} [{}] ", answers.join("/"));
        std::io::stdout().flush()?;
        let Some(line) = input.typed() else {
            return Ok(answers.last().copied().unwrap_or_default().to_string());
        };
        let line = line.trim().to_lowercase();
        if answers.contains(&line.as_str()) {
            return Ok(line);
        }
    }
}

/// The chat's input, with a thread of its own reading the lines typed, so that the chat shows messages while it waits
/// for one.
fn lines() -> Input {
    let (sender, events) = std::sync::mpsc::channel();
    let typed = sender.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if typed.send(Event::Typed(line)).is_err() {
                return;
            }
        }
        let _ = typed.send(Event::Ended);
    });
    Input {
        events,
        sender,
        aside: RefCell::new(VecDeque::new()),
    }
}

/// Waits to be added to a Domain: advertises itself, answers the Owner's application, shows the code once it is offered
/// a Domain and asks its user to confirm, waits for the Owner's application to write its records and fetches its first
/// records from the Trusted Node, then begins its store and chats, telling the Owner's dialog how far it got.
fn join_chat(dir: &Path, name: &str, port: u16) -> anyhow::Result<()> {
    let server = HttpServer::bind(&format!("0.0.0.0:{port}"))?;
    let mut keys = unlock(dir, true)?;
    let waiting = Waiting::new(name)?;
    let mut advertiser = Advertiser::new(&instance_name(name)?, port)?;
    advertiser.advertise(&Advertised::Waiting { name: name.to_string() })?;
    println!("Waiting to join a Domain as {name}.");
    println!("On the Owner's machine, type /scan in the chat, then /add with this machine's number.");
    let input = lines();

    let stop = AtomicBool::new(false);
    let (offer, records) = std::thread::scope(|scope| -> anyhow::Result<(joining::Offer, joining::JoiningRecords)> {
        scope.spawn(|| server.serve_with(|request| joining::handle(Some(&waiting), None, request), &stop));
        let answer = loop {
            match waiting.pending() {
                Ok(Some((offer, code))) => {
                    println!();
                    println!(
                        "{} offers to add this machine to {} as a Node.",
                        offer.owner_name,
                        offer.domain_name.as_deref().unwrap_or("their Domain")
                    );
                    println!("The code is {code}: check that the Owner's screen shows the same.");
                    let yes = ask(&input, "Join?", &["y", "n"])? == "y";
                    let offer = match waiting.confirm(&code, yes) {
                        Ok(Some(offer)) => offer,
                        Ok(None) => {
                            println!("Refused. Waiting again.");
                            continue;
                        }
                        Err(_) => {
                            println!("The Owner withdrew that offer. Waiting again.");
                            continue;
                        }
                    };
                    let Some(trusted) = offer.trusted.first() else {
                        break Err(anyhow!("The offer names no Trusted Node"));
                    };
                    println!("Fetching the Domain's first records from {}...", trusted.url);
                    let signer = waiting.signer(offer.key);
                    match waiting.wait_for_records(|| fetch_joining(&trusted.url, offer.domain, &signer, now)) {
                        Ok(Some(records)) => break Ok((offer, records)),
                        Ok(None) => println!("The Owner cancelled. Waiting again."),
                        Err(error) => break Err(error),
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

    // Joining: the Key, under the ID the Owner gave it, and the store, begun from the first records.
    let result = (|| -> anyhow::Result<Settings> {
        keys.add(offer.key, offer.node, None, waiting.seed())?;
        let trusted = offer.trusted.first().context("The offer names no Trusted Node")?;
        let signer = MonotonicSigner::new(keys.signer(&offer.key)?);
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
    chat(dir, settings, &keys, Some(&waiting), input)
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

/// Chats: serves this Node, tends it, pulls from each peer, shows each message once, as it arrives, and writes each
/// line typed. Lines typed come from the input given, whose one thread reads them, so that none is lost between
/// joining and chatting.
fn chat(
    dir: &Path,
    mut settings: Settings,
    keys: &PassphraseKeyStore,
    waiting: Option<&Waiting>,
    input: Input,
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
        "Chatting as {} on port {}. Type a message, /scan, /add <n or address>, /peers or /quit.",
        settings.name, settings.port
    );

    std::thread::scope(|scope| -> anyhow::Result<()> {
        scope.spawn(|| server.serve_with(|request| joining::handle(waiting, Some(&node), request), &stop));
        scope.spawn(|| node.run(TEND_EVERY, &stop));
        scope.spawn(|| pull_loop(&node, &signer, &settings.domain, &peers, waiting, &stop));
        let (known, sender) = (settings.chat, input.sender.clone());
        let node = &node;
        scope.spawn(move || follow_messages(node, known, &sender));

        let mut ids = settings.chat;
        let mut scanned: Vec<Found> = Vec::new();
        let result: anyhow::Result<()> = loop {
            let line = match input.next() {
                Event::Typed(line) => line,
                Event::Ended => break Ok(()),
                Event::Message(line) => {
                    println!("{line}");
                    continue;
                }
                Event::Chat(found) => {
                    settings.chat = Some(found);
                    settings.peers = peers.lock().map_err(|_| anyhow!("poisoned"))?.clone();
                    settings.save(dir)?;
                    ids = Some(found);
                    continue;
                }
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
            } else if line == "/scan" {
                match scan() {
                    Ok(found) => scanned = found,
                    Err(error) => println!("Unable to scan: {error:#}"),
                }
            } else if let Some(rest) = line.strip_prefix("/add") {
                let rest = rest.trim();
                let chosen = match rest.parse::<usize>() {
                    Ok(n) => scanned.get(n.wrapping_sub(1)).cloned(),
                    Err(_) if rest.is_empty() => None,
                    Err(_) => match at_address(rest) {
                        Ok(found) => Some(found),
                        Err(error) => {
                            println!("{error:#}");
                            continue;
                        }
                    },
                };
                match chosen {
                    Some(found) => {
                        if let Err(error) = add(node, &settings, keys, &found, &input, &peers, dir) {
                            println!("Adding failed: {error:#}");
                        }
                    }
                    None if scanned.is_empty() => println!(
                        "Type /scan to find the machines waiting to join, then /add <number> to add one; or /add \
                         <address>[:<port>] for one /scan does not find."
                    ),
                    None => println!("Type /add with a number from the last /scan's list, or /scan to scan again."),
                }
            } else if let Some((sc, messages)) = ids {
                if let Err(error) = say(node, &signer, &settings.name, &settings.node, sc, messages, line) {
                    println!("Not sent: {error:#}");
                }
            } else {
                println!("Not sent: this Node has not copied the chat yet.");
            }
        };
        stop.store(true, Ordering::Relaxed);
        // The Node answers the pulls it holds and takes no more of its own pulls' records, so that the chat ends at
        // once, without waiting for the pulls its peers hold, which may be up to [`PACE`]'s wait.
        if let Err(error) = node.close() {
            eprintln!("chat: Unable to close the Node: {error:#}");
        }
        if let Err(error) = &result {
            eprintln!("chat: {error:#}");
            std::process::exit(1);
        }
        std::process::exit(0)
    })
}

/// Pulls from each peer on a thread of its own, at the chat's [`PACE`], starting a thread for each peer as it is added,
/// until `stop` is set.
fn pull_loop(
    node: &Node,
    signer: &(dyn Signer + Sync),
    domain: &BruceId,
    peers: &Mutex<Vec<TrustedNode>>,
    waiting: Option<&Waiting>,
    stop: &AtomicBool,
) {
    std::thread::scope(|scope| {
        let mut pulling = HashSet::new();
        while !stop.load(Ordering::Relaxed) {
            let list = peers.lock().map(|peers| peers.clone()).unwrap_or_default();
            for peer in list {
                if pulling.insert(peer.node) {
                    scope.spawn(move || pull_peer(node, signer, domain, peer, waiting, stop));
                }
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    });
}

/// Pulls from one peer until `stop` is set, with a Full Copy first where the Node has no Cursor of it, and while this
/// Node joins, without waiting, telling the Owner's dialog how far it got after each pull, until its sub-Block is
/// granted; then at the chat's [`PACE`], each pull held by the peer until there is something new.
fn pull_peer(
    node: &Node,
    signer: &(dyn Signer + Sync),
    domain: &BruceId,
    peer: TrustedNode,
    waiting: Option<&Waiting>,
    stop: &AtomicBool,
) {
    let mut failing = false;
    let mut still_joining = waiting.is_some();
    while !stop.load(Ordering::Relaxed) {
        let pace = if still_joining { JOINING_PACE } else { PACE };
        let started = Instant::now();
        let result = now().and_then(|now| {
            node.replicate(
                &peer.node,
                waiting_fetcher(&peer.url, *domain, signer, 1000, pace.wait, now_fn),
                copier(&peer.url, *domain, signer, 1000, now_fn),
                now,
            )
        });
        match &result {
            Ok(received) => {
                if failing {
                    failing = false;
                    eprintln!("(reaching {} again)", peer.url);
                }
                if let Some(waiting) = waiting.filter(|_| still_joining)
                    && let Ok(progress) = joining::copying(node, received.stored)
                {
                    still_joining = !matches!(progress, Progress::Copying { granted: true, .. });
                    let _ = waiting.set_progress(progress);
                }
            }
            Err(error) => {
                if !failing && !node.is_closed() {
                    failing = true;
                    eprintln!("(unable to pull from {}: {error:#})", peer.url);
                }
            }
        }
        let pause = pace.next(started.elapsed(), &result);
        let resume = Instant::now() + pause;
        while !stop.load(Ordering::Relaxed) && Instant::now() < resume {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn now_fn() -> anyhow::Result<Time> {
    now()
}

/// Follows the Messages Sequence in the Node's store, once the chat's SC is known, and sends each message as it
/// arrives, once, to the chat's main thread: first those the store holds, then each one which arrives, held by
/// [`Node::follow`] until one does, so that nothing is read again and nothing waits for a poll. A joining Node first
/// waits for its copy to bring the chat, and says so when it has.
fn follow_messages(node: &Node, known: Option<(BruceId, BruceId)>, sender: &Sender<Event>) {
    let report = |error: anyhow::Error| eprintln!("(unable to show messages: {error:#})");
    // Taken before the store is read, so that nothing which arrives meanwhile is missed.
    let mut cursor = match node.following_from_now() {
        Ok(cursor) => cursor,
        Err(error) => return report(error),
    };
    let mut ids = known;
    while ids.is_none() {
        if node.is_closed() {
            return;
        }
        let seen = node.storage().grown().times();
        match chat_ids(node) {
            Ok(Some(found)) => {
                ids = Some(found);
                if sender.send(Event::Chat(found)).is_err() {
                    return;
                }
            }
            Ok(None) => node.storage().grown().wait(seen, Duration::from_secs(1)),
            Err(error) => return report(error),
        }
    }
    let Some((_, messages)) = ids else { return };
    let mut shown = HashSet::new();
    let send = |items: Vec<bruce_db::records::Item>, shown: &mut HashSet<BruceId>| {
        items
            .iter()
            .filter(|item| *item.value().id() != messages && shown.insert(*item.value().id()))
            .filter_map(message_line)
            .all(|line| sender.send(Event::Message(line)).is_ok())
    };
    let mut failing = false;
    loop {
        if !send(stored_messages(node, &messages).unwrap_or_default(), &mut shown) {
            return;
        }
        loop {
            if node.is_closed() {
                return;
            }
            match node.follow(&Following::Sequence(messages), &cursor, 256, FOLLOW_WAIT) {
                Ok(Followed::Records { records, cursor: next }) => {
                    failing = false;
                    cursor = next;
                    if !send(records, &mut shown) {
                        return;
                    }
                }
                // The Journal no longer reaches the Cursor: read the Sequence again, from a Cursor taken first.
                Ok(Followed::TooFarBehind) => match node.following_from_now() {
                    Ok(now) => {
                        cursor = now;
                        break;
                    }
                    Err(error) => return report(error),
                },
                Err(error) => {
                    if !failing {
                        failing = true;
                        report(error);
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        }
    }
}

/// Every record of the Messages Sequence the store holds, in its order.
fn stored_messages(node: &Node, messages: &BruceId) -> anyhow::Result<Vec<bruce_db::records::Item>> {
    let storage = node.storage();
    let mut items = Vec::new();
    storage.query(
        &hash_key(storage.domain(), "data", messages),
        "".."\u{10FFFF}",
        &mut |item| {
            items.push(item);
            Ok(Flow::Continue)
        },
    )?;
    Ok(items)
}

/// A message, as the chat shows it: the time it was written, who by, and what, or `None` for a record which is not
/// one.
fn message_line(item: &bruce_db::records::Item) -> Option<String> {
    let Ok(Record::Object(object)) = read::<Record>(item.value().submission()) else {
        return None;
    };
    let message = serde_json::from_str::<Message>(object.payload()).ok()?;
    let at = object.signed_at().to_string();
    let at = at.get(11..19).unwrap_or(&at).to_string();
    Some(format!("[{at}] {}: {}", message.name, message.text))
}

/// A machine waiting to join at the address given, for one which mDNS does not reach, as on another network: an IP
/// address or a host name, with a port after a colon, or [`DEFAULT_PORT`]; an IPv6 address with a port in brackets,
/// `[::1]:7171`. Its name is learnt when it is asked for its code.
fn at_address(text: &str) -> anyhow::Result<Found> {
    let authority = if let Ok(address) = text.parse::<std::net::SocketAddr>() {
        address.to_string()
    } else if let Ok(ip) = text.parse::<std::net::IpAddr>() {
        std::net::SocketAddr::new(ip, DEFAULT_PORT).to_string()
    } else {
        ensure!(
            !text.is_empty() && !text.contains(['/', '?', '#', '@', ' ', '[', ']']),
            "{text} is not an address; /add takes the number of a machine from /scan, or an address with an \
             optional :port"
        );
        match text.rsplit_once(':') {
            Some((host, port)) => {
                let port: u16 = port.parse().with_context(|| format!("{port} is not a port"))?;
                format!("{host}:{port}")
            }
            None => format!("{text}:{DEFAULT_PORT}"),
        }
    };
    Ok(Found {
        instance: text.to_string(),
        name: text.to_string(),
        domain: None,
        url: format!("http://{authority}"),
    })
}

/// The machines waiting to join on the local network, listed with the numbers `/add` takes.
fn scan() -> anyhow::Result<Vec<Found>> {
    let waiting: Vec<Found> = browse(BROWSE_FOR)?
        .into_iter()
        .filter(|found| found.is_waiting())
        .collect();
    if waiting.is_empty() {
        println!("No machine is waiting to join.");
    } else {
        for (n, found) in waiting.iter().enumerate() {
            println!("  {}: {} at {}", n + 1, found.name, found.url);
        }
        println!("Type /add <number> to add one.");
    }
    Ok(waiting)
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

/// The Owner's dialog for adding a machine found by `/scan` (domains.md Section 2.7), step by step, each step shown as
/// it happens; `c` cancels at any step, with a warning, once anything was written, of what cancelling deletes.
fn add(
    node: &Node,
    settings: &Settings,
    keys: &PassphraseKeyStore,
    found: &Found,
    input: &Input,
    peers: &Mutex<Vec<TrustedNode>>,
    dir: &Path,
) -> anyhow::Result<()> {
    let Some((owner, owner_key)) = settings.owner else {
        bail!("only an Owner may add a machine, and this machine holds no Owner's Key");
    };
    let client = WaitingClient::new(&found.url);
    let hello = client
        .hello()
        .context("The machine does not answer; type /scan to see whether it is still waiting")?;
    let owner_signer = keys.signer(&owner_key)?;
    let mut admitted = Admitted::new(node)?;
    let my_url = format!("http://{}:{}", local_address(&found.url)?, settings.port);
    let offer = joining::offer(
        node,
        &admitted,
        &owner,
        &settings.name,
        &owner_signer,
        vec![TrustedNode {
            node: settings.node,
            url: my_url,
        }],
    )?;
    println!("Offering {} this Domain, as a full Node...", hello.name);
    let code = client.offer(&hello, &offer)?;
    println!("Check that {} shows the code {code}.", hello.name);
    if ask(input, "Does it?", &["y", "n"])? != "y" {
        println!("Not added.");
        let _ = client.forget(&owner_signer, node.now()?);
        return Ok(());
    }

    println!("Writing {}'s records...", hello.name);
    if let Err(error) = joining::admit(
        node,
        &owner,
        &owner_signer,
        &hello,
        &found.url,
        &Role::Full,
        node.now()?,
        &mut admitted,
    ) {
        if admitted.anything() {
            println!("Adding stopped part way; removing what was written.");
            joining::remove(node, &owner, &owner_signer, &admitted, node.now()?)?;
        }
        let _ = client.forget(&owner_signer, node.now()?);
        return Err(error);
    }
    println!("Confirm on {}; type c here to cancel.", hello.name);

    let mut last = None;
    let mut since = Instant::now();
    loop {
        if let Some(line) = input.typed_now()
            && line.trim().eq_ignore_ascii_case("c")
            && cancel(node, &owner, &owner_signer, &admitted, &client, input)?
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
                    let _ = client.forget(&owner_signer, node.now()?);
                    return Ok(());
                }
                Some(Progress::Failed { reason }) => {
                    println!("{} could not join: {reason}", hello.name);
                    println!("Removing what was written.");
                    joining::remove(node, &owner, &owner_signer, &admitted, node.now()?)?;
                    let _ = client.forget(&owner_signer, node.now()?);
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
    input: &Input,
) -> anyhow::Result<bool> {
    if admitted.anything() {
        println!("Part of the work is done: {}.", admitted.done().join(", "));
        println!("Cancelling now deletes it: d deletes it, j carries on joining.");
        if ask(input, "Delete it, or carry on joining?", &["d", "j"])? != "d" {
            println!("Carrying on; type c to cancel.");
            return Ok(false);
        }
        println!("Deleting what was done...");
        joining::remove(node, owner, owner_signer, admitted, node.now()?)?;
        println!("Deleted.");
    }
    let _ = client.forget(owner_signer, node.now()?);
    Ok(true)
}

/// This machine's address on the network the machine at `url` is on, which it gives as the Trusted Node to fetch from.
fn local_address(url: &str) -> anyhow::Result<std::net::IpAddr> {
    let authority = url.trim_start_matches("http://");
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next(),
        None => authority.split(['/', ':']).next(),
    }
    .context("The machine's address has no host")?;
    let socket = std::net::UdpSocket::bind(if host.contains(':') { "[::]:0" } else { "0.0.0.0:0" })?;
    socket.connect((host, 9))?;
    Ok(socket.local_addr()?.ip())
}
