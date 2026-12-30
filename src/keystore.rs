//! The Key Store (protection.md Section 4.6): where a machine keeps its private keys, its Device's and its Node's, so
//! that an application never handles a signing key.
//!
//! This is the local backend, protected by a passphrase, the first the design builds: one file, a plain header, with a
//! magic value, the format's version and how the file key is obtained, an Argon2id passphrase with its salt and costs;
//! then a COSE_Encrypt0 (RFC 9052) under AES-256-GCM, with the header as its associated data so that the header cannot
//! be altered; and inside it a CBOR map of the private keys, each its Key's ID, Principal, Device, suite, use and seed,
//! and the trust anchor's slot, empty in this version. The file is written whole and atomically. Seeds and the file key
//! are zeroised when the store is locked or dropped.

use std::fs;
use std::path::{Path, PathBuf};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{Context, anyhow, bail, ensure};
use bruce_graphql::bruce_id::BruceId;
use ciborium::Value;
use coset::{CborSerializable, CoseEncrypt0, CoseEncrypt0Builder, HeaderBuilder, TaggedCborSerializable, iana};
use zeroize::Zeroizing;

use crate::files::write_atomically;
use crate::record::{Ed25519Signer, SUITE_1, Signer};
use crate::records::{KeyUse, Signature};
use crate::scalars::PublicKey;

/// The magic value a Key Store file starts its header with.
const MAGIC: &str = "bruce-db key store";
/// The format's version.
const VERSION: u64 = 1;

/// The costs of Argon2id, which make guessing a passphrase slow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Argon2Costs {
    /// Memory, in KiB.
    pub memory: u32,
    /// Passes.
    pub time: u32,
    /// Lanes.
    pub lanes: u32,
}

impl Argon2Costs {
    /// RFC 9106's second recommended option, for machines with less memory: 64 MiB, 3 passes, 4 lanes.
    pub const RECOMMENDED: Argon2Costs = Argon2Costs {
        memory: 64 * 1024,
        time: 3,
        lanes: 4,
    };

    /// Tiny costs, for tests only, which run many stores and must be quick.
    pub const FOR_TESTS: Argon2Costs = Argon2Costs {
        memory: 64,
        time: 1,
        lanes: 1,
    };
}

/// One private key the store holds: its Key's ID and what it is for, and its seed, which never leaves the store.
struct Entry {
    key: BruceId,
    principal: BruceId,
    device: Option<BruceId>,
    suite: BruceId,
    key_use: KeyUse,
    seed: Zeroizing<[u8; 32]>,
}

/// What the store says of a key, for enrolment and for its Key record: everything but the seed.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyInfo {
    pub key: BruceId,
    pub principal: BruceId,
    pub device: Option<BruceId>,
    pub suite: BruceId,
    pub key_use: KeyUse,
    pub public_key: Vec<PublicKey>,
}

/// A Key Store protected by a passphrase, in one file.
pub struct PassphraseKeyStore {
    path: PathBuf,
    /// The header's bytes, as in the file: the associated data of its encryption.
    header: Vec<u8>,
    salt: Vec<u8>,
    costs: Argon2Costs,
    /// The file key and the keys, while the store is unlocked.
    unlocked: Option<(Zeroizing<[u8; 32]>, Vec<Entry>)>,
}

impl PassphraseKeyStore {
    /// Makes a store at path, empty and unlocked, refusing to replace one already there.
    pub fn create(path: &Path, passphrase: &str, costs: Argon2Costs) -> anyhow::Result<PassphraseKeyStore> {
        ensure!(!path.exists(), "A Key Store is already at {}", path.display());
        ensure!(!passphrase.is_empty(), "A Key Store's passphrase must not be empty");
        let mut salt = vec![0u8; 16];
        getrandom::getrandom(&mut salt).map_err(|error| anyhow!("Unable to get randomness for a salt: {error}"))?;
        let header = header_bytes(&salt, costs)?;
        let file_key = derive(passphrase, &salt, costs)?;
        let store = PassphraseKeyStore {
            path: path.to_path_buf(),
            header,
            salt,
            costs,
            unlocked: Some((file_key, Vec::new())),
        };
        store.save()?;
        Ok(store)
    }

    /// Opens the store at path, locked.
    pub fn open(path: &Path) -> anyhow::Result<PassphraseKeyStore> {
        let (header, _) = read_file(path)?;
        let (salt, costs) = parse_header(&header)?;
        Ok(PassphraseKeyStore {
            path: path.to_path_buf(),
            header,
            salt,
            costs,
            unlocked: None,
        })
    }

    /// Unlocks the store with its passphrase, decrypting its keys; a wrong passphrase is refused.
    pub fn unlock(&mut self, passphrase: &str) -> anyhow::Result<()> {
        let (header, body) = read_file(&self.path)?;
        ensure!(
            header == self.header,
            "The Key Store's header changed since it was opened"
        );
        let file_key = derive(passphrase, &self.salt, self.costs)?;
        let encrypted = CoseEncrypt0::from_tagged_slice(&body)
            .or_else(|_| CoseEncrypt0::from_slice(&body))
            .map_err(|error| anyhow!("The Key Store's body is not a COSE_Encrypt0: {error:?}"))?;
        let nonce = encrypted.unprotected.iv.clone();
        ensure!(nonce.len() == 12, "The Key Store's nonce is not 12 bytes");
        let plain = Zeroizing::new(
            encrypted
                .decrypt(&self.header, |ciphertext, aad| {
                    Aes256Gcm::new_from_slice(file_key.as_slice())
                        .map_err(|_| anyhow!("The file key is not an AES-256 key"))?
                        .decrypt(Nonce::from_slice(&nonce), Payload { msg: ciphertext, aad })
                        .map_err(|_| anyhow!("The passphrase is wrong, or the Key Store is damaged"))
                })
                .map_err(|error: anyhow::Error| error)?,
        );
        let entries = parse_keys(&plain)?;
        self.unlocked = Some((file_key, entries));
        Ok(())
    }

    /// Locks the store, zeroising the file key and the seeds.
    pub fn lock(&mut self) {
        self.unlocked = None;
    }

    /// Whether the store is unlocked.
    pub fn is_unlocked(&self) -> bool {
        self.unlocked.is_some()
    }

    /// Generates a Suite 1 signing key for the Key with this ID and saves the store; the store must be unlocked.
    pub fn generate(&mut self, key: BruceId, principal: BruceId, device: Option<BruceId>) -> anyhow::Result<KeyInfo> {
        self.add(key, principal, device, new_seed()?)
    }

    /// Keeps a Suite 1 signing key made on this machine before its Key had an ID, under the ID it was then given, and
    /// saves the store; the store must be unlocked. A machine waiting to join a Domain makes its key first, to show
    /// its code, and is given the Key's ID by the Owner who adds it (domains.md Section 2.7).
    pub fn add(
        &mut self,
        key: BruceId,
        principal: BruceId,
        device: Option<BruceId>,
        seed: Zeroizing<[u8; 32]>,
    ) -> anyhow::Result<KeyInfo> {
        let entries = self.entries_mut()?;
        ensure!(
            entries.iter().all(|entry| entry.key != key),
            "The Key Store already holds {key}"
        );
        entries.push(Entry {
            key,
            principal,
            device,
            suite: SUITE_1,
            key_use: KeyUse::Signing,
            seed,
        });
        self.save()?;
        self.info(&key)
    }

    /// What the store says of each key it holds: the public keys and what each is for, never a seed.
    pub fn keys(&self) -> anyhow::Result<Vec<KeyInfo>> {
        self.entries()?.iter().map(|entry| self.info(&entry.key)).collect()
    }

    fn info(&self, key: &BruceId) -> anyhow::Result<KeyInfo> {
        let entry = self.entry(key)?;
        Ok(KeyInfo {
            key: entry.key,
            principal: entry.principal,
            device: entry.device,
            suite: entry.suite,
            key_use: entry.key_use,
            public_key: Ed25519Signer::from_seed(entry.key, &entry.seed).public_key(),
        })
    }

    /// A signer for one of the store's signing Keys, which signs inside the store.
    pub fn signer(&self, key: &BruceId) -> anyhow::Result<StoreSigner<'_>> {
        let entry = self.entry(key)?;
        ensure!(entry.key_use == KeyUse::Signing, "{key} is not a signing Key");
        ensure!(
            entry.suite == SUITE_1,
            "{key} is of a suite this code does not sign with"
        );
        Ok(StoreSigner { store: self, key: *key })
    }

    /// Deletes the store's file, as on revocation, on wiping the Device or before travelling.
    pub fn destroy(mut self) -> anyhow::Result<()> {
        self.lock();
        fs::remove_file(&self.path).with_context(|| format!("Unable to delete {}", self.path.display()))
    }

    fn entries(&self) -> anyhow::Result<&Vec<Entry>> {
        self.unlocked
            .as_ref()
            .map(|(_, entries)| entries)
            .context("The Key Store is locked")
    }

    fn entries_mut(&mut self) -> anyhow::Result<&mut Vec<Entry>> {
        self.unlocked
            .as_mut()
            .map(|(_, entries)| entries)
            .context("The Key Store is locked")
    }

    fn entry(&self, key: &BruceId) -> anyhow::Result<&Entry> {
        self.entries()?
            .iter()
            .find(|entry| entry.key == *key)
            .with_context(|| format!("The Key Store holds no key {key}"))
    }

    /// Writes the store whole, encrypted under its file key, atomically.
    fn save(&self) -> anyhow::Result<()> {
        let (file_key, entries) = self.unlocked.as_ref().context("The Key Store is locked")?;
        let plain = Zeroizing::new(keys_bytes(entries)?);
        let mut nonce = [0u8; 12];
        getrandom::getrandom(&mut nonce).map_err(|error| anyhow!("Unable to get randomness: {error}"))?;
        let cipher = Aes256Gcm::new_from_slice(file_key.as_slice())
            .map_err(|_| anyhow!("The file key is not an AES-256 key"))?;
        let mut failure = None;
        let encrypted = CoseEncrypt0Builder::new()
            .protected(HeaderBuilder::new().algorithm(iana::Algorithm::A256GCM).build())
            .unprotected(HeaderBuilder::new().iv(nonce.to_vec()).build())
            .create_ciphertext(&plain, &self.header, |plaintext, aad| {
                match cipher.encrypt(Nonce::from_slice(&nonce), Payload { msg: plaintext, aad }) {
                    Ok(ciphertext) => ciphertext,
                    Err(_) => {
                        failure = Some(anyhow!("Unable to encrypt the Key Store"));
                        Vec::new()
                    }
                }
            })
            .build();
        if let Some(failure) = failure {
            return Err(failure);
        }
        let body = encrypted
            .to_tagged_vec()
            .map_err(|error| anyhow!("Unable to write the Key Store's COSE_Encrypt0: {error:?}"))?;
        let mut bytes = Vec::new();
        ciborium::into_writer(
            &Value::Array(vec![Value::Bytes(self.header.clone()), Value::Bytes(body)]),
            &mut bytes,
        )
        .context("Unable to write the Key Store")?;
        write_atomically(&self.path, &bytes)
    }
}

/// A new Suite 1 seed, from the operating system's randomness.
pub fn new_seed() -> anyhow::Result<Zeroizing<[u8; 32]>> {
    let mut seed = Zeroizing::new([0u8; 32]);
    getrandom::getrandom(seed.as_mut_slice()).map_err(|error| anyhow!("Unable to get randomness: {error}"))?;
    Ok(seed)
}

/// A signer for one Key of a [`PassphraseKeyStore`]: the seed stays in the store.
pub struct StoreSigner<'a> {
    store: &'a PassphraseKeyStore,
    key: BruceId,
}

impl Signer for StoreSigner<'_> {
    fn key(&self) -> &BruceId {
        &self.key
    }

    fn sign(&self, bytes: &[u8]) -> anyhow::Result<Signature> {
        let entry = self.store.entry(&self.key)?;
        Ed25519Signer::from_seed(entry.key, &entry.seed).sign(bytes)
    }

    fn public_key(&self) -> Vec<PublicKey> {
        self.store
            .info(&self.key)
            .map(|info| info.public_key)
            .unwrap_or_default()
    }
}

/// The file key, from the passphrase by Argon2id.
fn derive(passphrase: &str, salt: &[u8], costs: Argon2Costs) -> anyhow::Result<Zeroizing<[u8; 32]>> {
    let params = argon2::Params::new(costs.memory, costs.time, costs.lanes, Some(32))
        .map_err(|error| anyhow!("The Key Store's Argon2id costs are invalid: {error}"))?;
    let argon2 = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, key.as_mut_slice())
        .map_err(|error| anyhow!("Unable to derive the file key: {error}"))?;
    Ok(key)
}

/// The header: the magic value, the version and how the file key is obtained.
fn header_bytes(salt: &[u8], costs: Argon2Costs) -> anyhow::Result<Vec<u8>> {
    let header = Value::Map(vec![
        (Value::Text("magic".into()), Value::Text(MAGIC.into())),
        (Value::Text("version".into()), Value::Integer(VERSION.into())),
        (
            Value::Text("fileKey".into()),
            Value::Map(vec![
                (Value::Text("method".into()), Value::Text("argon2id-passphrase".into())),
                (Value::Text("salt".into()), Value::Bytes(salt.to_vec())),
                (Value::Text("memory".into()), Value::Integer(costs.memory.into())),
                (Value::Text("time".into()), Value::Integer(costs.time.into())),
                (Value::Text("lanes".into()), Value::Integer(costs.lanes.into())),
            ]),
        ),
    ]);
    let mut bytes = Vec::new();
    ciborium::into_writer(&header, &mut bytes).context("Unable to write the Key Store's header")?;
    Ok(bytes)
}

/// The value of a map's text key.
fn field<'a>(map: &'a [(Value, Value)], name: &str) -> anyhow::Result<&'a Value> {
    map.iter()
        .find(|(key, _)| key.as_text() == Some(name))
        .map(|(_, value)| value)
        .with_context(|| format!("The Key Store has no {name}"))
}

fn integer(map: &[(Value, Value)], name: &str) -> anyhow::Result<u32> {
    let value = field(map, name)?
        .as_integer()
        .with_context(|| format!("The Key Store's {name} is not a number"))?;
    u32::try_from(value).map_err(|_| anyhow!("The Key Store's {name} is out of range"))
}

/// Reads the header, refusing a file which is not a Key Store of this version or whose file key is obtained otherwise.
fn parse_header(bytes: &[u8]) -> anyhow::Result<(Vec<u8>, Argon2Costs)> {
    let header: Value = ciborium::from_reader(bytes).context("The Key Store's header is not CBOR")?;
    let map = header.as_map().context("The Key Store's header is not a map")?;
    ensure!(
        field(map, "magic")?.as_text() == Some(MAGIC),
        "The file is not a Key Store"
    );
    let version = integer(map, "version")?;
    ensure!(
        u64::from(version) == VERSION,
        "The Key Store is of version {version}, which this code does not read"
    );
    let file_key = field(map, "fileKey")?
        .as_map()
        .context("The Key Store's fileKey is not a map")?;
    let method = field(file_key, "method")?.as_text();
    ensure!(
        method == Some("argon2id-passphrase"),
        "The Key Store's file key is obtained by {method:?}, which this backend does not do"
    );
    let salt = field(file_key, "salt")?
        .as_bytes()
        .context("The Key Store's salt is not bytes")?
        .clone();
    let costs = Argon2Costs {
        memory: integer(file_key, "memory")?,
        time: integer(file_key, "time")?,
        lanes: integer(file_key, "lanes")?,
    };
    Ok((salt, costs))
}

/// Reads the file: its header's bytes and its body's.
fn read_file(path: &Path) -> anyhow::Result<(Vec<u8>, Vec<u8>)> {
    let bytes = fs::read(path).with_context(|| format!("Unable to read the Key Store {}", path.display()))?;
    let value: Value = ciborium::from_reader(bytes.as_slice()).context("The Key Store is not CBOR")?;
    let Some([Value::Bytes(header), Value::Bytes(body)]) = value.as_array().map(Vec::as_slice) else {
        bail!("The Key Store is not a header and a body");
    };
    Ok((header.clone(), body.clone()))
}

/// The keys, as the CBOR map inside the encryption.
fn keys_bytes(entries: &[Entry]) -> anyhow::Result<Vec<u8>> {
    let id = |id: &BruceId| Value::Text(id.canonical());
    let keys = entries
        .iter()
        .map(|entry| {
            let mut map = vec![
                (Value::Text("key".into()), id(&entry.key)),
                (Value::Text("principal".into()), id(&entry.principal)),
                (Value::Text("suite".into()), id(&entry.suite)),
                (
                    Value::Text("use".into()),
                    Value::Text(
                        match entry.key_use {
                            KeyUse::Signing => "SIGNING",
                            KeyUse::Wrapping => "WRAPPING",
                        }
                        .into(),
                    ),
                ),
                (Value::Text("seed".into()), Value::Bytes(entry.seed.to_vec())),
            ];
            if let Some(device) = &entry.device {
                map.push((Value::Text("device".into()), id(device)));
            }
            Value::Map(map)
        })
        .collect();
    let inner = Value::Map(vec![
        (Value::Text("keys".into()), Value::Array(keys)),
        (Value::Text("trustAnchor".into()), Value::Null),
    ]);
    let mut bytes = Vec::new();
    ciborium::into_writer(&inner, &mut bytes).context("Unable to write the Key Store's keys")?;
    Ok(bytes)
}

/// Reads the keys from the decrypted CBOR map.
fn parse_keys(bytes: &[u8]) -> anyhow::Result<Vec<Entry>> {
    let inner: Value = ciborium::from_reader(bytes).context("The Key Store's keys are not CBOR")?;
    let map = inner.as_map().context("The Key Store's keys are not a map")?;
    let id = |map: &[(Value, Value)], name: &str| -> anyhow::Result<BruceId> {
        let text = field(map, name)?
            .as_text()
            .with_context(|| format!("The Key Store's {name} is not text"))?;
        BruceId::parse_str(text).map_err(|error| anyhow!("The Key Store's {name} {text} is not a Bruce ID: {error}"))
    };
    let mut entries = Vec::new();
    for key in field(map, "keys")?
        .as_array()
        .context("The Key Store's keys are not a list")?
    {
        let key = key.as_map().context("A key in the Key Store is not a map")?;
        let seed: [u8; 32] = field(key, "seed")?
            .as_bytes()
            .and_then(|seed| seed.as_slice().try_into().ok())
            .context("A seed in the Key Store is not 32 bytes")?;
        let key_use = match field(key, "use")?.as_text() {
            Some("SIGNING") => KeyUse::Signing,
            Some("WRAPPING") => KeyUse::Wrapping,
            other => bail!("A key in the Key Store has the use {other:?}"),
        };
        entries.push(Entry {
            key: id(key, "key")?,
            principal: id(key, "principal")?,
            device: if field(key, "device").is_ok() {
                Some(id(key, "device")?)
            } else {
                None
            },
            suite: id(key, "suite")?,
            key_use,
            seed: Zeroizing::new(seed),
        });
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::compose;

    const KEY: BruceId = BruceId::from_literal("Z-J70-010-003");
    const PRINCIPAL: BruceId = BruceId::from_literal("Z-J70-000-001");
    const DEVICE: BruceId = BruceId::from_literal("Z-J70-010-002");

    fn path(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("bruce-db-keystore-{name}-{}.cose", std::process::id()));
        let _ = fs::remove_file(&path);
        path
    }

    #[test]
    fn a_key_generated_is_kept_signs_after_reopening_and_needs_the_passphrase() {
        let path = path("reopen");
        let mut store = PassphraseKeyStore::create(&path, "correct horse", Argon2Costs::FOR_TESTS).unwrap();
        let info = store.generate(KEY, PRINCIPAL, Some(DEVICE)).unwrap();
        let text = compose(&serde_json::json!({"hello": "world"})).unwrap();
        let signature = store.signer(&KEY).unwrap().sign(text.as_bytes()).unwrap();
        drop(store);

        let mut store = PassphraseKeyStore::open(&path).unwrap();
        assert!(store.signer(&KEY).is_err(), "a locked store signs nothing");
        assert!(store.unlock("wrong").is_err());
        store.unlock("correct horse").unwrap();
        assert_eq!(store.keys().unwrap(), vec![info.clone()]);
        assert_eq!(
            store.signer(&KEY).unwrap().sign(text.as_bytes()).unwrap(),
            signature,
            "Ed25519 is deterministic"
        );
        store.lock();
        assert!(store.keys().is_err());
        PassphraseKeyStore::open(&path).unwrap().destroy().unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn an_altered_header_or_an_existing_store_is_refused() {
        let path = path("altered");
        let store = PassphraseKeyStore::create(&path, "pass", Argon2Costs::FOR_TESTS).unwrap();
        assert!(PassphraseKeyStore::create(&path, "pass", Argon2Costs::FOR_TESTS).is_err());
        drop(store);

        // Lower the stated memory cost in the header: the header is the associated data, so the body will not open.
        let (header, body) = read_file(&path).unwrap();
        let (salt, costs) = parse_header(&header).unwrap();
        let altered = header_bytes(
            &salt,
            Argon2Costs {
                memory: costs.memory + 8,
                ..costs
            },
        )
        .unwrap();
        let mut bytes = Vec::new();
        ciborium::into_writer(
            &Value::Array(vec![Value::Bytes(altered), Value::Bytes(body)]),
            &mut bytes,
        )
        .unwrap();
        fs::write(&path, bytes).unwrap();
        let mut store = PassphraseKeyStore::open(&path).unwrap();
        assert!(store.unlock("pass").is_err());
        let _ = fs::remove_file(&path);
    }
}
