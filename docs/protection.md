# Protection: keys, encryption, Shared Secret and Sharding

## 1. Introduction

### 1.1. Purpose and scope

This document specifies how records are protected: the CipherSuite, which names every algorithm a Security Context's
protection depends on; the Keys of a Principal, for signing and for receiving keys, one set on each of its Devices, the
Key Store which holds their private halves, and the Recovery Key which survives their loss; what is signed and by whom;
how an encrypted Security Context's payloads are encrypted, under keys for periods which form Chains, how those keys
reach members through SecurityContextMemberKeys, and how they are rotated, withdrawn on a removal and destroyed under a
Retention Policy; the Shared Secret layer a Peering may add on its hops, a pool of pre-shared key material and the
Wegman-Carter tags made from it; and Sharding, by which a record is split among holders none of whom is trusted with
it. It ends with what a device pays for all of this.

It does not specify the records' shapes, which are [records.md](records.md) and [record-types.md](record-types.md); who
may read or write a Security Context, which is [domains.md](domains.md); the checks a Trusted Node makes, which are
[perimeters.md](perimeters.md); or the Peering under which Shared Secret and relays are used, which is
[peering.md](peering.md). It supersedes Sections 3.1, 3.6, 6.6, 8 and A.5 of [foundations.md](foundations.md).

### 1.2. Conventions

MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119. Terms in capitals are defined in the [glossary](glossary.md).
Every identifier is a Bruce ID, as [bruce-id.md] specifies, held in one fixed-width form wherever it is stored
(bruce-id.md Section 3.3); Type 0 IDs in examples are written in the Short form. "SC" means Security Context.

## 2. Two layers

Every record is protected by **Public Key** security, always and everywhere: it is signed by its Author and, at every
Perimeter it crosses, by a Notary, and in an encrypted SC its payload is encrypted for the SC's members. These rest on
computational assumptions, the hardness of the problems the signature scheme and the cipher are built on, and protect a
record wherever it rests. **Shared Secret** security is an additional layer on the hops which nobody is trusted with,
between two Domains and to cloud stores: authentication by a Wegman-Carter tag under pre-shared material, and privacy by
Sharding across holders, each of which holds against unlimited computation because it rests on no assumption at all,
only on randomness and on the holders being apart. Shared Secret adds to Public Key and never replaces it: a tag is
verified at the Perimeter and not kept, and the signatures remain what anyone else checks (peering.md Section 4). Where
each layer applies is decided by the SC's record for encryption, by the Peering for its hops, and by the Domain's
record for its cloud Replicas (replication.md).

Protection of a clear SC's records on a Node's own disk, a household's readings on a stolen card say, is not bruce-db's
but the Node's: flash encryption on a device, FileVault on a Mac. Section 11 records it as open.

## 3. CipherSuites

### 3.1. What a suite names

Every algorithm and parameter an SC's protection depends on is named in one place, its CipherSuite, so that how a record
is protected can be answered from its SC's record alone and no record names an algorithm of its own. A suite names:

- the **hash** whose digests are Content Hashes (records.md Section 2.5), by its Bruce ID Type (bruce-id.md Section
  4.2), which MUST NOT be weaker than any hash the signature scheme uses internally, so that no statement which names
  content by hash rests on a weaker assumption than the signature over it;
- the **signature scheme** every Key of a Principal in the SC uses, and the size of its signatures;
- the **key agreement and wrapping**, by which a period's key is wrapped for a member under the member's wrapping Key;
- the **record cipher**, an authenticated cipher with associated data, under which an encrypted SC's payloads are
  encrypted, with its nonce size;
- the **derivation function** by which the key of one period gives the key of the next within a Chain (Section 6.2);
- the **Wegman-Carter family** and tag size used for the tags a pool yields, and how many bytes of pool a tag consumes
  (Section 7.2);
- the **Sharding field** and its evaluation points (Section 8.1).

Each SC names exactly one suite, fixed when the SC is made (domains.md Section 4.1); the Root SC's suite governs the
Domain's own records. Because an SC has one suite, a change of suite is never a roll of keys, which would leave records
under two suites in one SC, but a new SC and a copy of the records into it, as moving records between SCs always is.
That is also the right shape for recovery from a broken primitive, where everything must be protected again in any case.
A suite is a record, a `CipherSuite` (record-types.md Section 4.5), and an SC names it by ID. bruce-db publishes its
suites in the Registry Domain with IDs `1-000-002-000` to `1-000-002-ZZZ` (bruce-id.md Section 6.3), as it publishes
Policies; anyone MAY publish a suite in their own Domain for their own code, as with a Policy, and a Node which does not
know an SC's suite can serve the SC's records but neither verify nor read them.

### 3.2. Suite 1

Suite 1, `1-000-002-001`, is what is specified today:

| Role | Suite 1 | Consequence |
| --- | --- | --- |
| Signature scheme | Ed25519 (RFC 8032), 64-byte signatures | Keys are 32-byte public keys |
| Content Hash | SHA-512, Type 5, since Ed25519 hashes with SHA-512 | a Content Hash is 104 Canonical characters |
| Key agreement and wrapping | X25519 with HPKE (RFC 9180), base mode, HKDF-SHA-512, ChaCha20-Poly1305 | a wrapped key is 32 bytes of ciphertext, 16 of tag and a 32-byte encapsulated key |
| Record cipher | XChaCha20-Poly1305, 192-bit nonce | a nonce is random, with no counter to keep across writers |
| Chain derivation | HKDF-SHA-512 | one period's key gives the next |
| Wegman-Carter family | Poly1305 as a one-time authenticator, 16-byte tags | 32 bytes of pool a tag |
| Sharding field | GF(2^8), evaluation points 1 to 255; GF(2^16) where n + k exceeds 250 | byte-wise arithmetic |

The record cipher is XChaCha20-Poly1305 rather than ChaCha20-Poly1305 because its nonce is long enough to be drawn at
random for every record: an SC has many writers, devices among them, and no counter can be kept across them, while a
96-bit random nonce collides too soon at a device's rates. The Content Hash is SHA-512 because Ed25519 hashes with
SHA-512 and Section 3.1 allows nothing weaker, and it is a cost: 104 characters where SHA-256 would be 53, about 51
bytes in each record and in each statement which names it, 2.5 per cent of a capture device's storage
(example-smart-home.md Section 4). It buys a suite with one hash function: Ed25519 already runs SHA-512 over the whole
message inside every signature, so the Content Hash is a third pass of a primitive the signer computes anyway, and a
device's hash peripheral does it in hardware. The examples in record-types.md, example-chat.md and
example-smart-home.md carry Type 5 hashes.

Suite 1 is for clear SCs and for every device which signs at volume. Its signatures and wraps rest on the elliptic
curve discrete logarithm problem, which a quantum computer would break and which public reports in 2026 suggest may be
weaker than assumed. A forged signature needs the break at the time it is forged, and the Perimeter refuses a
submission out of its time; a wrap captured today can be opened whenever the break comes. An encrypted SC therefore
uses Suite 3.

### 3.3. Suite 3

Suite 3, `1-000-002-003`, is a hybrid of Suite 1's algorithms with post-quantum ones, secure while either holds, for
encrypted SCs. ID `1-000-002-002` is kept for a suite of Suite 1's signatures with Suite 3's wrapping, to be published
only if an encrypted SC with a device's write rate needs one.

| Role | Suite 3 | Consequence |
| --- | --- | --- |
| Signature scheme | Ed25519 (RFC 8032) and ML-DSA-65 (FIPS 204), both over the same message, both MUST verify | a signature is 3,373 bytes, 64 then 3,309 |
| Content Hash | SHA-512, Type 5, as in Suite 1 | no stronger hash is used inside either scheme |
| Key agreement and wrapping | X-Wing: X25519 and ML-KEM-768 (FIPS 203), with HPKE as in Suite 1 | an encapsulated key is 1,120 bytes |
| Record cipher | XChaCha20-Poly1305, 192-bit nonce | as Suite 1 |
| Chain derivation | HKDF-SHA-512 | as Suite 1 |
| Wegman-Carter family | Poly1305 as a one-time authenticator, 16-byte tags | as Suite 1 |
| Sharding field | GF(2^8), evaluation points 1 to 255; GF(2^16) where n + k exceeds 250 | as Suite 1 |

Each component is a standard algorithm with its standard encoding, and the combination is this document's, not a
draft's, so that no change to a draft changes a Key or a signature:

- **Signing.** The message each component signs is the suite's ID in its Canonical form, as ASCII, a zero byte, and the
  SignedText's bytes, with an empty ML-DSA context. The signature's value is the Ed25519 signature followed by the
  ML-DSA signature, split by their fixed lengths. The prefix is what stops the Ed25519 half being taken for a Suite 1
  signature over the same text.
- **Wrapping.** The shared secret is X-Wing's combiner, SHA3-256 over ML-KEM's shared secret, X25519's shared secret,
  X25519's ciphertext, X25519's public key and X-Wing's six-byte label, which HPKE then uses as Suite 1 uses X25519's.
  The order of the combiner's inputs is to be checked against draft-connolly-cfrg-xwing-kem before it is built
  (Section 11).
- A component key MUST NOT appear in more than one Key, of this suite or another.

## 4. Keys

### 4.1. Signing Keys

A user Principal acts from its **Devices**, the computers and phones of the person it is: each Device holds a set of
the Principal's Keys of its own, and is recorded in the Principal's SC by a Device record (Section 4.5). A system
Principal, a Node or a device such as a capture device, runs on one machine and holds one set, with no Device record.
A Principal therefore has signing Keys: for each CipherSuite it acts under, a current one on each of its Devices, or
its one current one for a system Principal, and retired and revoked ones. A Key is a record in the Principal's SC, with
its own ID, naming its suite and its Device where it has one, and holding the public key, its status and the Key it
replaced; a roll is signed by the Key replaced, so that a chain of Keys leads from a Device's first Key for that suite
and use to its current one, and a verifier which holds the first can check every later one. A record in an SC MUST be
signed by a Key of that SC's suite, and a signature names its Key by ID; a Key chooses no algorithm, since the suite it
names does (Section 4.3).

A signature is verified against the Key named, which MUST have been current at the time the signature was made: the
Notary's time for a record admitted by a Node other than its Author, the Version Time for one a Trusted Node wrote as
its own Author (records.md Section 4.2). A Key is current from the time its record was written, or, for a Key written in
a Founding which names a start date, from that date (domains.md Section 2.4), which is the only way a Key is ever
current before it was made. A retired or revoked Key verifies what it signed while current and nothing
after, so a Key which is rolled or revoked because it may have leaked limits the leak to the records already signed,
which the Domain can list. A lost Device is revoked (Section 4.5), which revokes its Keys and leaves the Principal's
other Devices acting. A user Principal which has lost every Device enrols a new one with its Recovery Key (Section
4.4). A Principal without a Recovery Key, a system Principal among them, whose current Key is lost, cannot roll it,
since the roll is signed by the old Key; its Admins make it a new first Key by a new Version of its record, and its
chain starts again.

The private half of a Key is made on its machine and never leaves it: a new Device generates its own Keys, and no Key
is copied to another machine, so that moving to a new phone is enrolling it and revoking the old one. It is kept in the
machine's Key Store (Section 4.6). A Trusted Node signs only with its own Principal's Keys and verifies with public
ones; a machine which is both a user's Device and a Node holds both sets in its Key Store, and the Node never signs
with the user's.

### 4.2. Wrapping Keys

A Principal which is a member of an encrypted SC has wrapping Keys as well: key agreement key pairs of the suite's
scheme, X-Wing in Suite 3, under whose public halves the SC's keys are wrapped for it (Section 6.3). A user Principal
has a current wrapping Key on each Device, and a system Principal one. They are Key records like signing Keys, with
`use` WRAPPING, rolled, retired and revoked the same way, and their private halves live where the signing Keys' do.
Signing and wrapping Keys are never the same key pair, so that a signature can never be turned against the keys a
Principal reads with.

An SC's key is wrapped for each of a member's current wrapping Keys, one wrap for each Device, and for the member's
Recovery Key (Section 4.4). Revoking a Device is then one record: no key is wrapped for it again, and nothing already
wrapped for the others is touched. What the Device held before it was lost was exposed whatever is done, and an Admin
MAY start a new Chain in the SCs it could read (Section 6.4). The cost is a wrap for each Device, about 1,170 bytes in
Suite 3, for each Chain of each encrypted SC the Principal reads, which is paid at enrolment and at rotations and is
small beside the SC's records.

An SC which is a member of another SC (domains.md Section 4.4) holds a wrapping Key of its own, recorded in the member
SC with the SC as its holder, whose private half reaches the member SC's members wrapped like any period key, through
SecurityContextMemberKeys in the member SC. One wrap of the parent's key for the member SC then serves every member of
the member SC, and a member leaving the member SC is cut off from the parent by the member SC's own rotation.

### 4.3. How keys are written

A Key's public key is a list with an entry for each component of its suite's scheme, in the order the suite gives, each
entry the component's own standard encoding, Base64 in a record:

| Suite | Signing Key | Wrapping Key |
| --- | --- | --- |
| 1 | Ed25519, 32 bytes (RFC 8032) | X25519, 32 bytes (RFC 7748) |
| 3 | Ed25519, 32 bytes, then ML-DSA-65, 1,952 bytes (FIPS 204) | X25519, 32 bytes, then ML-KEM-768, 1,184 bytes (FIPS 203) |

No entry carries an algorithm identifier: the Key's suite says what each entry is, and the Perimeter MUST refuse a Key
whose list has the wrong number of entries for its suite and use, or an entry of the wrong length. No X.509 or PKCS
structure is used anywhere. The schema types the field as `[PublicKey!]!` (record-types.md Section 2).

A private key is kept as its **seed**, the bytes from which its standard makes the key pair: 32 for Ed25519, X25519 and
ML-DSA-65, 64 for ML-KEM-768. Seeds are kept in a Key Store (Section 4.6) and never in a record, and they are what the
Recovery Key derives (Section 4.4). A signature's value is the scheme's raw bytes, Suite 3's two one after the other
(Section 3.3), since the Key's record says what it is.

### 4.4. The Recovery Key

A user Principal SHOULD have a **Recovery Key**: a signing Key and a wrapping Key for each suite it acts under, derived
from one secret, the **recovery seed**, which is kept offline and never on a Device. The recovery seed is 256 bits,
written as a SLIP-39 share set: the user chooses k of n, the n shares are printed, as words and as a QR code, and given
to people or services the user trusts, and any k of them restore the seed while fewer than k learn nothing. SLIP-39 is
Shamir's threshold scheme with checksums and a published standard; the ramp scheme of Section 8 is not used for keys,
since between its t and k Shards it leaks part of the secret. Each of the Recovery Key's seeds is derived from the
recovery seed by HKDF-SHA-512 with an info string naming the suite, the use and an epoch, numbered from 1, of the form
`bruce-db/recovery/<suite>/<use>/<epoch>`; the exact labels are fixed when it is built (Section 11). Only the recovery
seed is printed, and the key pairs, the post-quantum ones among them, are derived from it again whenever needed.

The Recovery Key's public halves are Key records in the Principal's SC, marked `recovery` and naming no Device. Every
SC key wrapped for the Principal is wrapped for its Recovery wrapping Key too (Section 6.3), so that its data survives
the loss of every Device, and the Recovery signing Key MAY enrol and revoke Devices (Section 4.5), so that the Principal
does. The Recovery Key's **fingerprint**, the Content Hash of its public keys, is printed on every share, so that the
person restoring it, and every Device, can check that the Recovery Key in the store is the one on paper.

A Recovery Key which is replaced, because too many shares were lost or a holder can no longer be trusted, is the attack
to guard against: a substituted Recovery Key silently receives every wrap written after it. A new Recovery Key record
is therefore admitted only when signed by the Principal's enrolling Devices, as many as the Principal has said, and only
after a delay, _recommended_ 72 hours, during which every Device shows the change and the user MAY veto it. The old
Recovery Key's signature is neither required, since it may be lost, nor enough, since it may be stolen. What was wrapped
before the change is unaffected. How the quorum and the delay are enforced is open (Section 11). An enterprise MAY hold
its Principals' Recovery Keys in its own key manager rather than on paper.

### 4.5. Devices and enrolment

A **Device** record, in the Principal's SC, has its own ID, the Device's name, "Bruce's iPhone" say, so that its owner
can pick it from a list to report it lost, whether it is **enrolling**, and the system Principal of the Node on it, if
the machine keeps a store (domains.md Section 3.1). A phone which only acts for its user has no Node and names none.
The Device's Keys name it. The first Device is the one on which the Principal is made, and it is enrolling.

A new Device is enrolled from an enrolling Device, the user's phone in the usual case. The new Device generates its
Keys in its own Key Store and shows a QR code holding a hash of its public keys and a fresh nonce; the public keys
themselves, two kilobytes and more in Suite 3, reach the enrolling Device over the local network or by replication. The
enrolling Device checks them against the hash and writes the Device record and the new Device's Keys, signed by its own
current signing Key. It then wraps for the new Device's wrapping Keys every SC key the Principal holds, which it finds
through the Principal's Memberships (domains.md Section 3.3), and finally writes a new Version of the Device record
marking the enrolment complete, so that the new Device knows it has everything and an enrolment which was interrupted
is resumed by comparing the Memberships with the wraps.

A Device is revoked by a new Version of its record, signed by an enrolling Device or by the Recovery signing Key, naming
the Device by its ID: its Keys are revoked from the Notary's time of that Version, no SC key is wrapped for it again,
and every Perimeter treats the system Principal the Device names as revoked with it. A Device record, a revocation and
a change of which Devices are enrolling are signed only by an enrolling Device or the Recovery signing Key. Revoking an
enrolling Device MUST NOT need that Device: the Recovery Key can do it, and a quorum of the user's other Devices and a
second factor for these operations are open (Section 11).

### 4.6. The Key Store

Each machine keeps its private keys, its Device's and its Node's, in a **Key Store**, a component with a fixed
interface and backends behind it, so that an application never handles a signing key and keys can move into hardware
later without a change to the application:

| Operation | What it does |
| --- | --- |
| create | generates a Device's or a Node's key pairs and makes the store |
| unlock, lock | obtains the file key from the platform and decrypts the store; removes and zeroises what was decrypted |
| sign | signs with a Key named by its ID; a signing key never leaves the store |
| unwrap | recovers an SC's period key from a SecurityContextMemberKey; an HSM backend does it inside the HSM |
| private wrapping key | optional, the local backend only: lets the application unwrap in its own code |
| public keys | the public keys and the Device's ID, for enrolment |
| trust anchor | a slot, empty in the first version, for the Key a Device trusts first (Section 11) |
| destroy | deletes the store, on revocation, on wiping the Device or before travelling |

Wrapping needs only public keys, so it is done outside the store. The store is no boundary against an attacker who runs
code in the application's process, who can read what the application decrypts; it keeps keys out of logs, crash dumps,
swap and serialised records, puts zeroisation in one place, and is where an unlock policy, which operations prompt for a
biometric or passcode, is enforced (Section 11).

The local backend, the first version's, is one file: a plain header, with a magic value, the format's version, and a
descriptor of how the file key is obtained; then a COSE_Encrypt0 (RFC 9052) under AES-256-GCM with the header as its
associated data, so that the header cannot be altered; and inside it a CBOR map holding, for each private key, its
Key's ID, Principal, Device, suite, use and seed, the trust anchor slot, and room for cached period keys. The file is
written whole and atomically, a new file flushed and renamed over the old. Neither PKCS#12 nor PEM is used: nothing
else needs to read the file, and neither does Argon2id or post-quantum keys well.

The file key, and only the file key, is protected by the platform, so that the platforms' lack of Ed25519 and of
post-quantum algorithms in hardware does not matter; these are recommendations, to be validated as each platform is
built:

| Platform | File key protected by | Otherwise |
| --- | --- | --- |
| iOS | a Secure Enclave P-256 key, through the Keychain, with a biometric or passcode as the unlock policy says | — |
| Android | the Android Keystore, in StrongBox where present | the Keystore in the TEE |
| macOS | a Secure Enclave key, which needs the app signed with keychain entitlements | the Keychain, or a passphrase |
| Windows | the TPM, through the Platform Crypto Provider | DPAPI, which protects against a stolen disk only |
| Linux | the TPM 2.0 | the desktop's Secret Service, or an Argon2id passphrase, for careful users and headless machines |

A capture device's Key Store is its NVS partition: one Suite 1 signing Key, generated on the chip at first boot and
never encrypting or unwrapping anything, its seed in NVS encrypted under a key in eFuse. Flash encryption and Secure
Boot are an option for each board, not a requirement: they burn eFuses for good and need every later image signed by
the flasher. A device without them can be read by whoever holds it, and is revoked if lost. A reflash keeps the key; a
factory reset makes a new one, and the device is adopted again as a new system Principal.

## 5. Signatures

Everything signed is a SignedText (record-types.md Section 2): one text composed once, as one line, signed over its
bytes, carried with its signature beside it and never inside it (records.md Sections 2.5 and 3.1). The signers are:

- the **Author** of a Version, over the submission text, in every Domain and whatever the record later crosses; where
  the Author is absent its Actor signs under a Delegation (domains.md Section 3.4);
- each **Notary**, over its statement, at every Perimeter the record crosses, except that a Trusted Node writing as its
  own Author writes no Notarisation, its signature on the submission being its vouching (records.md Section 4.2);
- a **reviewer**, over its ReviewStatement, where the SC is under Review (perimeters.md Section 5);
- the **holder of a Key** being rolled, over the roll (Section 4.1), and an **Admin** over every security record it
  writes, Memberships and SecurityContextMemberKeys among them, which are Versions with Authors like any other;
- an **enrolling Device**, or the **Recovery Key**, over a Device record, its Keys and its revocation (Section 4.5), and
  the Principal's enrolling Devices over a new Recovery Key (Section 4.4);
- the **Node which makes a Shard**, over the Shard's text (Section 8.3), so that a relay can refuse a damaged or
  substituted Shard before storing it and a receiver can tell which relay lied; the Author's signature and the
  Notarisations inside the record are checked once it is reconstructed.

The scheme is the SC's suite's. A future suite may name a Wegman-Carter code as its signature scheme, so that
authenticity rests on no assumption; the architecture treats it as another scheme with two differences, that it needs
pre-shared material between every pair which verifies each other and that only a holder of that material can verify,
so that verification is pairwise rather than public. Section 7 builds the pairwise case for hops now; the suite is
deferred (Section 11).

## 6. Encrypted Security Contexts

### 6.1. The choice, and end to end

Whether an SC's payloads are encrypted is chosen when the SC is made, recorded as `encrypted` in its record and never
changed (domains.md Section 4.1). Bruce's Smart Home keeps its readings in the clear; a family tree would encrypt. Where
an SC is encrypted the encryption is end to end: the Author's Client encrypts the payload before it composes the
submission, every Node holds and copies the bytes as written, and a reader decrypts with the SC's key for the record's
period, recovered from its own SecurityContextMemberKey with the private wrapping Key it alone holds. No Node holds an
SC's keys. A device which must read an encrypted SC is a member with a wrapping Key of its own and pays the cost of
decrypting what it reads, which is one reason Smart Home does not encrypt.

Everything the store acts on is in the clear beside the payload: the keys, the Version's identifiers, the Author, the
Version Time and the key period. The Perimeter checks signatures and Permissions on those, and an encrypted SC is
enforced exactly as a clear one is; the one check a Trusted Node cannot make, that the payload decrypts under the key
its period names, is Review's where the Domain wants it (perimeters.md Section 5). Plaintext exists in Clients, and in
clear SCs on every Node which holds them, and nowhere else.

### 6.2. Periods and Chains

An encrypted SC's payloads are encrypted under a key for a **period**. Periods are numbered within the SC from 1, never
reused, each covering a span of Version Time, and the submission names its period in the clear, as `keyPeriod`, so that
a reader knows which key to derive and the Perimeter can check it. The SC's record says how long a period is, a month
say, and the start of each is a record in the SC, a `KeyPeriod` (record-types.md Section 4.4), written by the Admin's
Client which started it, so that every member and every Node agrees on which period a Version Time falls in. A period
begins when its record says and ends when the next begins; a new period MAY be started before the span is up, which a
removal requires (Section 6.5).

Keys come in **Chains**. A Chain begins with a fresh random key for one period, and the key of each later period in the
Chain is derived from the key of the period before by the suite's derivation function, HKDF in Suite 1, with the SC's
ID and the period's number as its context. Derivation is forward only: a key for March gives April and never February.
Derivation is done by Clients, never by a Node: a writer derives forward from the newest key it holds to the period it
writes in, a reader to the period of the record it reads, and every member derives the same key for the same period
with no coordination. A `KeyPeriod` record names its Chain by number, so a reader knows that a key it holds for an
earlier period of the same Chain derives this one, and that a period of a later Chain needs a key of its own.

The payload is encrypted with the suite's record cipher under the period's key, a nonce drawn at random for every
record and carried as `nonce`, and the SC's ID and the period's number as associated data, so that a ciphertext cannot
be mistaken for one of another SC or period even before its signature is checked. The ciphertext is what the submission
carries as its payload, Base64 in the text, and the Content Hash and the Author's signature are over the submission
text as for any record: a reader checks integrity when it decrypts, by the cipher's tag, and authenticity by the
signature, as it would in the clear.

### 6.3. SecurityContextMemberKeys

A member receives a Chain through **SecurityContextMemberKeys**: records in the SC which wrap for that member, under
each of its wrapping Keys, one for each of its Devices and one for its Recovery Key (Section 4.2), the key of the oldest
period of the Chain it may read (record-types.md Section 4.4). Its Object ID is the Compound ID of the SC and the
wrapping Key, so there is one such Object for each of the member's wrapping Keys and each wrap under it is a new
Version, naming the period. A member which joins today receives the current period's key and so reads nothing earlier;
one whose wrapping Key rolls receives the newest key it holds again under the new one, as a new Object; one whose Device
is revoked receives nothing more under that Device's Key.

The wraps are written by Admins' Clients, since only a member holding the Chain can wrap it, and by a member's own
enrolling Device for that member's new Device (Section 4.5), and never by a Node. They
are records of their own rather than fields of the Membership so that they can be written a few at a time, by any
Admin's Client which holds the Chain, and completed later if the Client which began them fails: a Client which starts a
Chain writes its own wrap first, then the others, and any Admin's Client, on its ordinary pull, compares the SC's
Memberships with the current Chain's wraps and writes those missing. A member without a wrap for a Chain it should read
waits, and its application shows the key as not yet available rather than the record as missing. A member which is an
SC takes one wrap for all its members (Section 4.2). A Foreign Member's wrap is under the wrapping Key its Dossier
gives, and reaches it as the SC's other security records do under the Peering (peering.md Section 7).

### 6.4. Rotation

Any Admin's Client MAY start a new Chain at any time: a fresh random key for a new period, wrapped for every current
member. The SC's record names a **rotation interval**, a year say, after which the first Admin's Client online starts
one. A writer MUST encrypt under the newest period it holds a key for, so that a leaked period key, which derives every
later key in its Chain, is useful only until the next rotation; a writer which has not yet received the new Chain's
wrap writes under the period it has, and the Perimeter admits a submission whose period is the current one or ended
within a margin, _recommended_ fifteen minutes, so that a record encrypted just before a rotation is not refused as
one nobody can read (perimeters.md Section 4.1). A submission under an older period than that is refused.

Rotation answers a leaked period key. It does not answer a leaked wrapping Key, since every new Chain is wrapped for
that member too; the answer to that is a roll of the wrapping Key, after which the member is wrapped the newest key
again under the new one, or removal.

### 6.5. Removing a member

Removing a member takes three protections, in this order (domains.md Section 4.7):

1. the access control list, which every Trusted Node enforces as soon as the Membership's removal reaches it;
2. no further SecurityContextMemberKey Version for the member, so that no later key is ever wrapped for it;
3. for an encrypted SC, a new period in a new Chain started at once, its key wrapped for every remaining member, so that
   everything written after the removal is under a key the removed member never had. A writer MUST NOT write under a
   period of the old Chain once the new period's record has reached it, and one which lacks its wrap for the new Chain
   waits for it.

What remains exposed is what the member fetched before. A compromise of a member's wrapping Key is answered the same
way, since a member who can read can leak: as in every scheme, removal is the only remedy for a reader who cannot be
trusted.

### 6.6. Destruction

Destroying a key is deleting the data it protects, which organisations accept as deletion and which reaches the copies a
Domain cannot: backups, Replicas, and other Domains' copies. A Binding of the Retention Policy (domains.md Section 5)
names an SC and a retention period. When a period's Volume (records.md Section 5.3) falls due, every Node deletes it,
and the Admin's Client moves each member's Chain forward: it derives the key of the first period kept, writes it to
every member as a new SecurityContextMemberKey Version, and the Versions which wrapped the destroyed periods' keys are
destroyed with the Volume. Chains run forward for exactly this reason: the oldest key can be destroyed without touching
the newer, and retention deletes oldest first. Each Trusted Node signs a destruction event into the SC's destruction Log
(domains.md Section 6), an audit trail and not a proof, since nobody can prove a copy was not kept. A read into a
destroyed period MUST answer "destroyed", from the Log, and never "missing", and a late submission for a destroyed
period has no key to live under and is refused at the Perimeter.

## 7. Shared Secret on the hops

### 7.1. Pools

Where a Peering adds Shared Secret (peering.md Section 4.2), the two Domains hold a **pool**: bytes of key material from
an unconditioned hardware source, exchanged out of band, when the people met, on a card or by Shards over several
channels, and never sent over the Peering itself. The material is kept by each Domain's Trusted Nodes in their own
secret stores and is never a record. What is a record is the pool's account, the `Pool` (record-types.md Section 4.7):
its ID, the Peering, its size, how much has been consumed and its provenance, in the Domain's Root SC and copied into
the Peering SC so that the peer sees the same account.

A pool is consumed in one direction. The Domain which sends under a Peering names the pool it sends from in its Peering
record, and the receiving Domain verifies against the same bytes; a Peering in both directions has two pools, one each
way, as the example's two have (example-chat.md Section 5). Material is consumed from the start of the pool upward, each
tag taking the next unused bytes, and is never reused: a sender MUST persist the offset it is about to use before it
sends a tag, so that a crash cannot reuse material, and a receiver MUST refuse a tag whose offset it has already
accepted, keeping the offsets seen for the pool's life, so that a captured Shard cannot be replayed. When half the
material is consumed the sender SHOULD announce it in the Peering SC so that a top-up is arranged; a Peering whose pool
is exhausted is suspended until it is topped up (peering.md Section 9). How a top-up is exchanged, by meeting again, by
Shards over several channels, or by a key agreement under the signature scheme while it stands, is open (peering.md
Section 12).

### 7.2. Tags

Each Shard crossing the hop carries a **tag** (record-types.md Section 7): the pool's ID, the offset of the material
used, and the tag's value. In Suite 1 the tag is Poly1305 used as a one-time authenticator: the 32 bytes of pool at the
offset are the one-time key, the message is the Shard's text, the bytes the sending Node's signature also covers, and
the 16-byte value is the
authenticator. The forgery probability is at most 8 × ⌈L / 16⌉ / 2^106 for a message of L bytes, under 2^-96 for a
record of a few kilobytes, and it holds whatever computation the forger commands, because the key is used once and the
bound is the family's, not a cipher's. A tag is verified by the receiving Trusted Node against the same bytes and is
not kept, since only the two parties could ever check it; the signatures remain what anyone else checks (records.md
Section 4.3). Tag verification MUST be constant-time.

A pool protects the hop and nothing else. It does not authenticate the Author, whose signature does; it does not hide
the record, which Sharding or the SC's encryption does; and a Peering without a pool is a Peering whose hops are
protected by the signatures alone, which two individuals who trust the scheme may well choose.

## 8. Sharding

### 8.1. The scheme

Encryption protects a record for as long as its cipher stands. Sharding protects it by distribution instead: a record
split into n **Shards** held in n places, of which any k reconstruct it and any t reveal nothing about it, is private
against anyone holding fewer than t Shards whatever computation they command, and survives the loss of n − k of them.
bruce-db uses a packed Shamir ramp scheme, byte-wise over the suite's field, GF(2^8) in Suite 1 and GF(2^16) where
n + k exceeds about 250, with n, k and t chosen for each use and recorded on every Shard. Each Shard is 1 / (k − t) of
the record's size, so the whole costs n / (k − t) times the record; between t and k Shards leak partial information,
which is the ramp's trade and MUST be stated wherever the parameters are chosen. With t = k − 1 and k = n the scheme is
plain XOR splitting, the fast case, and n = k = t = 1 is one route and no split at all (peering.md Section 2.1). Field
arithmetic MUST be constant-time, with no secret-dependent table lookups. The construction rests on the handover brief
"Information-theoretic authentication and secret-shared storage" and is to be independently reviewed before it is
relied on (Section 11).

### 8.2. Randomness

Splitting consumes randomness: t bytes for every k − t bytes of record, fresh for every record and never reused. A
record is marked **information-theoretic** only when an unconditioned hardware source made its randomness, and
**computational** otherwise, and the mark travels on every Shard, so that a record sharded on a device without such a
source can be sharded again later when one is present. Randomness MUST NOT be stretched with a cipher or a
pseudo-random generator, which would silently downgrade the mark. A hardware source's throughput, tens of kilobytes a
second for an inexpensive one, bounds the rate at which information-theoretic Shards can be made, which is a rate a
household's records are well within and a cloud service's may not be.

### 8.3. The order of operations

The record as stored, value and metadata together, ciphertext if its SC is encrypted and clear otherwise, is split into
Shards by the Node sending it, with fresh randomness. Each Shard is a SignedText the sending Node composes, carrying in
the clear what a holder needs to file and serve it, the Peering, the sequence number in the Peering's feed, the
Version's Absolute ID, its index, n, k and t, the record's length and the randomness mark, and the Shard's data, with
the Node's signature over the text beside it and its tag where the Peering names a pool (record-types.md Section 7;
example-chat.md Section 6). A relay verifies the signature before it stores a Shard and refuses one which fails. The
Author's signature and the Notarisations travel inside the record and are checked once it is reconstructed, by the
receiving Trusted Node at Transfer (perimeters.md Section 4.2). A clear SC's records are private on the route by
distribution alone; an encrypted SC's are protected twice.

### 8.4. Where it is used

- **Relays under a Peering** (peering.md Section 5): with several relays the sending Node writes one Shard to each and
  the receiver reconstructs from any k, so that a relay holding fewer than t Shards holds noise, whatever the cipher's
  fate. The example uses two relays run by different providers, n = 2, k = 2 and t = 1.
- **Cloud Replicas** of a Domain's own records: on the Domain's premises records are held as written, and a cloud
  Replica is instead one of a **Shard Group**, n Replicate members of the Root SC each receiving one Shard of every
  record, each a Lane of its own; a provider holding fewer than t learns nothing, and the Domain survives the loss of
  n − k providers. How a Shard Group is replicated and copied from is replication.md's.
- Not for the **Recovery Key** (Section 4.4), whose seed is split by SLIP-39, a threshold scheme with t = k, because the
  ramp's partial leak between t and k Shards is not acceptable for a key.
- **Exchange by message**: records sent by email or as packets, one Shard to a message, surviving the loss of n − k of
  them and private against an interceptor who takes fewer than t.
- **Distributing a pool** (Section 7.1): the material a Shared Secret Peering needs, sent as Shards over several
  channels, the user judging how many interceptions are likely and choosing t accordingly.

## 9. What a device pays

A capture device is a Trusted Node and the Author of everything it writes, so under Suite 1 it computes, for every
record, the SHA-512 of a submission text of one to two kilobytes and one Ed25519 signature over it, and nothing else:
no Notarisation (records.md Section 4.2), no encryption while Smart Home keeps its readings in the clear, and no tag or
Sharding unless the household's Domain peers or replicates to the cloud. On an ESP32-S3 at 240 MHz a software Ed25519
signature is of the order of milliseconds and a SHA-512 of two kilobytes well under one, against a reading every ten
seconds, so the time is not the cost; the bytes are, and example-smart-home.md Section 4 measures them: a signature and
its Key's ID are 113 bytes of a 2,083-byte record. Both figures are to be measured on the device before the firmware
is built (Section 11). A device which reads an encrypted SC would add a decryption for every record it reads and a
wrapping Key to keep, which is why a display-only device is given clear SCs to read.

## 10. Changes from foundations.md

For checking against the master, this document departs from foundations.md as follows:

- Salting within an SC (foundations.md Section 3.6) is gone, with the reason for it: no identifier is a hash of content
  any more (records.md Section 2.5), so a Content Hash of a low-entropy payload names nothing a reader can look up, and
  the one hash left, the Content Hash, is of a submission text which carries IDs the attacker would have to know.
- The signature is over the submission text, a SignedText, and never over the payload with its metadata assembled by
  the verifier; the Content Hash is of that text (records.md Sections 2.5 and 3.1). A suite's Content Hash is no weaker
  than any hash its signature scheme uses internally, which makes Suite 1's and Suite 3's Type 5.
- The record cipher is XChaCha20-Poly1305 with a random nonce, in place of ChaCha20-Poly1305, so that no writer keeps a
  counter; the associated data is the SC and the period, the rest being bound by the signature.
- Key Grants are SecurityContextMemberKeys, one Object per SC and member with a Version per wrap (records.md Section
  2.2); periods are numbered within the SC and start with a KeyPeriod record which names the Chain.
- Wrapping Keys are Key records with a `use`, distinct from signing Keys; an SC which is a member holds one. A Key names
  its CipherSuite and its Device: a user Principal holds a signing and a wrapping Key for each suite on each Device,
  wraps are made for each Device, and private keys never leave the machine they were made on.
- Public keys are lists of the components' raw encodings, private keys are seeds, and nothing is X.509, PKCS or PEM.
- Suite 3 is added for encrypted SCs, a hybrid of Ed25519 and X25519 with ML-DSA-65 and ML-KEM-768.
- A Principal's Keys are recovered through a Recovery Key from a SLIP-39 seed, not by Sharding the private keys.
- A pool is consumed in one direction and a Peering in both directions has two; a receiver keeps the offsets it has
  accepted. The tag is specified: Poly1305 one-time, 32 bytes of pool, 16-byte tags.
- A Trusted Node writing as its own Author signs once and notarises nothing (records.md Section 4.2).
- A Shard is a SignedText signed by the Node which made it, with its tag beside it where there is a pool; the signature
  is over the text, not over a Content Hash of the Shard.
- CipherSuites are records with IDs in `1-000-002-000` to `1-000-002-ZZZ`, as Policies are, named by ID from the SC.

## 11. Open decisions

- [ ] **The margin after a rotation**: fifteen minutes is recommended; whether a Domain may set it by a Binding.
- [ ] **A Policy for decryptability**, so that a Trusted Node can require, without a human reviewer, that a payload
      decrypts under the key its period names (perimeters.md Section 5).
- [ ] **Independent review of the ramp scheme** and of the one-time Poly1305 construction before either is relied on.
- [ ] **Protection of a clear SC's records at rest** on a Node's own disk: left to the Node, or a bruce-db setting.
- [ ] **Measured costs on the ESP32-S3**: Ed25519 and SHA-512 per record, and the randomness source's rate.
- [ ] **A Wegman-Carter signature suite**, with its pairwise material; deferred, the place for it being Section 3.
- [ ] **The pool's top-up**, as peering.md Section 12 has it.
- [ ] **X-Wing's combiner**: the order of its inputs and its label checked against draft-connolly-cfrg-xwing-kem, and
      Suite 3's signing prefix reviewed, before Suite 3 is built (Section 3.3).
- [ ] **The Recovery Key's derivation labels**, and the Rust and Swift SLIP-39 implementations to use (Section 4.4).
- [ ] **Changing the Recovery Key**: how many enrolling Devices sign, and how the delay and the veto are enforced.
- [ ] **Admin operations on Devices**: a second factor, by a co-signing second Device or a hardware key, and a quorum of
      the user's other Devices which can revoke an enrolling one (Section 4.5).
- [ ] **The trust anchor**: which Key a Device pins first, so that it verifies the Principal's Keys from it rather than
      from the store's say-so (Section 4.6).
- [ ] **The unlock policy**: which Key Store operations prompt for a biometric or passcode each time, and which are
      silent (Section 4.6).
- [ ] **Leases, travel lock and hardware backends** (an HSM through PKCS#11, a hardware key, a key agent): later, with
      room left for them in the Key Store's interface; leases need a service which keeps state about clients, so not a
      Serve Node.

[bruce-id.md]: https://github.com/bruceskingle/bruce-id/blob/main/docs/bruce-id.md
