//! bruce-db's command line: founds trial stores, and lists and checks what a store holds.
//!
//! A trial is a directory holding a Key Store, `keys.cose`, with the founder's Device key and the founding Node's key,
//! and a store, `store/<Domain ID>/`. Trials are made in local files and thrown away; nothing here publishes anything.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail, ensure};
use bruce_db::founding::{Founding, FoundingIds, found};
use bruce_db::index::Index;
use bruce_db::keystore::{Argon2Costs, PassphraseKeyStore};
use bruce_db::record::{KeyMap, check, read};
use bruce_db::records::{StoredRecord, Submission};
use bruce_db::scalars::Time;
use bruce_db::storage::{FileStorage, Flow};
use bruce_graphql::bruce_id::BruceId;
use clap::{Parser, Subcommand};

/// bruce-db: found trial stores, and list and check what a store holds.
#[derive(Parser)]
#[command(version)]
struct Command {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Founds a trial Registry Domain, 1-000-000-000, in a new directory: a Key Store and a store.
    FoundRegistry {
        /// The trial's directory, which must not exist yet or be empty.
        #[arg(long)]
        dir: PathBuf,
        /// The founder's name.
        #[arg(long)]
        founder: String,
        /// The name of the founder's Device, this machine.
        #[arg(long)]
        device: String,
        /// A start date earlier than the Founding, RFC 3339 in UTC, from which its records are in force.
        #[arg(long)]
        since: Option<String>,
        /// The environment variable holding the Key Store's passphrase; asked for if absent.
        #[arg(long)]
        passphrase_env: Option<String>,
    },
    /// Lists every Sequence of a trial's store, and each record's sort key.
    List {
        /// The trial's directory.
        #[arg(long)]
        dir: PathBuf,
    },
    /// Checks every record of a trial's store: its Content Hash, its Author's signature and its Notarisations.
    Check {
        /// The trial's directory.
        #[arg(long)]
        dir: PathBuf,
    },
}

fn main() {
    if let Err(error) = run(Command::parse()) {
        eprintln!("bruce-db: {error:#}");
        std::process::exit(1);
    }
}

fn run(command: Command) -> anyhow::Result<()> {
    match command.action {
        Action::FoundRegistry {
            dir,
            founder,
            device,
            since,
            passphrase_env,
        } => found_registry(&dir, &founder, &device, since.as_deref(), passphrase_env.as_deref()),
        Action::List { dir } => list(&dir),
        Action::Check { dir } => check_all(&dir),
    }
}

/// The passphrase, from the environment variable named, or asked for, twice when it is new.
fn passphrase(env: Option<&str>, new: bool) -> anyhow::Result<String> {
    if let Some(name) = env {
        return std::env::var(name).with_context(|| format!("The environment variable {name} is not set"));
    }
    let first = rpassword::prompt_password("Key Store passphrase: ").context("Unable to read the passphrase")?;
    if new {
        let again = rpassword::prompt_password("Again: ").context("Unable to read the passphrase")?;
        ensure!(first == again, "The two passphrases differ");
    }
    Ok(first)
}

fn found_registry(
    dir: &Path,
    founder: &str,
    device: &str,
    since: Option<&str>,
    passphrase_env: Option<&str>,
) -> anyhow::Result<()> {
    if dir.exists() {
        ensure!(
            std::fs::read_dir(dir)?.next().is_none(),
            "{} is not empty; a trial is founded in a new directory",
            dir.display()
        );
    }
    std::fs::create_dir_all(dir)?;
    let since = since
        .map(Time::parse)
        .transpose()
        .map_err(|error| anyhow::anyhow!("The start date: {error}"))?;
    let now = Time::new(time::OffsetDateTime::now_utc().replace_nanosecond(0)?).context("The clock is not in UTC")?;
    let founding = Founding::registry(founder, device, since, now)?;
    let ids = FoundingIds::new(founding.first, founding.sub_block_first)?;

    let passphrase = passphrase(passphrase_env, true)?;
    let mut keys = PassphraseKeyStore::create(&dir.join("keys.cose"), &passphrase, Argon2Costs::RECOMMENDED)?;
    keys.generate(ids.founder_key, ids.owner, Some(ids.device))?;
    keys.generate(ids.node_key, ids.node, None)?;
    let founded = found(
        &founding,
        &ids,
        &keys.signer(&ids.founder_key)?,
        &keys.signer(&ids.node_key)?,
    )?;

    let storage = FileStorage::open(&dir.join("store"), &ids.domain)?;
    for record in &founded.records {
        storage.put(record, None)?;
    }
    println!(
        "Founded the Registry Domain {} in {}",
        short(&ids.domain),
        dir.display()
    );
    println!(
        "  Owner {}, Root SC {}, Node {}",
        short(&ids.owner),
        short(&ids.root_sc),
        short(&ids.node)
    );
    println!(
        "  {} records; Key Store {}",
        founded.records.len(),
        dir.join("keys.cose").display()
    );
    Ok(())
}

/// The ID in its Short form where it has one, as people read IDs, or else its Canonical form.
fn short(id: &BruceId) -> String {
    id.short().unwrap_or_else(|| id.canonical())
}

/// What a hash key names, for people: the Kind, and the index and its owner, or the Sequence's ID.
fn describe(hash_key: &str) -> String {
    let mut parts = hash_key.splitn(3, '/');
    let (Some(domain), Some(kind), Some(sequence)) = (parts.next(), parts.next(), parts.next()) else {
        return hash_key.to_string();
    };
    let domain = BruceId::parse_str(domain)
        .map(|id| short(&id))
        .unwrap_or_else(|_| domain.to_string());
    match BruceId::parse_str(sequence).ok().as_ref().and_then(Index::of_sequence) {
        Some((index, owner)) => format!("{domain} {kind}: {} of {}", index.name(), short(&owner)),
        None => format!("{domain} {kind}: Sequence {sequence}"),
    }
}

/// The trial's store: the one Domain in its store directory.
fn open_store(dir: &Path) -> anyhow::Result<FileStorage> {
    let root = dir.join("store");
    let domains = FileStorage::domains(&root)?;
    let [domain] = domains.as_slice() else {
        bail!("{} holds {} Domains' stores, not one", root.display(), domains.len());
    };
    FileStorage::open(&root, domain)
}

/// Every record of the store, by hash key.
fn records(storage: &FileStorage) -> anyhow::Result<Vec<(String, Vec<StoredRecord>)>> {
    let mut all = Vec::new();
    for hash_key in storage.hash_keys()? {
        let mut records = Vec::new();
        storage.query(&hash_key, "".."\u{10FFFF}", &mut |record| {
            records.push(record);
            Ok(Flow::Continue)
        })?;
        all.push((hash_key, records));
    }
    Ok(all)
}

fn list(dir: &Path) -> anyhow::Result<()> {
    for (hash_key, records) in records(&open_store(dir)?)? {
        println!("{}", describe(&hash_key));
        for record in records {
            let author = read::<Submission>(record.value().submission())
                .map(|submission| short(submission.author()))
                .unwrap_or_else(|error| format!("unreadable: {error:#}"));
            println!("    {:<28} by {author}", record.sort_key());
        }
    }
    Ok(())
}

fn check_all(dir: &Path) -> anyhow::Result<()> {
    let all = records(&open_store(dir)?)?;
    let keys = KeyMap::from_records(all.iter().flat_map(|(_, records)| records));
    let (mut good, mut bad) = (0, 0);
    for (hash_key, records) in &all {
        for record in records {
            match check(record, &keys) {
                Ok(_) => good += 1,
                Err(error) => {
                    bad += 1;
                    println!("FAILED {} {}: {error:#}", describe(hash_key), record.sort_key());
                }
            }
        }
    }
    println!("{good} records check, {bad} fail, against {} Keys", keys.0.len());
    ensure!(bad == 0, "{bad} records failed their check");
    Ok(())
}
