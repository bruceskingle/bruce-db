# Bruce's Database: Architecture

## 1. Introduction

### 1.1. Purpose and scope

bruce-db is a record store for many owners and many applications. It runs embedded in a program on an ESP32 with an SD
card, as a service on a computer, or in the cloud on DynamoDB and S3, and every copy replicates with every other, so
that a household's devices, its owners' computers and a cloud replica hold the same records. Its first application is
[Bruce's Smart Home](https://github.com/bruceskingle/bruce-smart-home). It is built so that a second application, and a
second household, require no change to it.

This document is the architecture of bruce-db and is the document to read first. It defines the terms, states the
model and the rules, and records the decisions they rest on. [design.md](design.md) remains the master copy of the
detail: the file formats, the DynamoDB table and the order of work. It is being brought into line with this document;
where the two differ, this document is authoritative, and Section 14 lists the differences. Appendix A records the
analyses the design rests on, each ending with the constraint it places on the architecture.

This document began as the record of a design discussion on 27 November 2026, prompted by building Security Contexts
and finding that the application's model and bruce-db's were not the same thing. It was reviewed and revised, decision
by decision, from 28 November to 1 December 2026, and rewritten in its present form on 2 December 2026.

### 1.2. Conventions

The key words MUST, MUST NOT, REQUIRED, SHALL, SHOULD, SHOULD NOT, RECOMMENDED, MAY and OPTIONAL are to be interpreted
as described in RFC 2119 and RFC 8174 when, and only when, they appear in capitals.

A word with a capital letter is a term defined in Section 2 and is used only in the sense defined there. An
abbreviation is introduced, in parentheses, at the first use of the term it abbreviates. Sections are ordered so that,
as far as the subject allows, a term is defined before it is used; where two terms define each other, the earlier
definition names the later one and Section 2 is the place to look it up.

Sections 3 to 12 state the architecture. Section 13 describes its first application. Sections 14 to 16 record what
changes elsewhere as a result, what is undecided, and the order of work. Appendix A is background.

### 1.3. Overview

The architecture rests on eight principles. The terms they use are defined in Section 2.

1. **There is one database.** Every record is identified by the hash of what it is, and every chain of identity begins
   at a Principal's keys, so that two records made anywhere, by anyone, never collide. Logically there is a single
   universal database. Every store, whether a device's SD card, an application's files or a DynamoDB table, is a
   partial copy of it. Replication is copies catching up with one another; nothing is ever renumbered or renamed to
   fit.
2. **A Version is an immutable value with an immutable identifier.** Changing a record makes a new Version; the old one
   remains what it was, and anything holding its hash may cache it indefinitely. All Versions of one Object share a
   second identifier, so that "the latest" has a name.
3. **Validity is decided per Domain.** A Domain is one owner's realm, whether a person's, a household's or an
   organisation's, holding the data of one or more applications. Who may read or write what is answered only by the
   Domain's own trusted nodes, from the Domain's security records.
4. **Security Contexts are the whole of access control.** A Security Context is a set of members with permissions, and
   keys. Every Object is in exactly one. Sharing with another person, another application or another organisation is
   adding a member.
5. **A Principal is an actor, not an application.** A person is a user Principal; a device or an installation of an
   application is a system Principal, which acts for a user by delegation or for itself.
6. **Every Domain has a perimeter.** A record enters a Domain once, through one of the Domain's trusted nodes, which
   checks who signed it and what they may do, and stamps it with its own time. Everything after that is copying between
   nodes which trust one another, or Shards held by nodes which are trusted with nothing.
7. **Replication is pulling from a cursor.** A node asks a peer for everything after the last change it saw, and stores
   what it receives. At scale the feed is divided into lanes, one for each trusted node writing to each Security
   Context, so that a reader's cost follows what it may see, not the size of the world.
8. **bruce-db knows nothing of what an application's data means.** Payloads are opaque bytes, and may be encrypted; the
   store acts only on the small set of fields kept in the clear beside them.

```mermaid
flowchart LR
    U[(The one universal database:<br/>every Entity named by its hash)]
    U --- D1[Device 1's store<br/>recent volumes of Bruce's data]
    U --- D2[Device 2's store<br/>recent volumes of Bruce's data]
    U --- A[Bruce's app's store<br/>all of Bruce's Domain]
    U --- C[(Cloud replicas<br/>Bruce's and Jeff's Domains, as Shards)]
    U --- J[Jeff's app's store<br/>Jeff's Domain, and what Bruce shares]
```

## 2. Terminology

Terms are grouped by subject and ordered within each group so that a definition uses only terms defined before it,
except where noted. Where a term is specified further in a later section, that section is cited.

### 2.1. Hashes and identifiers

- **Hash**: the SHA-256 digest of a sequence of bytes, or a digest of another algorithm announced by a prefix
  (Section 3.1).
- **ID** (identifier): the Hash which identifies a thing. Every identifier in bruce-db is an ID; there are no serial
  numbers or names in identifiers. An ID is written in base64 in records and in lowercase hex in file names.
- **Canonical JSON**: the single byte sequence bruce-db defines for a JSON value, so that two writers producing the same
  value produce the same bytes and so the same Hash (Section 3.3).
- **Identity Hash**: a Hash of an Identity Object (Section 2.2) in Canonical JSON. **Content Hash**: a Hash of a
  payload's bytes exactly as stored (Section 3.2).

### 2.2. Records

- **Entity**: a single record in the database, stored as Canonical JSON (Section 3.3). A **System Entity** is one
  defined by bruce-db, such as a Principal or a Security Context (SC), both defined in Sections 2.3 and 2.4. An
  **Application Entity** is one defined by an application.
- **Object**: an Entity which is in a Security Context (SC) and has a payload. The payload MAY be encrypted and is
  opaque to bruce-db. Most Objects are Application Entities. A System Entity may also be an Object: a Principal's
  DirectoryInfo, which holds what is said of a Principal within one SC, is defined by bruce-db but exists for the use
  of other Principals and of applications.
- **Identity Object**: a Canonical JSON object which describes an Object and whose Hash is the ID of that Object, so
  that anyone can check an ID against its Identity Object and nobody can make a second Object with the same ID. An
  Identity Object MAY be stored, as a Sequence's Descriptor is stored as the Sequence's first record, or MAY be left
  unstored where every party can construct it, as the Identity Object of a meter's reading at a time slot is.
- **Version**: one immutable value of an Object. An Object which changes has many Versions; one which never changes has
  one.
- **Version Time**: the time a Version is of, asserted by its writer and signed as part of the Version. It is not the
  time at which the Version was signed or stored: for an Observation it is the time of the thing observed, for a thing
  made or fetched the time of making or fetching (Section 4.3).
- **Absolute Hash**: the ID of a Version: the Hash of the Version's Identity Object, which includes the Content Hash of
  its payload (Section 3.4).
- **Relative Hash**: the ID of an Object: the Identity Hash of what the Object is about, carried by every Version of
  it, so that "the latest Version of this Object" is a question with a name (Section 3.5).
- **Base**: the Absolute Hash of the Version from which a Version was made, carried by the new Version. A first Version
  has no Base.
- **Sequence**: the store's structure for a collection: one hash key, holding Entities ordered by sort key. A
  Sequence's **SequenceType** is one of:
  - **Version Sequence**: all the Versions of one Object, in version order; or
  - **Application Sequence**: a collection of Objects kept by an application, such as all of one meter's readings.
- **Kind**: the second part of a Sequence's hash key, `<domain>/<Kind>/...`, which says which of bruce-db's own
  families of Sequences it belongs to: `principal`, `security.*` and `directory` for System Entities, and `data` for
  every Application Sequence. A Kind is bruce-db's; an application never defines one (Section 4.6).
- **DataSet**: the part of an Application Sequence which an application works with as a unit, such as one month of
  readings. A Sequence's **DataSetType** says how it is cut into DataSets, and is one of SingleRecord, List,
  OrderedList, Monthly, MonthlyFixedSlot or MultiQuery. A Version Sequence has no DataSets.
- **Observation**: a Version recorded by a node of something it measured or fetched, as opposed to something made.
  Several nodes may record Observations of one event, which are Versions of one Object.
- **ConflictResolutionPolicy**: a Sequence's rule for choosing among several Versions of one Object, one of **Ordered**
  or **KeepAll** (Section 4.3).
- **Descriptor**: a Sequence's first record and its Identity Object, from which its ID is made. It has a part in the
  clear, which the store acts on, and a part which only the application reads and which MAY be encrypted
  (Section 4.5).
- **Set**: an Application Sequence of IDs, used by an application as an index of things it enumerates, such as a Site's
  Sequences. bruce-db's own indexes are System Entities, not Sets (Section 6.7).
- **Blob**: a payload held outside the record files, in the blob store or in S3, identified by its Content Hash.
- **Volume**: the records of a Sequence for one period of its sort key, such as a month; the unit in which records are
  kept, copied, dropped and destroyed.

### 2.3. Domains and Principals

- **Domain**: an administrative realm, independent of every other: one owner, whether a person, a household or an
  organisation, and the data it holds for one or more applications. An owner MAY keep one Domain for everything or
  several, for any combination of applications and purposes. Every Entity is in exactly one Domain, named first in its
  hash key.
- **Principal**: an actor in the system, contained in exactly one Domain. A Principal's **PrincipalType** is one of:
  - **user**: a person; or
  - **system**: a program: a capture device, an installation of an application, or a service.
- **Actor** and **Subject**: an operation is performed by its Actor, the Principal executing it, on behalf of its
  Subject, the Principal whose authority is used. They MAY be the same Principal.
- **Delegation**: a record signed by a Subject which permits a named Actor to act for it with named permissions
  (Section 5.6).
- **Key**: a signing key pair belonging to a Principal. A Principal has a current Key and MAY have retired Keys; a Key
  is rolled when it is replaced by a new one.

### 2.4. Security Contexts

- **Security Context** (SC): the unit of sharing and the whole of access control: a set of members, each with
  permissions, and a set of keys. Every Object is in exactly one SC, through its Sequence (Section 6).
- **Permission**: one of **Read**, **Write**, **Admin**, **Replicate** and **Serve**, each independent of the others
  (Section 6.2).
- **Membership**: a record stating that a Principal, or another SC, is a member of an SC with a set of Permissions. The
  SC's keys reach the member through Key Grants (Section 8.6).
- **Edge**: a Membership whose member is another SC. The member SC is called the parent and the SC it is a member of the
  child. Every member of the parent holds in the child the intersection of what it holds in the parent and what the
  Edge's Membership grants (Section 6.3).
- **Root SC**: a Domain's own SC, whose record is the Domain's record. A Permission held on the Root SC is held on every
  SC in the Domain (Section 5.4).
- **Principal's SC**: the SC each Principal has of its own, identified by the Principal's ID, holding the Principal's
  record, Keys, Memberships and Delegations. A Principal holds Read and Write on its own SC by Rule (Section 5.4).
- **Owner**: a Principal with Admin on the Root SC of a Domain.
- **Founding**: making a Domain and its first Owner in one operation (Section 5.3).
- **Owning Principal**: of a Sequence whose writes must be transactional, the one Principal permitted to write to it;
  every other party proposes (Section 4.4). Such a Sequence is an **Owned Sequence**.
- **Rule**: a property which bruce-db makes true and which nobody can change (Section 5.4).
- **Policy**: a limit which a Domain's users place on themselves, recorded in the Root SC, which binds everyone, Owners
  included (Section 9).
- **CipherSuite**: a System Entity naming every algorithm and parameter an SC uses: its hash and keyed hash, signature
  scheme, key agreement and wrapping, record cipher, key derivation and Sharding scheme. Each SC's record names exactly
  one (Section 8.2).
- **Chain**: in an encrypted SC, a random start key for one period and the keys of every later period derived from it,
  one way, by the CipherSuite's derivation function (Section 8.6). **Key Grant**: a record in the SC wrapping, for one
  direct member, the key of the oldest period of a Chain that member may read.

### 2.5. Nodes and replication

- **Node**: one running instance of bruce-db with one store: a device, a user's computer, or a service. A Node has no
  Principal of its own; the program running it does.
- **NodeID**: the ID of a Node's store as a source of changes (Section 3.7).
- **Trusted Node** or **Serve Node**: a Node whose program's Principal holds Serve on a Domain's Root SC. It decides
  requests and notarises records for that Domain.
- **Replica**: a Node whose program's Principal holds Replicate on an SC. It holds a copy of the SC as written, or one
  Shard of each of its records. A **Domain Replica** holds Replicate on the Root SC, and so a copy of the whole Domain.
- **Client**: a program which uses a Node's store through its API without being a Node of the Domain: an application
  on a computer, or an installation reading a Domain of which its user is a member.
- **Perimeter**: a Domain's trust boundary: the line across which a record enters the Domain. It is enforced by the
  Domain's Trusted Nodes, wherever they run: the bruce-db library on a single user's computer or device, a household's
  computer, or the edge servers of a service (Section 7).
- **Ingestion**: a record entering its Domain for the first time, through a Perimeter.
- **Replication**: a record moving between Nodes which already hold it as valid.
- **Notary**: the Trusted Node which admitted a record at Ingestion and signed it with its own time.
- **Journal**: a Node's record of the changes it has stored, each with a sequence number, from which peers read.
- **Cursor**: the sequence number of the last change a reader received from a given source, which it presents to ask
  for what follows.
- **Lane**: in a store with several writers, the Journal of one Serve Node's writes into one SC, with its own dense
  numbering (Section 11.3).
- **Full Copy**: a reader's reconstruction of the current state of what it may see, by walking Sequences rather than
  replaying changes, used when it has no Cursor or has fallen too far behind (Section 11.4).
- **Sharding**: splitting a sequence of bytes into n **Shards** such that any k of them reconstruct it and any t of
  them reveal nothing about it, with t < k ≤ n (Section 8.8). A **Shard Group** is a set of n Replicas each holding
  one Shard of every record sent to the group.

### 2.6. Sharing between Domains

- **Card**: what one person gives another in order to be known to them: a Principal's record and current Keys, its
  self-issued display name, and its Domain's record with the Domain's public endpoints. It is exchanged once, by any
  means, and from it the recipient can reach the Dossier.
- **Dossier**: everything another Domain needs to verify a Principal over time: its record, its Keys as they are rolled
  and retired, and the Delegations it has granted, since its installations sign as Actor for it. It is the public part
  of the Principal's SC (Section 6.7). Without a Dossier, another Domain could check a signature only against the Keys
  in the Card, which go stale the first time a Key is rolled. A Principal's own Domain serves its Dossier by ID to
  whoever already holds the ID (Section 12).
- **Foreign Member**: a member of an SC which is a Principal of another Domain.

### 2.7. Applications

- **Application** or **App**: a program which keeps Application Entities in bruce-db, acting through the system
  Principal of its installation.
- **Site**: Bruce's Smart Home's own word for one household's installation. bruce-db has no such concept; a Site is a
  convention within a Domain (Section 13).

## 3. Identity

### 3.1. The hash algorithm

Every ID is SHA-256, with design.md's agility rule: an ID of 43 base64 characters is SHA-256, and an ID of any other
algorithm announces its algorithm by a prefix. An ID, once made, keeps its algorithm; only IDs made after a change of
algorithm use the new one. Which hash an SC's Entities use is named by the SC's CipherSuite (Section 8.2); the Root SC's
suite governs the IDs of the Domain's own Entities and of things found by its Nodes, so that every Node of the Domain
makes the same ID for the same thing.

### 3.2. Identity hashes and content hashes

There are two ways of making the bytes to hash:

- An **Identity Hash** is made from an Identity Object serialised as Canonical JSON (Section 3.3) with arrays
  forbidden. The rules exist so that independent Nodes which build the same identity, such as a meter and a time
  slot, in any order or spelling, produce the same ID.
- A **Content Hash** is SHA-256 of a payload's bytes exactly as stored, the ciphertext when the SC is encrypted
  (Section 8.3). The store MUST NOT canonicalise a payload: it stores the bytes the writer supplied and hashes those. An
  application SHOULD canonicalise every payload before storing it (Section 3.3), so that the same content is not given
  several IDs by differences in its spelling.

### 3.3. Canonical form

bruce-db's Canonical JSON is RFC 8785 (JSON Canonicalization Scheme) with three additions:

1. Strings are normalised to Unicode NFC.
2. A number which is not exactly representable as an IEEE 754 double, which includes every integer beyond 2^53 and every
   non-finite value, MUST be refused rather than rounded. Such a value is carried as a string. This is RFC 8785's own
   number rule, not a concession to JavaScript, and it is what lets a browser page and a Rust Node agree on a Hash.
3. A set is written as an array sorted by the Canonical JSON of its elements; a list keeps its order. JSON has no set
   type, so the writer states which arrays are sets, and the library's canonicaliser takes their paths.

Identity Objects MUST be in this form with arrays forbidden; there is one canonicaliser with a flag. Writers SHOULD put
payloads into this form, so that the same content from two writers gives the same bytes and so the same Content Hash,
but the store does not require or check it.

### 3.4. The Absolute Hash

An Absolute Hash is made in two steps. First the payload's Content Hash is computed. Then the Version's Identity Object
is formed from: the Relative Hash; the ID of the Principal which observed or made it; the Version Time; the Base, if
any; and the payload's Content Hash. The Absolute Hash is the Identity Hash of that object. Every Node holds the
payload's bytes as stored, clear or encrypted, so every Node can check that a Version is what it claims to be, whether
or not it can read it.

### 3.5. The Relative Hash

A Relative Hash is the Identity Hash of what the Object is about: for a thing found, such as a meter's reading at a
time slot, its Sequence and sort key; for a thing made, its creator, its time of making and a nonce. Every observer
computes it independently and obtains the same answer, which is what makes two devices' Observations of one event
Versions of one Object.

### 3.6. Salting within a Security Context

A Content Hash in the clear leaks a low-entropy payload: a reading at a known slot has a few thousand plausible values,
and an attacker holding the Hash of a clear payload, or the Identity Hash of a meter and a slot, can try them all.
Therefore:

- Every SC has a secret salt, made with the SC, wrapped for its members with the SC's other keys, and never rolled.
- Every Hash made within an SC, whether an Identity Hash or a Content Hash, and including Descriptors and Blobs, MUST
  be the keyed hash of the SC's CipherSuite, HMAC-SHA-256 in suite 1, keyed by the SC's salt. The same document in two
  SCs therefore has two IDs.
- bruce-db's own Entities in the Root SC and in a Principal's SC (Section 6.7), and the IDs of Domains, SCs and
  Principals themselves, use plain SHA-256: their inputs are Keys and nonces, they exist before any salt does, and a
  Principal's Dossier is public by design.

### 3.7. Node identifiers

A NodeID is the ID of a store as a source of changes: this Journal, these sequence numbers, these Lanes. It is distinct
from a Principal ID, which identifies an actor, and it is less durable by design:

- When a device's card is wiped its sequence numbers start again from one. If it kept its NodeID, a peer holding
  Cursor 1,042 for it would wait for 1,043 indefinitely. It therefore takes a new NodeID, which tells peers to start new
  Cursors, while its Principal, kept in its flash, is unchanged and what it observed before still ranks as it did.
- The two differ in number. A Node may hold stores for several Domains, with a Principal in each but one Journal, and a
  person has Principals and no Node.

A record therefore carries both: the ID of the Principal which observed it, by which the Ordered policy ranks and which
the audit trail names, and the NodeID through which it came, which is its Lane. What goes into a NodeID is the Node's
business, most likely its Principal and a store generation; the only requirement is uniqueness.

## 4. Records

### 4.1. Sequences

A Version Sequence holds one Object's Versions in version order, newest last. An Application Sequence holds a
collection kept by an application, cut into DataSets by its DataSetType. The store needs to know only which of the two
a Sequence is; everything about what its Objects mean belongs to the application.

An entry in an Application Sequence is either a copy of a Version or a pointer to one:

- The default pointer is the Relative Hash, meaning "the latest", which needs no update when the Object changes. An
  Absolute Hash is a pointer to a deliberate snapshot.
- Small immutable Observations, such as a reading or a sample, are held inline, and their Version Sequence is never
  materialised: a month of readings is one Query, never 1,488 Gets.
- Copies in place of pointers, for speed at a scale where the extra lookup matters, are a cache, to be added later.
- A Blob's ID is a Content Hash, so a Blob is a Version held in the blob store or in S3, with a pointer in the Sequence.

### 4.2. Versions and bases

An update carries as its Base the Absolute Hash of the Version it was made from. Two Versions with the same Base were
made concurrently; an application resolving them has the Base, its own Version and the other, which is a three-way
merge.

The store MUST NOT merge Versions, and MUST NOT accept change instructions in place of Versions. A Version is a value,
which can be cached, verified and compacted; an instruction is none of those, and cannot be applied to ciphertext.

### 4.3. Observations and the ConflictResolutionPolicy

Several Nodes may observe one event, as two devices sampling a battery at 08:41:15 obtain slightly different values of
the one true value. They write Versions of one Object, and the Sequence's ConflictResolutionPolicy, stated in its
Descriptor, says what the store does with them:

- **Ordered**: a fixed order over the Versions' metadata: the latest Version Time first, then the lowest observing
  Principal ID. The first is the head; a Node MAY drop the rest. This is the rule the store has always applied, now
  named. It serves Smart Home's readings, a re-fetch of a revised bill and the security records alike, and it is
  deterministic on every Node with no application code. No other order is defined until a use case requires one.

  The Version Time is what carries supersession, and the Principal ID is only the tie-break behind it, so a writer MUST
  set the Version Time as follows. For an Observation it is the time of the thing observed, such as the polling slot a
  sample is of, so that every observer of one event writes the same time and the tie is broken by Principal ID, the
  same way everywhere. For a thing made or fetched it is the time of making or fetching, so that a later correction, or
  a re-fetch of a revised bill, supersedes what went before, including an earlier Version by the same Principal, which
  the Principal ID alone could never order. The Version Time is never the clock at which the Version was signed, which
  would make the order between two observers of one event depend on milliseconds of latency.
- **KeepAll**: no choice is made. Every Version is kept in the Object's Version Sequence. An application reads the heads
  and resolves them, if it wishes, by writing a new Version with those heads as its Bases. This is the only form of
  "the application decides" the store can honour: the store runs on devices and replicates without any application
  present, so it cannot call one.

The following are not policies: averaging, which makes a new value and belongs in an application's own Sequence of
derived records; and oldest wins, which rewards backdating and has no use.

### 4.4. Owned Sequences and proposals

Where writes must be transactional, as when a seat is sold once or a sale is recorded with its reservation, a
Sequence names an Owning Principal in its Descriptor, and the Perimeter MUST refuse a write to it by any other
Principal. Other parties write to a companion Sequence of proposals: an ordinary Application Sequence in the same SC,
whose Descriptor names the target Sequence as the one it proposes to, and to which anyone with Write MAY append.

The decisions are made by application code, the decider, acting as the Owning Principal or as an Actor under its
Delegation, which follows the proposals Sequence from a Cursor as a Client of a Node (Section 10.3). It writes the
outcome: an accepted proposal becomes a new Version in the Owned Sequence, citing the proposal's Absolute Hash; a
rejected one becomes an outcome record beside the proposal. A proposal MAY carry an expiry, which is a reservation's
time to live. The proposer learns the outcome by Replication; nothing is sent anywhere. The same shape serves a request
to delete something held by another Domain and, later, a request to join a Domain.

The single place of decision is the Owned Sequence itself, not a single process. A write to an Owned Sequence MUST name
as its Base the Sequence's current head, and the Perimeter MUST refuse a write whose Base is not the head. Any number of
instances of the decider may therefore run at once: two which take the same proposal both attempt a write, one
succeeds, and the other sees the new head, reads again and finds the proposal decided. The order of decisions is the
order of the Owned Sequence's Versions, which every copy sees alike. No lease or fencing row is needed, and the rule is
trivially satisfied by a single decider on a device.

### 4.5. Descriptors

A Descriptor has two parts:

- In the clear, what the store acts on: the SC, the SequenceType, the DataSetType, the ConflictResolutionPolicy, and the
  Owning Principal if there is one.
- The application's part, which MAY be encrypted: what the Sequence is about, such as a meter's number, and a reference
  to the application's schema, if it has one.

The Sequence's ID is the Hash of the whole Descriptor in plaintext, so that members can check it; non-members, who
cannot read it, have no need to. The Descriptor is the Sequence's first record, at sort key `-`.

### 4.6. Hash keys

A hash key names no application thing. An application's Sequence has the hash key `<domain>/data/<ID>`; only bruce-db's
own Kinds, `principal`, `security.*`, `directory` and `data`, appear in hash keys. A server, a backup or DynamoDB sees
`<domain>/data/<hex>` and learns nothing of which applications are in use or what is kept; the IDs spread evenly over
DynamoDB's partitions; and listing by prefix, which DynamoDB cannot do, cannot be relied upon by accident. Whatever an
application enumerates, such as a Site's Sequences or an SC's Sequences, is a Set.

On disk, every `data` Sequence is placed in a directory by the leading hex characters of its ID, as Principals are, in
place of a list of split Kinds; the depth of the split is a setting of the store (Section 10.2).

### 4.7. Permanence of a Sequence's Security Context

A Sequence's SC is permanent, as it is in the hashed part of the Descriptor: it decides the Sequence's Lane, and a
Sequence whose SC could change would have to appear in two SCs' feeds. Moving data to another SC is copying it into a
new Sequence, which is checkable and agrees with removal by a new Chain. Deciding the division into SCs at the start
is therefore worth care; changing it later is a rewrite.

### 4.8. Schemas

Schemas belong to applications. bruce-db never reads a payload, so nothing the store does can depend on a schema; an
application which wants one names it in the application's part of the Descriptor. As advice to applications rather
than a mechanism: a schema's ID SHOULD be the Hash of its publisher's Key, its name and its major version, with no
nonce, so that every installation derives it offline and two applications agreeing a format share one; a minor change
is additive, and a new major version is a new schema and new Sequences.

## 5. Domains, Owners and Principals

### 5.1. The Domain

A Domain is one owner's realm: a person, a household or an organisation, and the data it holds for one or more
applications. It is the unit of ownership, of Policy, of backup, of export and deletion and, on DynamoDB, of
partitioning, its ID being first in every hash key. It is not an application: a Domain MAY hold the data of one
application or many, and an owner MAY keep a single Domain for everything or a Domain for each application, or any
combination, as it chooses. Nor is it a place: Bruce's house, its test copy and its offline copies are all his, so all
can be in one Domain, as Smart Home's Sites are.

### 5.2. The Domain record

A Domain is its Root SC. The Domain's record is the Root SC's record, and it is self-certifying: its ID is made from its
founder's first Key, the time it was made and a nonce, and the record is signed by that Key, so that anyone can check
that a Domain's record is its founder's. The record lists the Domain's public endpoints, such as its Domain Replica,
through which other Domains reach it. A Domain has no Keys of its own; its authority is its Admins'.

### 5.3. Founding

Founding makes the Domain and its first Owner in one operation: the founder's Keys first, then the Domain's ID from
them, then the founder's Principal in the Domain with the same first Key, as step 12 of the Object Store work built
it. Every Domain is founded. A copy, a demonstration or a test is founded too, by a throwaway founder whose Key is kept
with it. There is no unfounded state.

### 5.4. The Rules

The Rules are the properties bruce-db makes true and no Policy can change:

1. A Permission on the Root SC applies to every SC in the Domain. Admin on the Root SC is what Owner means; Read on the
   Root SC is permission to read everything; Replicate on the Root SC makes a Domain Replica; Serve on the Root SC makes
   a Trusted Node.
2. The Root SC MUST always have at least one Admin. A Membership record which would leave it without one is invalid.
3. Every Principal is contained in exactly one Domain, named in its Identity Object.
4. Every Object is in exactly one SC, through its Sequence.
5. Every Principal has an SC of its own, identified by the Principal's ID, on which it holds Read and Write without a
   Membership record; its record is the SC's record, so that Admin on the Root SC may change it (Section 6.7).

Nothing else is a Rule. In particular, the Owners' sight of their Domain is a choice: a household gives its Owner Read
on the Root SC; an enterprise whose Owners should have power but not visibility does not; and a compliance function
which must see everything is an SC with Read on the Root SC. Owners are subject to the Domain's Policies like anyone
else: under a Policy of "unanimous to delete" with one Owner dead, nobody can delete, which is the Owners' own choice.

### 5.5. Principals

A Principal is an actor, not an application. A user Principal is a person acting within one Domain, and may be used by
every application which keeps data in that Domain: Bruce's one Principal in his household's Domain serves Smart Home and
any other application he runs there, from one key file. Each installation of an application, and each capture device,
has a system Principal in the Domain which owns it: a device in its household's, an installation in its user's. An
installation reading another Domain's data has no Principal there; it is a Client, acting for its user, who is a member.

A person is therefore represented by as many Principals as there are Domains in which they act, by Rule 3. A person
who keeps several Domains, one for each application say, has a Principal in each. An employee of an enterprise with
Domains of its own is a Principal in the enterprise's Domain, distinct from the Principal they are in their own, with
Keys of its own, and an enterprise which keeps several Domains for its own reasons finds each of its people a distinct
Principal in each. An enterprise MUST use a Principal of its own Domain for what a person does as its agent, since that
is the Principal its Policies, its Delegations and its audit trail govern; it MAY nevertheless refer to the person's
personal Principal where the subject is the enterprise's relationship with the person rather than the person's acts for
it, as a human resources record naming an employee's own Principal does. Whether anything public links a person's
Principals is the person's and the enterprises' choice, not bruce-db's: it links nothing of its own accord.

PrincipalType is user or system and nothing else. What sort of system a Principal is, a device or an application, is
said of it in its records, not part of its type.

A reader from another Domain is a Foreign Member, not a Principal of the Domain: Jeff's Principal stays in his Domain,
and Bruce's Domain holds the Membership and a copy of Jeff's public records (Section 12).

### 5.6. Actor, Subject and Delegation

A request names the Subject whose authority is used and the Actor which made it. When the Subject is present, both
sign. When the Subject is away, as when an application replicates devices while its user's key file is locked, the
Actor alone signs and names a Delegation. A device acting for itself is both Actor and Subject.

A Delegation is signed by its Subject, states which Permissions the Actor may use, which MUST NOT include Admin, and
ends when the Subject's Membership ends.

### 5.7. Several Domains or several top-level Security Contexts

Whether an organisation uses several Domains or several top-level SCs within one Domain is a governance choice. A
top-level SC shares its Domain's Owners, Policies, Trusted Nodes and Replicas, and its Admins can be overruled by the
Owners. A separate Domain has its own of each and nobody above it, and shares only by explicit Membership and copies. A
group might use both: a Domain for each legal entity, and SCs for its divisions, with Chinese Walls (Section 9)
between them.

## 6. Security Contexts

### 6.1. Definition

An SC is members with Permissions, and keys, and nothing else. It is not an application: bruce-db neither knows nor
checks which application uses which SC. An application MAY keep SCs of its own, as Smart Home keeps `control` and
`data` under an SC named for the application, which is a convention the application uses to find them, not a
requirement.

### 6.2. Permissions

There are five Permissions, independent of one another and not a ladder:

- **Read**: be served the SC's records.
- **Write**: put records into the SC.
- **Admin**: manage the SC's members, and change its record, including its Policies.
- **Replicate**: hold every record of the SC and of the SCs under it, as stored, or one Shard of each as a member of a
  Shard Group (Section 8.8), and serve them to whoever can authenticate as a Principal the Domain
  knows. On the Root SC this makes a Domain Replica; lower down, a
  partial one. A Replica is a copy with a known address, and the Domain's security does not depend on its behaving: it
  provides durability, capacity, availability and reach (Section 11.5), never authority.
- **Serve**: decide requests about the SC and the SCs under it, enforcing the access control list, and notarise records
  into them. On the Root SC this makes a Trusted Node of the Domain.

The independence has consequences. Admin is not Read: an Owner who needs to see an SC is given Read, which is a signed
event in the SC's history. Write is not Read: a Client which only submits need not see. Replicate is not Read: the
cloud holds what it cannot open. Holding a key is not Read either: a Serve Node MUST refuse to serve a non-member
whatever keys that party has kept. Within a Domain the access control list is checked first and the key second; on a
Replicate-only store the key is the only control.

### 6.3. Edges

An SC MAY be a member of another SC. The member SC is the parent and the SC it joins is the child, and the Edge is a
Membership like any other, with the Permission set the Admin of the child states when adding it. A member of the parent
holds in the child the intersection of its Permissions in the parent and the Edge's Permissions, and so on through any
chain of Edges. The intersection is what makes groups safe to use: a team SC whose leads hold Admin in it can be given
Read in a project SC without its leads holding Admin there. SCs therefore form a directed graph in which loops are
allowed, since the intersection means that going round a loop can only remove Permissions, never add them; without it,
two Edges in a loop could lift a member of one SC to the Permissions the other grants.

### 6.4. Evaluating permissions

Permissions are read, not derived. What a Principal may do in an SC is its own Membership there, plus whatever it holds
on the Root SC, plus what flows along Edges from the SCs it is in: a few reads, bounded by the graph's depth, never a
walk over the Domain. The validity of each record was decided when the record was admitted (Section 7).

### 6.5. Membership records

Each change of Membership is a record of its own, so that the history is kept: a removal is a new record, and the old
one goes when compacted, as the member's Key Grants do. The history is the audit trail, and it is what a Chinese Wall
reads when "never" means ever.

### 6.6. Removing a member

Removing a member takes three protections, in this order:

1. The access control list, enforced by every Serve Node as soon as the record reaches it.
2. The member's Key Grants, which are removed.
3. For an encrypted SC, a new Chain, started and granted to the remaining members (Section 8.6), the old one closed to
   writers, so that whatever is written after the removal is under a key the member never had.

What remains exposed is what the member fetched before.

### 6.7. The Domain's indexes

bruce-db keeps the Sequences by which its own Entities are found. They are System Entities with hash keys of bruce-db's
own Kinds (Section 4.6), never an application's, and never Sets: an application enumerates its own things; bruce-db
enumerates these. Each lives in the SC it belongs to, so that who may read it is the SC's membership and nothing else,
and each is written by the Perimeter, acting as Notary, in the same transaction as the Ingestion of the thing it
indexes, so that an index is never behind the records it lists.

| Index | In the SC of | Sort key | Written at the Ingestion of |
| --- | --- | --- | --- |
| The Domain's record | the Root SC | `-` | the Founding, and each change of endpoints or Policy |
| The Domain's SCs | the Root SC | the SC's ID | an SC's record |
| The Domain's Principals | the Root SC | the Principal's ID | a Principal's record |
| The Domain's Nodes | the Root SC | the NodeID | a Node's record |
| The Domain's Policies | the Root SC | the Policy's ID | a Policy |
| Foreign Principals followed | the Root SC | the Principal's ID | the first Membership of a Foreign Member |
| An SC's record | each SC | `-` | the SC, and each change to it |
| An SC's Chains and Key Grants | each SC | the Chain, then the member | a Membership, rotation, removal, destruction |
| An SC's Memberships | each SC | the member's ID | a Membership, its history kept (Section 6.5) |
| An SC's Sequences | each SC | the Sequence's ID | a Descriptor |
| An SC's destruction Log | each SC | the period | a destruction event (Section 8.7) |
| A Principal's record and Keys | each Principal's SC | the Key's ID | the Principal, and each Key as rolled |
| A Principal's Memberships | each Principal's SC | the SC's ID | a Membership, the reverse of an SC's Memberships |
| A Principal's Delegations | each Principal's SC | the Actor's ID | a Delegation |

**The Root SC** holds only what is Domain-wide. By Rule 1 its readers are the Nodes with Serve or Replicate on it and
any SC given Read on it, such as a compliance function; nobody else is served the Domain's Principals, SCs or Nodes as
a list.

**Each SC** holds its own record, its Memberships, its Chains and the Key Grants which carry its keys to its members,
its index of Sequences and its destruction Log. A member with Read in the SC reads them, which is what lets a reader
find the SC's Sequences for a Full Copy (Section 11.4) and lets a Chinese Wall (Section 9) read a Membership history.

**Each Principal's SC** (Rule 5) holds the Principal's record and Keys, its Memberships, which are the reverse of the
SCs' Memberships, and its Delegations as Subject. The Principal reads and writes it; the Domain's Serve and Replicate
Nodes hold it by Rule 1; an Owner changes the Principal's record, to revoke it say, by Admin on the Root SC. Its public
part, the record, Keys and Delegations, is the Dossier (Section 12.3), which the Domain's endpoint serves by ID to any
holder of the ID; its Memberships are not public, since they would show which SCs the Principal is in and so where a
Chinese Wall runs. An SC which is a member of another has its Memberships in its own SC in the same way, which is how
"the SCs under it" in Replicate and Serve (Section 6.2) are found.

Three of the indexes are not evident from the rest of the document and are stated here because other sections depend
on them:

- **A Principal's Memberships** is how a Principal learns which SCs it is in, and so which Lanes to follow and which
  SCs a Full Copy walks (Section 11.4). Without it the question is a scan of every SC's Memberships, which no Node at
  scale and no Client may do.
- **The Domain's Nodes** is the list of the Domain's Replicas and Notaries as Nodes rather than as Principals: each
  record gives the NodeID, the Principal whose Keys sign its records, its store generation, and the endpoints at which
  peers pull from it. A Node writes its own record when its store is made and when its NodeID changes (Section 3.7).
  The Root SC's Memberships say which Principals hold Replicate and Serve; this index says where their stores are.
- **Foreign Principals followed** is what the periodic re-fetch of Dossiers (Section 12.3) iterates over, so that a
  Node need not scan every SC's Memberships for Foreign Members.

A Membership of a Principal in an SC is written into the SC and its reverse entry into the Principal's SC in one
transaction, by the Perimeter, not by the Admin who granted it, who may hold nothing in the Principal's SC. A Foreign
Member's SC lives in its own Domain; the holding Domain keeps a copy of its public part under that Domain's hash key
(Section 12.5).

## 7. Perimeters

### 7.1. Definition

Every Domain has a Perimeter, its trust boundary, which its Trusted Nodes enforce. It belongs to the Domain, not to a
store, in three ways. A Domain's Perimeter is enforced by all of its Trusted Nodes at once, and they are one Perimeter
because they apply one Domain's Principals, Memberships and Policies, not because they share code or a machine. A Node
whose store holds several Domains stands on the Perimeter of each Domain whose Trusted Node it is, and applies each
Domain's records to that Domain's Ingestions. A Replicate-only store admits records too, but has no Perimeter of the
Domain: it verifies and copies, and decides nothing (Section 7.2).

Where the Perimeter runs depends on the deployment. In the simplest case, one owner, one application and a few devices,
it is the bruce-db library itself; in a household it is the owner's computer and devices; in a hosted service it is the
edge servers. The checks are the same wherever they run, so that a record admitted by a household's own computer is
good when it is later shared with a cloud, with another person or with an organisation.

### 7.2. Two forms of ingress

**Ingestion** is a record entering its Domain for the first time: an application's put, a device's own sample, or a
record from a Foreign Member, such as Jeff writing into Bruce's SC. At Ingestion the Perimeter MUST:

1. check the signatures of Subject and Actor against the Principals' current Keys;
2. check the Subject's Permissions against the current Memberships;
3. refuse a Version Time ahead of its own clock beyond a margin; and
4. notarise the record, signing it with its own time.

**Replication** is a notarised record moving between Nodes which trust each other. The receiving Node MUST check the
signatures and that the Notary holds Serve, and then store the record. No clock is consulted.

### 7.3. Authority is checked once

A record's validity is decided at Ingestion and carried by the Notary's signature; nobody re-derives it from history.
An access decision is therefore a read of the current records, and a late-arriving record is subject to the store's
ordinary rule: the newest Version wins. This accepts two things: a Serve Node decides on the state it has, so a
removal made at one Node is enforced at another only once Replication brings it; and a Serve Node which has been
compromised can notarise what it likes, which thresholds (Section 9) and the audit trail answer.

### 7.4. Version time

The version of a record is the writer's Version Time (Section 4.3), not the Notary's time: for a sample, the time it is
of, so that two devices' copies tie and the Ordered policy picks one; for a re-fetch, the time of fetching, so that the
newer wins. The Notary's time is used for what must not be backdated: whether a Key or a Membership was valid when a
record was signed. Refusing a Version Time beyond the Perimeter's clock is what stops a writer winning every record for
ever with a Version dated 2099. A Version Time in the past is a claim, kept and harmless, so a device which was offline
for a week, or a member synchronising a day later, loses nothing.

### 7.5. The single-actor case

In the single-actor case the Perimeter protects not against a bad actor, there being none, but against clocks, bugs and
the future: records notarised correctly from the first day need no re-signing when the Domain is later shared.

### 7.6. Clients and Nodes

A Node deals with three parties. A Client, such as an application installation reading a Domain to which it does not
belong, is served records one at a time as its Memberships allow, and MUST NOT be served a list of a Domain's Principals
or of an SC's members. A Trusted Node enforces the Perimeter for the SCs it serves: it decides Ingestions and answers
Clients by the access control list, and to do so it MUST hold the Root SC and the record and Memberships of each SC it
serves (Section 6.7), whether or not it holds their data. A Replica holds the records of the SCs it replicates as
stored and hands them to whoever presents a key, deciding nothing about authority. On the Root SC the two Permissions
make a Trusted Node of the Domain and a Domain Replica; Smart Home's app and devices are both.

### 7.7. A user's computer is one trust zone

Any process running as a user can read that user's files, so filtering between that user's applications on one
computer is a convenience, not a control. The controls are at the Domain's Perimeter, between Nodes.

```mermaid
flowchart LR
    app([Bruce's app]) -->|Ingestion: check signatures,<br/>Permissions, time; notarise| mac[Bruce's Mac: Serve]
    dev([Device: its own sample]) -->|Ingestion, notarised by itself| d1[Device 1: Serve]
    jeff([Jeff, a Foreign Member]) -->|Ingestion at Bruce's Perimeter| mac
    mac <-->|Replication: verify signatures and Notary| d1
    mac -->|Replication, as Shards| cloud[(Cloud: Replicate only)]
    cloud -->|reconstruct and check| mac
```

## 8. Encryption

### 8.1. Encryption is end to end, and the application's choice

Whether an SC's records are encrypted is chosen by the application when it makes the SC, and recorded in the SC's
record. Bruce's Smart Home keeps its readings in the clear; a family tree application would encrypt. Where an SC is
encrypted, the encryption is end to end: the writer, an application Client holding the SC's key, encrypts the payload
before it is put; every Node, Trusted Nodes included, holds and copies the bytes as written and never decrypts them; and
a reader decrypts with the SC's key, recovered from the wrapped key in its own Membership with the private wrapping key
which it alone holds. No Node holds an SC's keys. A device which must read an encrypted SC is a member of it with a
wrapping key of its own, and pays the cost of decrypting what it reads, which is why Smart Home does not encrypt.

The store acts only on what is in the clear beside the payload: the hash key, the sort key, the Version's metadata and
the SC. The Perimeter checks signatures and Permissions on those, and an encrypted SC is enforced exactly as a clear one
is. Plaintext exists in Clients, and in clear SCs on every Node which holds them; nowhere else.

### 8.2. CipherSuites

Every algorithm and parameter an SC's protection depends on is named in one place, a CipherSuite: a System Entity, an
Identity Object whose Hash is its ID, listing the hash, the keyed hash used with the SC's salt (Section 3.6), the
signature scheme its Principals' Keys use, the key agreement and the wrapping of keys for members, the record cipher of
an encrypted SC, the derivation function of the ratchet (Section 8.6), and the Sharding scheme (Section 8.8) with its
field and evaluation points. Each SC's record names exactly one CipherSuite, and everything within the SC follows it.
The Root SC's suite governs the Domain's own Entities and the IDs its Nodes make.

Suite 1 is what is built or specified today, named rather than hard-coded: SHA-256 and HMAC-SHA-256; Ed25519; X25519
with HPKE for wrapping; ChaCha20-Poly1305 as the record cipher; HKDF-SHA-256 for the ratchet; and the packed Shamir
scheme of Section 8.8 over GF(2^8). A Key's record names its algorithm, as design.md has it, and it MUST be the
signature scheme of its Principal's SC's suite.

Because an SC has exactly one suite, a change of suite is not a roll of keys, which would leave an SC holding records
under two suites, but a new SC and a copy of the records into it, as moving data between SCs always is (Section 4.7).
That is the right shape for recovery from a broken primitive, where everything must be protected again in any case, and
it keeps every record's protection answerable from its SC's record alone.

### 8.3. Encrypted records

In an encrypted SC the payload of a Version is the ciphertext: the plaintext encrypted by the writer under the SC's key
for the record's period (Section 8.6) with the suite's AEAD cipher, the clear fields, the hash key, sort key, Version
metadata, SC, and the Chain and period of the key, bound as associated data, so that a payload cannot be moved to
another record and a reader knows which key to derive. The ciphertext is stored
verbatim, as every payload is (Section 3.2), and the Content Hash is the hash of the ciphertext. There is no envelope
and no second Object: the same record, the same bytes and the same ID are held on every Node and every Replica, and a
reader checks integrity when it decrypts, by the AEAD tag and by recomputing the Content Hash.

### 8.4. Signatures

A Version's signature, by its author, is over the actual bytes: the payload as stored, clear or encrypted, together with
the metadata which says what those bytes are, the hash key, the sort key, the SC, the Relative Hash, the observing
Principal, the Version Time and the Base. The metadata MUST be included, since a signature over the payload alone would
let a valid payload be re-filed under another record, time or Base and still verify. The signature is not over the
Absolute Hash: signing a hash in place of the bytes would make the signature rest on the hash's collision resistance,
and a future suite's Wegman-Carter code (below) is wanted precisely because such assumptions may fail, so it MUST take
the message itself. Every Node holds the bytes as stored, so every Node can verify the signature, whether or not it can
decrypt the payload, and one signature serves every copy of the Version, since every copy is the same bytes. A Shard
carries a signature of its own, by the Node which made it, over the Shard's bytes and metadata (Section 8.8); the
author's signature inside the record is checked once the record is reconstructed. The scheme is the SC's CipherSuite's,
Ed25519 in suite 1.

A future suite may use a Wegman-Carter message authentication code in place of a public-key signature, so that
authenticity holds against unlimited computation. The architecture treats it as another signature scheme, with two
differences left open (Section 15): it needs pre-shared one-time key material between each pair which verifies the
other, which Sharding can help distribute (Section 8.8), and a tag can be verified only by a holder of that material, so
that verification becomes pairwise rather than public.

### 8.5. Keys and members

An encrypted SC's keys are made by Admins' Clients, the first by the Client which makes the SC, and reach each member
wrapped under the member's public wrapping key, by HPKE in suite 1, in Key Grants (Section 8.6). A member's private
wrapping key lives only with the member: in a user's key file, in an installation's or a device's own secrets. A Trusted
Node holds none of them; it stores and serves Key Grants without being able to open them. A member which is itself an SC
has a wrapping key pair of its own, held by its members through its own Key Grants, so that one Key Grant to a parent SC
serves every member of the parent.

### 8.6. Period keys, Chains and rotation

An encrypted SC's records are encrypted under a key for the period of their sort key, a month say. The keys come in
Chains: a Chain begins with a random key for one period, and the key of each later period is derived from the one before
by the suite's one-way derivation function, HKDF in suite 1. Derivation is done by Clients, never by a Node: a writer
derives forward from a key it holds to the period of the record it writes, a reader to the period of the record it
reads, and every member derives the same key for the same period with no coordination. Nobody derives backwards: a key
for March gives April, never February. A record names its Chain and period in the clear (Section 8.3).

**Key Grants.** A member receives a Chain through a Key Grant, a record in the SC which wraps for that member the key
of the oldest period of the Chain it may read. The Admin's Client granting a Membership writes a Key Grant for the
current Chain at the current period, so a member admitted today reads nothing earlier. Key Grants are records of their
own, one for each direct member and Chain, not fields of the Membership, so that they can be written a few at a time, by
any Admin's Client which holds the Chain, and completed later if the Client which began them fails: a Client rotating or
removing writes its own Key Grant first, then the others, and any Admin's Client, on its ordinary pull, compares the
SC's Memberships with the Chain's Key Grants and writes those missing. A member without a Key Grant for a Chain it
should read waits, and its application shows the key as not yet available rather than the record as missing. A direct
member which is an SC takes one Key Grant for all its members (Section 8.5).

**Rotation.** Any Admin's Client MAY start a new Chain at any time, a fresh random key for the next period granted to
every current member, and an encrypted SC's record names a rotation interval, a year say, after which the first Admin's
Client online starts one. A writer MUST encrypt under the newest Chain it holds, so that a leaked period key, which
derives every later key in its Chain, is useful only until the next rotation. Removing a member (Section 6.6) starts a
new Chain in the same way and closes the old one: a writer MUST NOT write under a closed Chain, and one which lacks its
Key Grant for the new Chain waits for it. A compromise of a member's wrapping key is not answered by rotation, since
every new Chain is granted to that member too; the answer is removal, as it is in every scheme in which a member who can
read can leak.

**Destruction** (Section 8.7) moves a Chain's start forward: the Admin's Client derives the key of the period after the
destroyed one, writes it to every member as a new Key Grant, and the old Key Grants go. Chains run forward for exactly
this reason: the oldest key can be destroyed without touching the newer, and retention deletes oldest first.

### 8.7. Destruction

Destroying a key is deleting the data it protects, which organisations accept as deletion and which reaches the copies a
Domain cannot: backups, Replicas, and other Domains' copies. A destruction Policy (Section 9) deletes a period's Volume
on every Node and removes its key from every Key Grant, moving each Chain's start forward (Section 8.6), and each Serve
Node signs a destruction event into a Log. The Log is an audit trail, not a proof, since nobody can prove a copy was not
kept. A read into a destroyed period MUST answer "destroyed", from that record, not "missing". A late record for an
expired period has no key to be written under and is dropped at the Perimeter, being due for destruction in any case.

### 8.8. Sharding

Encryption protects a record for as long as its cipher stands. Sharding protects it by distribution instead: a record
split into n Shards held in n places, of which any k reconstruct it and any t reveal nothing about it, is private
against anyone holding fewer than t Shards whatever computation they command, and survives the loss of n - k of them.
bruce-db uses a packed Shamir ramp scheme, byte-wise over GF(2^8) (GF(2^16) where n + k exceeds about 250), the field
and evaluation points named by the CipherSuite, n, k and t chosen for each use and recorded on every Shard. Each Shard
is |S| / (k - t) the size of the payload, so the whole costs n / (k - t) times the payload; between t and k Shards leak
partial information, which is the ramp's trade and MUST be stated wherever the parameters are chosen. With t = k - 1 and
k = n the scheme is plain XOR splitting, which is used as the fast case. Field arithmetic MUST be constant-time, with no
secret-dependent table lookups. The brief this rests on is the handover document "Information-theoretic authentication
and secret-shared storage"; its ramp construction is to be independently reviewed before it is relied on (Section 15).

The order of operations is fixed. The record as stored, ciphertext if its SC is encrypted and clear otherwise, is split
into Shards by the Node sending it, with fresh randomness, never reused; and each Shard is signed by that Node over the
Content Hash of the Shard's own bytes and its metadata, so that anyone, a Replica included, can verify a Shard before
storing or reconstructing from it, and a tampered, swapped or replayed Shard is refused. The author's signature travels
inside the record and is checked once the record is reconstructed. A Shard is an Object of its own, carrying in the
clear the Version's Absolute Hash, its Sequence and sort key, its SC, its index, n, k and t, the field, the original
length, which entropy sources made its randomness, and the sending Node's signature. A clear SC's records in a Shard
Group are private by distribution alone; an encrypted SC's are protected twice. A record is marked
information-theoretic only when an unconditioned hardware source contributed to its randomness; otherwise it is marked
computational and may be sharded again later. Randomness MUST NOT be stretched with a cipher or a pseudo-random
generator, which would silently downgrade the mark.

Where it is used:

- **Cloud Replicas.** On a Domain's own premises records are held as written, clear or encrypted as their SC is.
  Replicas run by cloud service providers are instead a Shard Group: n Replicate members of the Root SC, each receiving
  one Shard of every record, each a Lane of its own, named with k and t in the Domain's record. A provider holding
  fewer than t Shards learns nothing, whether the SC is clear or its cipher is broken, and the Domain survives the loss
  of n - k providers. A Replica indexes and feeds Shards by the carried Hash exactly as it does records; a Full Copy
  reads k Replicas of the group (Section 11.4); a device drops a Volume only when all n have acknowledged it
  (Section 11.5).
- **Recovery of a Principal's Keys.** A user shards the private Keys of their Principal into n Shards printed as QR
  codes and given to people they trust, so that any k of those people can restore the Keys when every online copy is
  lost, or has been deliberately destroyed to defeat compelled disclosure, while fewer than t of them, alone or in
  collusion, learn nothing.
- **Exchange by message.** Records exchanged between stores by email or as UDP packets, where a message may be lost or
  read in transit, are sent as Shards, one to a message or packet, surviving the loss of n - k of them and private
  against an interceptor who takes fewer than t.
- **Key material for a future suite.** The pre-shared material a Wegman-Carter suite needs (Section 8.4) can be
  distributed as Shards over several paths, the user judging how many interceptions are likely and choosing t
  accordingly.

### 8.9. Not covered

A clear SC's records on a Node's own disk, Smart Home's readings on a stolen SD card say, are not covered. That is the
Node's own protection, such as flash encryption on a device or FileVault on a Mac, and an open question (Section 15).

## 9. Policies

Policies are the users' own limits on their Domain: signed records in the Root SC which bind everyone, Owners included.
They are evaluated by the Perimeter when a record is ingested, against the Policies in force at that time.

There is a small fixed set of forms a Policy may take, not a language, because a device evaluates them too:

- **Thresholds**: for each sort of action, who must approve and how many: all Owners to delete the Domain, all the
  others to eject an Owner, two security officers to grant Read in a human resources SC. An action collects signatures
  until it meets its threshold; a record with several signatures is one record.
- **Chinese Walls**: two SC graphs such that no Principal has Read or Write in both, counting what flows through Edges
  and, as the Membership history is kept, counting ever: someone once in one may not join the other, as knowledge
  cannot be taken back. Adding an Edge is checked for every Principal it moves, since one Edge is the way to breach a
  Wall at scale.
- **No Foreign Members**: an SC which may not be shared outside the Domain.
- **Retention and destruction**: how long an SC's records are kept, by the period of their sort key, after which the
  Volume is deleted and its key destroyed. Security records, Descriptors and the Walls' history are never subject to it.

A Policy states what is needed to change it, chosen by whoever makes it, so that "unanimous to delete" means something.
The defaults are a household's: any Owner acting alone, no Walls, nothing destroyed. The system limits what it grants,
not what people do: a member can always pass on what they have read.

## 10. Nodes and stores

### 10.1. Three ways to run bruce-db

There is one engine and one API, so that an application does not know which it has:

- **Embedded, alone**, on a capture device: one process, the firmware its only Client, one writer.
- **A local service**, on a user's computer. Several applications on one computer share one store through a service
  process on a localhost socket, not through shared files: the first application to open the store takes its lock and
  serves it, the others connect as Clients, and when it exits the next opener takes over. A sandboxed application
  cannot read another's files but may open a socket, so this is also what the App Store allows. An application MAY
  equally keep a store of its own, since every store is a partial copy of the one database and replicates with the
  others: Smart Home need not move its store to share with a second application.
- **A cloud storage service**: the same engine behind the same API on DynamoDB and S3, `bruce-db-aws` being the
  reference implementation, which a user deploys into an AWS account of their own or pays someone to run. It is given
  Replicate on a Domain's Root SC and holds the Domain as Shards (Section 8.8). Discovering services and their prices is
  an application-level matter, for later.

A Node's own store is always a bruce-db file store, and a service is a peer it replicates with, so that every Node works
offline.

### 10.2. Layout of a file store

How a file store lays its records out on disk is that Node's own business. The layout is never replicated, since the
hash key is the contract and DynamoDB has no directories. The layout is therefore a setting of the store, written to
`state.json` when the store is created and read from there thereafter. Today it is the depth of the split of a Kind's
Sequences into directories by the leading hex characters of their IDs, one level of two characters by default; later,
if a Domain ever has very many small Sequences, it will include how they are packed into files. Changing a store's
layout is a rebuild by Full Copy from a Replica. The reasoning, FAT's directory limits and the cost of a cluster per
file, is in Appendix A.2.

### 10.3. How application code runs

bruce-db never calls application code: the store runs on devices and replicates with no application present
(Section 4.3). Application code which must act when records arrive, such as the decider of an Owned Sequence
(Section 4.4), an application keeping a derived Sequence up to date, or a display refreshing, attaches to a Node as a
Client and follows changes. A Node MUST let a Client follow a Sequence, or an SC, from a Cursor, receiving each change
once and in the Node's order, which is the same feed a peer Node replicates from (Section 11), and a Node SHOULD wake a
waiting Client when a change arrives rather than make it poll. On a device or the local service that is a long poll on
the socket; in the cloud it is the Lanes of the SCs the Client may read.

Resilience comes from the data, not from running one copy of the code. A Client which writes in response to what it
reads does so under the ordinary rules, and where the write must be the only one, as in an Owned Sequence, the
Base-is-head rule of Section 4.4 serialises the writers, so that several instances of the same Client may run and the
loss of any one of them loses nothing. A backend MAY use its own change stream to wake Clients, as DynamoDB Streams
feeding a Lambda does, all items of one hash key reaching one stream partition in commit order, one invocation at a
time, or
as Firestore triggers do; that is an optimisation of the same contract, and following the Lanes by polling MUST remain
sufficient on every backend (Appendix A.4).

## 11. Replication

This section explains how copies stay in step, from the smallest case to the largest, because it is the part of the
system which is hardest to see and easiest to get wrong.

### 11.1. One writer, one counter

A capture device writes every record it stores to its Journal and gives each a sequence number, one more than the last.
The numbers are given in the order in which the records become visible, because the device is the only writer. A peer,
such as Bruce's application, asks for everything after 1,042, receives the records in order, and remembers the last
number received as its Cursor. Nothing can be missed: a record numbered 1,043 cannot appear after the application has
seen 1,044.

```mermaid
sequenceDiagram
    participant D as Device (writer)
    participant A as App (reader)
    A->>D: changes since 1042?
    D-->>A: 1043, 1044, 1045 (in order)
    Note over A: Cursor = 1045
    A->>D: changes since 1045?
    D-->>A: nothing yet
```

The feed carries every SC the device holds, including records it received from elsewhere, each given the device's own
number when stored. A reader which may not see some SC is served the rest, and its Cursor is still one number. A reader
keeps one Cursor for each peer it pulls from.

### 11.2. A household: several Nodes, every one a peer

Bruce's two devices and his application each pull from the others. Because every put is idempotent, the newest Version
winning, order and repetition do not matter and the three converge. A record from device 1 reaches the application, and
from the application reaches device 2; it does not come back, as each Node leaves out of its feed what came from the
peer asking. A Node serving changes keeps no state about who pulls from it: the request carries the Cursor, and the
Node remembers nothing.

```mermaid
flowchart LR
    d1[Device 1] <-->|changes since Cursor| d2[Device 2]
    d1 <-->|changes since Cursor| app[Bruce's app]
    d2 <-->|changes since Cursor| app
```

The Journal is kept by the hour. An hour is compacted into the Sequences' files soon after it ends, and the compacted
hour is kept for a few days, so that a peer catching up reads hours, in order, and never the files. A peer further
behind than the hours kept is told so and makes a Full Copy: it notes the newest number compacted as a watermark, walks
the Sequences' files, then follows the feed from the watermark, which brings whatever changed meanwhile.

### 11.3. Many writers: the cloud service and Lanes

A cloud store has no single writer. Bruce's Mac, Jeff's Mac and an organisation's edge servers all put records into one
DynamoDB table, and no single counter orders them. The answer is Lanes: each writer keeps a counter of its own for each
SC it writes to, and the feed is one Lane for each pair of SC and writer, partitioned by that pair and sorted by the
counter. A reader keeps a Cursor for each Lane it follows, and follows only the Lanes of SCs it may read. Its cost
follows what it may see, not the size of the table.

**A writer is a Serve Node, never a person.** Every record enters the table through a Serve Node, which checked and
notarised it (Section 7), and the Lane is that Node's, identified by its NodeID. A chat room with a thousand member
Principals has as many Lanes as the organisation has edge servers writing to the table, a handful, not a thousand. Each
message still carries the member's Principal ID as its observer, which is what the Ordered policy and the audit trail
use. In the household, the devices' Observations reach the cloud through Bruce's Mac, so the Mac is the writer of the
cloud's Lanes; a device, having Serve, could push directly and would then be a Lane of its own.

The number of Serve Nodes writing to an SC is therefore a cost to be weighed when a Domain's servers are laid out: every
reader of the SC carries a Cursor for each of them and Queries each Lane which has moved. The quantification, and the
case of thousands of Serve Nodes, are in Appendix A.3.

```mermaid
flowchart TD
    subgraph lanes[Lanes in the cloud: one per SC and writer]
        l1["(data, Bruce's Mac): 1 2 3 4 5 ..."]
        l2["(data, Jeff's Mac): 1 2 3 ..."]
        l3["(root, Bruce's Mac): 1 2 ..."]
    end
    j([Jeff: Read in data]) -->|Cursors: data/Bruce's Mac 5, data/Jeff's Mac 3| l1
    j --> l2
    n([A new device: Serve on root]) -->|also follows root| l3
```

Four requirements make a Lane safe, each for a reason:

1. **Numbers in a Lane MUST be dense**: 1, 2, 3, with no gaps. DynamoDB shows a reader an item a moment after it lands,
   with no promise how long, so a reader could be shown 90 before 89. With dense numbers the reader sees the gap, stops
   at 88 and tries again later; without them it would advance to 90 and lose 89 for ever.
2. **A Lane item MUST be written in the same transaction as its record**, as a small item in the table beside the
   record, not as an index over it: an update moves a record's number, which would leave a hole in a Lane built by an
   index, and a feed item needs a lifetime of its own. The transaction costs about four times a plain put, under a
   dollar for all of Smart Home's records, and spares the reader any reconciliation.
3. **Each SC MUST have a summary**, holding each writer's latest number, so that a reader asks one question to learn
   which Lanes have moved and reads only those. Each writer updates only its own entry. The summary is a hint, not the
   truth: a writer MUST update its entry at most about once a second, outside the record's transaction, coalescing the
   writes in between, and a reader MUST tolerate an entry which lags by that much, which costs it only a delay of that
   length. The entry is also the counter's durable copy, but a writer which restarts does not trust it: it Queries each
   of its Lanes for the highest number present, one small Query each. How the summary is stored is the backend's
   choice, within what Appendix A.4 requires: on DynamoDB a partition with one item per writer, on Firestore one
   document per SC with one field per writer.
4. **Feed items expire, and the expiry is logical.** Items expire after ninety days, say, so that the feed does not
   grow without limit. A reader MUST treat an item as gone at its expiry time, whatever DynamoDB has or has not yet
   deleted, and a writer MUST give each item an expiry no earlier than the one before, so that the live part of a Lane
   is always a gapless suffix. A reader whose Cursor is below the oldest live number has missed something it can never
   fetch, and makes a Full Copy; a gap above its Cursor means a write in flight, and it waits.

### 11.4. Starting fresh: a Full Copy from a Replica

A new device, or a Node too far behind, does not replay the Lanes from the beginning, which would be every Version ever
written. For each SC it may see, it first reads the summary, the current number of every writer, as its watermarks;
then the SC's Sequences from the Domain's indexes (Section 6.7); then each Sequence's current state, a Volume at a
time, newest first, each a Query paged by sort key. When the walk is done it follows the Lanes from the watermarks,
which brings anything which changed meanwhile. A device which keeps only recent Volumes stops the walk after them. This
is the file store's copy and watermark, carried out over Queries. From a Shard Group (Section 8.8) the same walk reads
k of its Replicas and reconstructs each record from its Shards.

```mermaid
sequenceDiagram
    participant N as New device
    participant C as Cloud Replica
    N->>C: summary of SC data?
    C-->>N: app at 5, device 1 at 3 (watermarks)
    N->>C: Sequences of data?
    C-->>N: the index of data's Sequence IDs
    loop each Sequence, newest Volume first
        N->>C: Query current state, paged
        C-->>N: records, or Shards
    end
    N->>C: Lane (data, app) after 5? Lane (data, device 1) after 3?
    C-->>N: what changed during the copy
```

### 11.5. Tiering: devices which forget, Replicas which remember

A Replica is storage without trust: where a Domain keeps the copies it cannot keep on hardware it trusts, run by an
operator who is trusted with availability and nothing else. It serves four purposes:

- **Durability**: an off-site copy of the Domain which survives a fire or a failed card; the cloud service of
  Section 10.1, given Replicate on the Root SC and nothing else.
- **Capacity**: a device drops Volumes it can no longer hold once the Replica holds them, as below.
- **Availability**: an always-on endpoint, listed in the Domain's record, while a household's computer sleeps and its
  devices sit behind a home router: where a new Node makes its Full Copy, where a Foreign Member fetches shared records
  and, if their SC is encrypted, decrypts them with the key its Membership wraps for it (Section 8.5), and where the
  Domain's Dossiers are served.
- **Reach**: several Replicas in several places are several Replicate members, each a Lane of its own, so that a Domain
  is copied wherever its owner chooses without any of those places deciding anything. Replicas at cloud service
  providers form a Shard Group (Section 8.8), each holding one Shard of every record, so that no provider holds enough
  to read anything even if the record cipher fails.

What a Replica does not provide is authority. It cannot ingest, so a write needs a Trusted Node awake: a Foreign Member
may read a shared SC from the Replica at any hour, but its write waits for the Domain's Trusted Node, or for a Trusted
Node the Domain chooses to run in the cloud, which means trusting that operator with the Perimeter and with every clear
SC. Nor can a Replica
enforce the access control list, since it cannot be trusted to; the control on what it hands out is the key
(Section 6.2), and refusing or throttling parties it cannot authenticate is hygiene, not security.

Tiering is the second purpose at work. A Domain gives its cloud service Replicate on the Root SC, and a Node with Serve
pushes the Domain to it, as Shards to a Shard Group (Section 8.8); the cloud is the writer's destination, written to
over its API as a Client of it. A device whose card is filling drops its oldest Volume once the Replica has
acknowledged holding it, which it knows from the push, or, for a Shard Group, once all n Replicas have. A query into a
dropped Volume fetches that range from the Replica, a page at a time, not a record at a time; offline, the range is
simply absent and is shown as such. The unit is the Volume throughout, so that "dropped" is distinguished from "never
had" without a round trip for each miss.

### 11.6. Proposals to an owner

Where a Sequence is Owned (Section 4.4), Replication is also how requests reach the owner: a Client appends a proposal
to the companion Sequence, the owner's decider, following that Sequence as Section 10.3 describes, receives it with the
next change, decides, and writes the outcome, which the proposer sees in its next pull. Nothing is pushed between Nodes
and nobody waits on anybody: a reservation holds for as long as its expiry says, and a buying order which reaches the
owner before then is honoured.

### 11.7. Copies across Domains

A record Bruce shares with Jeff is held in both Domains. Jeff's store keeps it as its author wrote it, encrypted under
Bruce's SC's keys if that SC is encrypted, with the author's signature, so that Jeff can prove who wrote it and cannot
change it. Jeff's retention
rules apply to Jeff's copy as Bruce's apply to his. A recall or a request to delete is a proposal to the other Domain,
which it may honour or not; the system never enforces one Domain's wishes on another's store.

## 12. Sharing across Domains

### 12.1. Cards

Two people start with Cards. A Card is a Principal's record and current Keys, its self-issued display name, and its
Domain's record with the Domain's public endpoints. All of it is public in the cryptographic sense, and all of it is
self-certifying by Hashes and signatures. What no Hash can certify is that the Card belongs to the human it names,
which is settled as every end-to-end system settles it: by the channel it came through, or by comparing a fingerprint
of the Principal's ID, shown as a picture drawn from it on both screens. Cards are exchanged by any means: a file by
email, or phone to phone, one showing a QR code the other scans. A QR code carries the endpoint, the ID and a one-time
token, and the phone fetches the rest, the whole Card being too large to scan comfortably.

A Card MAY be protected by a passphrase, passed independently, which also encrypts it with the key file's scheme.
Public does not mean desirable for everyone to know: the passphrase keeps the Card from uninterested third parties in
transit, a layer of its own, while the fingerprint remains the check of authenticity.

### 12.2. Either party may start

Jeff sends his Card and Bruce adds a Membership naming Jeff's Principal; or Bruce sends an invitation, his Domain's
record and the SC on offer with a one-time token, Jeff's application answers with his Card and the token, and Bruce's
application admits on sight of a valid token. Both are the join flow already built, with "make a Principal in Bruce's
Domain" replaced by "send the Principal you already have".

### 12.3. The Membership is the trigger

A Membership whose member is a Principal of another Domain, which the Principal's record makes plain and its ID makes
unforgeable, tells Bruce's Serve Nodes to fetch and follow that Principal's Dossier, the public part of the Principal's
SC (Section 6.7). The Dossier is served by the Principal's own Domain, at the endpoints its Domain record lists, to
whoever already holds the Principal's ID, with no authentication, since all of it is public and an ID is an unguessable
Hash. The endpoint MUST NOT list Principals, MUST
answer an unknown ID exactly as it answers one it may not serve, and SHOULD throttle a source which asks for many. A
Dossier is a handful of records, so it follows no Lane: Bruce's Nodes re-fetch it periodically, and at once when a
signature names a Key they do not hold or fails against those they do.

### 12.4. The other direction is ordinary

Jeff pulls the shared SC from Bruce's Perimeter as the Read member he is, authenticated by his own signature, verified
against his Dossier. Jeff's write into Bruce's SC is an Ingestion at Bruce's Perimeter, notarised by Bruce's Node, and
takes its place in Bruce's Lanes; Jeff's Domain never sees it.

### 12.5. No special Security Context

Any SC MAY hold a Foreign Member; what is special is the member, not the SC. An SC which must never be shared carries
the "no Foreign Members" Policy. Copies of another Domain's records are kept under that Domain's own keys, so that a
Node tells its own records from copies by the Domain in the hash key.

### 12.6. Discovery

Discovery without an exchange of Cards is a later layer, of two standard shapes: a handle under a DNS name the person
controls, such as `jeff@skingle.org`, resolved to the Domain record at a well-known path, as WebFinger does; or a
directory run by a cloud storage service. Neither removes the fingerprint check for anyone who cares.

### 12.7. Smart Home 0.6.0

For Smart Home's 0.6.0, Jeff joins as a Principal of Bruce's Domain, as step 12 built. This migrates cleanly to the end
state: a foreign Membership is an additional record, not a change to any existing one.

## 13. Bruce's Smart Home on bruce-db

### 13.1. A walk through

Bruce founds a Domain. That makes his user Principal and the Domain together, with his Keys in a key file, and makes him
its Owner: Admin on the Root SC, which is Admin everywhere. His copy of Smart Home, running on his Mac, makes a system
Principal of its own in his Domain and is given Replicate and Serve on the Root SC: it holds everything and it decides.
He signs a Delegation letting it act for him with Read and Write while his key file is locked.

He adopts two capture devices. Each is a system Principal of his Domain with Replicate and Serve on the Root SC, so each
holds a copy and each polls the meters and the batteries and writes what it observes. The application makes two SCs,
`control` and `data`, as a convenience; the devices write to `data`. Everything replicates among the three Nodes.

He wants a copy off site, so he gives two cloud storage services Replicate on the Root SC, and nothing else, as a Shard
Group. His Mac pushes one Shard of every record to each; neither service can read anything alone, and his Nodes
reconstruct from both. Smart Home's records are in the clear on his own Nodes, since he chose not to encrypt them. Later
his devices drop their oldest Volumes once both services hold them.

Jeff, in Australia, has a Domain of his own. He and Bruce exchange Cards. Bruce gives Jeff's Principal Read on `data`;
Jeff's application pulls `data` from Bruce's Perimeter, and Bruce's Nodes keep Jeff's Keys current from Jeff's Domain,
so that they can verify his signature when he asks. Jeff never has a Principal in Bruce's Domain, and Bruce's Domain
never holds anything of Jeff's but a Membership and a copy of his public records.

```mermaid
flowchart TD
    subgraph bruce[Bruce's Domain]
        root[Root SC: Bruce is Admin]
        root -->|parent of| control[control]
        root -->|parent of| data[data]
        mac([Bruce's app: system Principal<br/>Replicate, Serve on Root SC])
        d1([Device 1: Replicate, Serve on Root SC<br/>Write in data])
        d2([Device 2: Replicate, Serve on Root SC<br/>Write in data])
        bruceP([Bruce: user Principal<br/>Admin on Root SC, Read and Write in data])
        bruceP -.->|delegates Read, Write| mac
    end
    cloud[(Cloud Replicas, a Shard Group: Replicate on Root SC<br/>each holds one Shard of every record)]
    mac <-->|Shards| cloud
    jeff([Jeff: a Principal of Jeff's Domain<br/>Read in data])
    jeff -->|pulls data| mac
```

### 13.2. What the application does

- **Profiles are Sites**, within one Domain for each owner, which is Smart Home's choice rather than a Rule: one
  Founding, one user Principal in the key file, devices admitted once. The rename of profiles to domains on 25 November
  2026 was right for bruce-db and half wrong for the application.
- **The application's installation** has a system Principal in the owner's Domain with Replicate and Serve on the Root
  SC, and a Delegation from the owner with Read and Write. **Each device** is a system Principal with Replicate and
  Serve on the Root SC and Write in `data`; it replicates its peers' `data` as a Node, not as a Read member.
- **The Owner** has Admin on the Root SC and is given Read and Write in `data` explicitly when the application sets the
  Domain up, so that the application may put bills on the Owner's behalf and show them.
- **The application's SCs**, `bruce-smart-home` with `control` and `data` under it, remain as the convention by which
  the application finds them; bruce-db requires none of it.
- **Its SCs are in the clear**: nothing is encrypted, so that devices read without decrypting; privacy off site is by
  Sharding to cloud Replicas.
- **No destruction Policy by default**; the mechanism is present and idle.
- **The key file's password is remembered in the Keychain**, developing the item the application already has, so that
  a user who never shares sees a password only on first use.
- **Its Sequences become opaque IDs** by a domain upgrade, with Sets wherever the application lists keys today:
  `climate.rs`, `globird/fetch.rs`, `myenergi/fetch.rs`, the domain trial and redaction. A device's store cannot be
  upgraded in place on FAT: each device is wiped and takes a Full Copy from the application, one device at a time
  while the others capture.
- **Jeff's migration** waits for these, so that it is done once.
- **Recovery of the owner's Keys** from Shards printed as QR codes (Section 8.8) is a later feature of the application.

## 14. Changes required elsewhere

### 14.1. In design.md

- **Domains**: a Domain is an owner, across applications, not one application's data; it is its Root SC; its record
  lists endpoints.
- **The record model**: what design.md calls a DataSet, one hash key, is a Sequence, and a DataSet is the part an
  application works with; Version Sequences and Application Sequences; Absolute and Relative Hashes, two-level; rules 1
  to 4 become the Ordered policy and the Base; "One truth, or each author's" becomes the ConflictResolutionPolicy;
  Owned Sequences and proposals.
- **Kinds**: no application Kind in a hash key; `<domain>/data/<ID>` with a Descriptor in two parts; schemas are the
  application's; `SPLIT_KINDS` gives way to splitting every `data` Sequence; `kind` on a Principal becomes
  PrincipalType.
- **The Domain's indexes** (Section 6.7): every security Sequence lives in the SC it belongs to, the Root SC holding
  only what is Domain-wide, each SC its own record, Memberships, Sequences and destruction Log, and each Principal an SC
  of its own (Rule 5) with its record, Keys, Memberships and Delegations; `security.sc`, `security.member`,
  `security.delegation` and `security.datasets` move accordingly; new indexes for the Domain's Nodes, Policies and
  Foreign Principals followed; each written in the transaction which ingests what it indexes; the Dossier as the public
  part of a Principal's SC.
- **IDs and hashes**: Content Hashes over bytes as stored; the canonical form writers should apply; the per-SC salt;
  NodeID beside the observer's Principal, so `o` splits.
- **Membership**: five independent Permissions in place of three roles in a ladder; "Admin does what Write does" goes;
  `threshold` on the SC record becomes a Policy record, with multi-signature records.
- **The SC graph**: Root SC Permissions are Domain-wide, by Rule; "every SC but the root has a parent" goes, as does the
  creator's hand-over to a parent; Edges pass through the intersection of the member's and the Edge's Permissions; "a
  domain hides nothing from its owners"
  goes; the *Later* item on Admins without Read is decided.
- **Validity in signed-time order**, the rounds and the replay go: authority is checked at Ingestion and notarised;
  current records are authoritative; versions of security records are their Notary time; the writer's time is the
  Version Time, the time a Version is of, with the rule for setting it.
- **Servers and clients**: Serve and Replicate as Permissions; trusted and untrusted Nodes; Perimeters, Ingestion and
  Replication; the future-time refusal; the version is the Version Time.
- **Encryption**: chosen per SC by the application and end to end: Clients encrypt and decrypt with the keys their
  Memberships wrap for them, and no Node holds an SC's keys; the Content Hash is of the bytes as stored; signatures over
  the stored bytes and the metadata, not over Hashes; keys per period in Chains, carried by Key Grants written
  incrementally, with rotation; destruction; a CipherSuite per SC in
  place of algorithm names on each key, suite 1 being the algorithms design.md names; Sharding, Shards and Shard Groups
  for cloud Replicas, key recovery and exchange by message.
- **Sharing across Domains**: Cards, Dossiers, the Membership as trigger, the end state; the *Later* label goes.
- **DynamoDB and the feed**: Lanes by SC and NodeID with dense numbers; Lane items written in a transaction; a
  coalesced summary per SC; logical expiry; the Full Copy from a Replica; tiering by Volume; the GSI feed goes; the
  five requirements a cloud store must meet, so that a second cloud can be checked (Appendix A.4).
- **Servers**: the three ways of running, with the local service in place of shared files; the store's layout setting.
- **New sections**: Perimeters, Policies, Replicas and tiering, copies across Domains, Owned Sequences with the
  Base-is-head rule, and how application code follows changes as a Client.

### 14.2. In bruce-db's code

- `security.rs`: `Role` becomes a set of five Permissions; `role_for` reads current records, the Root SC's and the
  Edges', in place of `Security::load`'s replay of events in order, whose spans and ordering go; `sees_security_records`
  becomes Serve on the Root SC; the Ingestion check and notarisation at put; `kind` on `PrincipalRecord` renamed.
- `security.rs`: Founding stays as built; the Root SC's record gains endpoints; the Rule that the Root SC keeps an
  Admin.
- `id.rs`: a keyed `Id::of`; `content_hash`; the canonicaliser with set paths and the arrays flag.
- `security.rs`: `SIGN_ALG`, `KEX_ALG` and `HASH` become suite 1, a CipherSuite record named by every SC's record.
- New: a Sharding module, the packed Shamir ramp scheme with constant-time GF(2^8) arithmetic, Shard records, and the
  entropy sources behind an `EntropySource` trait, the operating system's, the processor's and a hardware source, with
  the mark each record gets; its construction reviewed before use.
- `item.rs` and the Journal line: the Version's fields, the observer's Principal and the NodeID, the Base, the payload
  held verbatim, `a` as JSON text and `enc` as base64; a format version.
- `key.rs`: hash keys for `data` Sequences from Descriptors; the uniform split, at the depth the store's layout setting
  in `state.json` gives, two hex characters by default; the Kinds of the new indexes.
- `security.rs`: the indexes of Section 6.7 in their SCs, written with the records they index: a Principal's SC, with
  its implicit Read and Write (Rule 5), holding the record, Keys, Memberships and Delegations now kept Domain-wide; each
  SC's record, Memberships, Chains and Key Grants, Sequences and destruction Log in the SC; the Domain's Nodes, Policies
  and Foreign Principals followed in the Root SC; wrapped keys leave the Membership record for Key Grants.
- The file store: the local service in place of shared files; Volumes; dropping a Volume once a Replica holds it.
- New: `bruce-db-aws`, when the cloud service is built.

### 14.3. In Bruce's Smart Home

See Section 13.2.

## 15. Open questions

- **A clear SC's records at rest**, such as Smart Home's readings on a stolen SD card: the Node's own protection, later.
- **An SC with thousands of active Serve Nodes writing to it**, such as a public archive: leased Lanes are recommended
  (Appendix A.3), to be designed when such an SC exists. A room with thousands of members is not this case, as members
  write through a few edge servers.
- **Whether a Domain Replica holds the Domain's copies of other Domains' records**, which the holding Domain owns; to be
  decided when sharing across Domains is built.
- **"Active owners"** for thresholds: never by elapsed time, which an attacker who could block an Owner would exploit;
  declared by the other Owners under a threshold, with death the backup Owner's case; to be written up.
- **The local API's version**, as applications built against different versions share a service: the store's format
  version plus a wire version, an older library refusing a newer one.
- **How an application shows a KeepAll conflict** to a person, and how the browser renders a payload whose schema it
  does not know: the application's concern, noted here so that the browser is built with both in mind.
- **The ramp scheme's construction** (Section 8.8) is to be independently reviewed before Sharding is relied on.
- **A Wegman-Carter suite** (Section 8.4): the pre-shared key material each verifying pair needs, how it is exchanged
  and topped up, the pool offset persisted before a tag is sent, and what pairwise verification means for Replication
  between Trusted Nodes and for Foreign Members; deferred, as a different signature scheme within a CipherSuite.
- **Identity under broken hashes.** If collisions in the hash become findable, an ID's uniqueness still holds in
  practice: a colliding input is almost never a valid Identity Object, and a forged Version with the same Absolute Hash
  would still need a valid signature over its own bytes (Section 8.4), which is why signatures are over bytes and not
  Hashes. What is lost is only the belief that no other Identity Object could have the ID. Structured collisions have
  been found for broken hashes before, so the signature, not the improbability, is the defence; to be written up when a
  suite for that world is designed.

## 16. Order of work

1. Done: step 12 committed as the baseline.
2. design.md brought into line with this document.
3. bruce-db: Permissions as sets and Root SC Permissions Domain-wide; the Ingestion check and notarisation in place
   of the replay; Descriptors and `data` Sequences; the uniform split with its layout setting; Content Hashes and the
   canonicaliser; the NodeID beside the observer.
4. Smart Home: every Domain founded, profiles as Sites, the Keychain, and the domain upgrade to opaque IDs with the
   devices re-copied one at a time.
5. The Domain browser, the second application, first as a read-only opener of the application's files: Principals, SCs,
   Memberships, Sequences and records, read through Descriptors.
6. Device Replication, which every Domain with more than one Node needs.
7. bruce-db: the local service in place of shared files.
8. bruce-db-aws: Lanes, the Full Copy, logical expiry, Domain Replicas and tiering; the ratchet; the CipherSuite record
   with suite 1; Sharding to a Shard Group of cloud Replicas.
9. Sharing across Domains: Cards, Dossiers, Foreign Members.

## Appendix A. Background

### A.1. About this appendix

This appendix keeps the analyses the design rests on: the facts found, the sums done and the alternatives weighed, so
that a reader can see what was considered and why the architecture is as it is, and so that a later change knows what
it would be undoing. The sections of the document proper say what the design is; these say why. Each section of this
appendix ends with a statement, in bold, of the constraint or requirement it places on the architecture, so that the
consequences can be read on their own. An analysis is added here when a design question is settled by looking something
up or working something out, rather than by preference alone. A finding which proves wrong is corrected here, with the
correction dated, not deleted.

### A.2. Directories on FAT

**The question.** A file store splits a Kind's Sequences into directories by the first two hex characters of their
IDs, 256 directories, as git does with its objects. Is that enough to keep directories small on an SD card, should the
split be configurable, and does FAT have hard limits to respect? Analysed 2 December 2026.

**The file system.** The capture devices mount their cards with ESP-IDF's FatFs, with long file names on
(`CONFIG_FATFS_LFN_HEAP`, `CONFIG_FATFS_MAX_LFN` of 255). Bruce's Smart Home reformats a large card as FAT32 before a
device uses it, so FAT32 is the only variant to design for; exFAT's larger figures are noted for completeness and not
relied on.

**The hard limits, as FatFs enforces them.** A FAT32 subdirectory is at most 2 MiB, 65,536 entries of 32 bytes
(exFAT: 10 MiB). A 64-character hex name costs 6 entries, one short name and five long-name entries of 13 characters
each (exFAT: 7), so a directory holds about 10,900 such names (exFAT: about 46,800), and a Domain store with one level
of 256 directories holds about 2.8 million Sequences (exFAT: about 12 million). FAT32's 4 GiB file limit and FatFs's
path handling, a component at a time with each component under 255, do not bind. The root directory's limit of 512
entries on FAT12 and FAT16 does not apply, as everything is under the Domain's directory and the cards are FAT32.

**The practical limit is far lower.** FatFs keeps no directory cache and searches a directory one 512-byte sector at a
time, from the start, on every open and every create. A directory of 1,000 Sequence names is about 190 KB to scan, and
design.md's measurement of the SD path on an ESP32-S3, 3.7 ms a line of Journal, puts an open in such a directory at
tenths of a second and one in a 10,000-entry directory at seconds. Hundreds of names in a directory is comfortable, a
few thousand tolerable, more is not. With the 256-way split a Domain store on a card is comfortable to roughly 100,000
Sequences and tolerable to a few hundred thousand. Smart Home has a few hundred Sequences a Site.

**Clusters bite before entries do.** Every file and every directory costs at least one cluster: 32 KB on a 32 GB FAT32
card, 128 KB on a 64 GB exFAT one. A Sequence under the present layout is its own directory, a year directory, a month
directory and a file, about four clusters, 128 KB on the 32 GB card. A family tree of 100,000 people would fill 13 GB
of that card with nearly empty clusters before any directory was large. The remedy, if a Domain ever has very many
small Sequences, is packing several into one file, as git packs loose objects, not a deeper split.

**Per store, not per Sequence.** A Sequence cannot know how many siblings it has, and the split is a property of the
Kind's directory, so the setting cannot live in a Descriptor. Nor is it the database's: the hash key is the contract,
the layout is each Node's own and is never replicated, and DynamoDB has no directories at all. So the layout is a
setting of the file store, recorded in `state.json` when the store is created, and a store on the wrong layout is
rebuilt by a Full Copy from a Replica, as a device is after a domain upgrade. This costs nothing while the default
stands and is cheapest to build with the uniform split itself.

**Constraint.** The file store's on-disk layout is a per-store setting recorded in `state.json` at creation, defaulting
to one level of two hex characters, and never a property of a Sequence or of the database; changing it is a rebuild
from a Replica. Directories are designed to hold hundreds of names, never more than a few thousand, on FAT32. If a
Domain comes to have more than about 100,000 Sequences on a card, the answer is packing small Sequences into files, a
further layout setting, not a deeper split.

### A.3. Lanes and the Serve Node topology

**The question.** In a store with several writers the feed is one Lane for each pair of SC and writer (Section 11.3).
What is a writer, how many Lanes does a reader follow, what does that cost, and when does the scheme stop working?
Analysed 28 November to 1 December 2026.

**What a writer is.** Every record enters a store through a Serve Node, which checks and notarises it (Section 7). The
Lane is that Node's, keyed by its NodeID; a member Principal is never a writer of a Lane. A chat room with a thousand
members whose messages enter through three edge servers has three Lanes, not a thousand; each message carries its
author's Principal ID as observer, for ranking and audit, and the NodeID of the edge server, for its Lane. In a
household the devices' Observations reach the cloud through the owner's Mac, which is then the single writer of the
cloud's Lanes; a device with Serve could push directly and would then add a Lane.

**What a reader carries and does.** A reader keeps a Cursor for each Lane of each SC it follows: the number of SCs it
may read multiplied by the number of Serve Nodes writing to each. A Cursor is an SC ID, a NodeID and a number, about
70 bytes as full IDs and about 20 bytes when SCs and Nodes are indexed locally. On each pull the reader Queries each
followed SC's summary, and then Queries only the Lanes whose number has moved. On DynamoDB the summary Query is a
fraction of a read unit; a Lane Query reads only the new items. The summary is updated by each writer at most about
once a second (Section 11.3, requirement 3), so a reader may see a Lane's move up to a second late, which is the price
of keeping the summary's write rate, and on Firestore its read cost, independent of the record rate; see Appendix A.4.

| Reader | SCs followed | Serve Nodes writing to each | Cursors | Each pull |
| --- | --- | --- | --- | --- |
| A household's Node | 3 | 1 to 3 | under 10 | 3 summary Queries, then the Lanes which moved |
| A member of a small team, hosted | 20 | 2 or 3 edge servers | about 50 | 20 summary Queries |
| An employee of a large organisation | 200 | 20 edge servers | 4,000, about 80 KB | 200 summary Queries |

**What a writer carries.** A Serve Node keeps one counter for each SC it writes to, three for Bruce's Mac and some
hundreds for an edge server, a few kilobytes in all, and each counter is recoverable from the table by one small Query
of its Lane after a restart. The summary row is the counter's durable copy but is not trusted on restart.

**The cost of many Serve Nodes.** Every Serve Node which writes to an SC is a Lane in that SC, carried by every reader
of the SC. With two hundred cheap edge servers in place of twenty, the employee above follows 40,000 Lanes rather than
4,000, and each pull may Query ten times as many moved Lanes, while the summary Queries stay at 200. Resilience from
many servers is real, but it is paid for in every reader's Cursors and Queries. The alternatives are to write to the
table through a smaller number of Serve Nodes, with the others serving reads and forwarding writes; or to give each
server a share of the SCs, so that each SC still has few writers. Which to choose depends on the Domain's traffic and
is the operator's decision, not bruce-db's.

**Thousands of writers.** An SC written to by thousands of Serve Nodes, such as a public archive every household's own
Node pushes to, is where a Lane for each writer stops working: a reader would follow thousands of Lanes of one SC. A
room with thousands of members is not this case, since members write through a few edge servers. The recommendation,
to be designed only when such an SC exists, is a fixed number of leased Lanes for each such SC, each held by one writer
at a time under a conditional write with a fencing number, with the lease kept as a row in the table so that no server
process holds state and the serving stays stateless (Section 11.2).

**Why not one Lane per SC.** A single counter per SC would need the writers to agree a number, which on DynamoDB is a
conditional write per record and a retry under contention, or a Streams-based sequencer which is a single process with
state; both were rejected, the first for its cost and failure under load, the second for breaking the principle that a
Node serving changes keeps no state about its clients. Dense per-writer numbering gives each writer a counter only it
touches, and the four requirements of Section 11.3 make it safe against DynamoDB's eventual visibility and TTL order,
both of which were found unreliable to depend on.

**Constraint.** A Lane is identified by an SC and a NodeID, and a reader's cost is the number of SCs it follows
multiplied by the number of Serve Nodes writing to each. The number of Serve Nodes writing to an SC is therefore a
design cost of a Domain's server topology, which an operator SHOULD keep small, by writing through few Nodes or by
sharing SCs out among them. An SC with thousands of Serve Nodes writing to it is outside the design and requires
leased Lanes, which are not yet designed. Records carry both the observer's Principal ID and the writer's NodeID, since
the two serve different purposes.

### A.4. Portability to a second cloud: Google Cloud Platform

**The question.** The cloud design is written against DynamoDB and S3. Would any of it be a problem to implement on
Google Cloud Platform (GCP), and what, exactly, does the architecture require of a cloud store? Analysed 2 December
2026, against Google's documentation as it stood that day.

**What the architecture requires of a cloud store.** Working through Sections 11.3 to 11.5, the design uses five
things and nothing else:

1. Items addressed by a hash key, with a Query over a range of sort keys within one hash key, paged, in either order.
2. An atomic write of a few items in different partitions: the record and its Lane item, about three items.
3. A conditional write, for a writer's summary entry and for the fencing number of a leased Lane.
4. An object store for Blobs, with lifecycle deletion for destruction.
5. No more than that: no reliance on streams or triggers, since Replication is pulled, though a backend MAY use them
   to wake Clients (Section 10.3); no listing by key prefix; no reliance on server-side expiry, since expiry is
   logical; no particular consistency, since Lane numbers are dense.

**The GCP stores against that list.**

| Store | Range Query | Multi-item transaction | Verdict |
| --- | --- | --- | --- |
| Firestore, Native mode | Yes, by composite index or a subcollection per hash key | Yes | The DynamoDB equivalent |
| Cloud Spanner | Yes | Yes | Fits, at a fixed monthly cost |
| Cloud Bigtable | Yes, by row-key range | Single row only | Ruled out by requirement 2 |
| Cloud Storage | n/a | n/a | S3's equivalent for Blobs; lifecycle rules do destruction |

Firestore in Datastore mode is to be avoided: its limit of one write a second per entity group would throttle a whole
Sequence if the hash key were the parent entity. Native mode has no such limit on subcollections.

**Firestore's limits, from its documentation.** Since 29 March 2023 a transaction or batched write has no limit on the
number of documents; what binds is the request size of 10 MiB and the transaction time limit of 270 seconds, with 60
seconds idle. A document is at most 1 MiB, against DynamoDB's 400 KB. Firestore no longer states a write rate limit on
a single document, saying that the sustainable rate depends on the workload, but it does warn against monotonically
increasing document IDs and fields, and gives one hard figure: a collection with an indexed field which increases
sequentially, as a Lane's counter does, may be written at most 500 times a second. That is the Firestore equivalent of
DynamoDB's 1,000 writes a second to one partition, and it bounds one Lane's rate in the same way. Firestore's expiry
deletes within about a day of the time set, which logical expiry already assumes. Firestore is strongly consistent, but
dense Lane numbers are still needed, as a writer's own concurrent transactions can commit out of order.

**Spanner's cost.** Spanner's capacity is specified in multiples of 100 processing units, the smallest instance being
100, which Google says may show non-linear scaling and intermittent latency. Standard edition is $0.030 per 100
processing units per hour per replica, and a regional configuration has three replicas, so the smallest instance is
about $0.09 an hour, about $65 a month before storage. Spanner therefore suits an operator running a service for many
Domains, not a household deploying a store of its own, for which Firestore's per-operation pricing is right.

**Two findings which changed the design.** First, the summary. As first written, each SC had a summary partition with
one item per writer, updated with every record. Firestore charges per document read, so a reader of 200 SCs with 20
writers each would be billed 4,000 reads for the summaries of one pull, some twenty to forty times DynamoDB's cost for
the same pull. The same partition had a problem on DynamoDB too: every writer of an SC updates an item in one partition,
and 20 edge servers at 100 records a second is twice what one DynamoDB partition accepts. Both are removed by
coalescing: a writer updates its summary entry at most about once a second, outside the record's transaction, and a
reader accepts a summary up to a second stale, which Section 11.3 now requires; and the summary's shape becomes the
backend's choice, one item per writer on DynamoDB and one document per SC with a field per writer on Firestore.
Second, hash keys contain `/`, which a Firestore document ID cannot, so a backend encodes the hash key or uses the
document hierarchy; this is the backend's contract, not the architecture's.

**What transfers unchanged.** Random IDs everywhere but the Lane counter are exactly what Firestore, Spanner and
DynamoDB all want, since each warns against sequential keys. The Lane key begins with an SC ID and a NodeID, so
distinct Lanes spread across the key space, and only one Lane's own rate is sequential. Blobs by Content Hash in Cloud
Storage, lifecycle deletion for destruction, and the Full Copy over paged Queries need no change.

**Constraint.** A cloud backend MUST provide the five things listed above and the architecture MUST NOT come to depend
on anything beyond them, so that a second cloud remains a backend of its own rather than a redesign; a backend's stream
may wake application code but polling the Lanes must always suffice. A writer's summary entry is updated at most about
once a second, outside the record's transaction, and a reader tolerates that lag. The shape of the summary, and the
encoding of hash keys, are the backend's. On GCP the reference backend would be Firestore in Native mode with Cloud
Storage; Spanner is an operator's choice; Bigtable is unsuitable.

### A.5. Protection against unlimited computation

**The question.** Advances in computing, in AI or in mathematics, may break the assumptions modern cryptography rests
on: factoring, discrete logarithms, lattices, and the strength of ciphers and hashes. What in the architecture would
survive, what would not, and what should be built now? Analysed 2 December 2026 from the handover document
"Information-theoretic authentication and secret-shared storage", read with its "AES" as the suite's symmetric cipher.

**What the brief offers.** Two mechanisms whose guarantees hold against an adversary with unlimited computation:
Wegman-Carter message authentication, an almost-universal hash under a fixed key with a one-time pad from a physically
pre-shared pool added to each tag, forgery probability about the message length in blocks over 2^128; and a packed
Shamir ramp scheme splitting a record into n Shards of which k reconstruct and t reveal nothing. Both need true
randomness which is never reused, and records marked by what produced theirs.

**What survives and what does not.** Sharding fits the architecture as it stands: a Replica is already storage without
trust (Section 11.5), and a Shard Group makes that true even when the cipher fails, since a provider with fewer than t
Shards holds nothing. Replication, Lanes, the Full Copy and tiering carry over with k and n in place of one. Identity by
hash (Section 3) survives in practice: a findable collision is almost never a valid Identity Object, and a forged
Version with a colliding Absolute Hash would still need a valid signature over its own bytes, which is why signatures
are over the stored bytes and metadata and never over a Hash (Section 8.4); what is lost is the certainty that no other
Identity Object could carry the ID, and Section 15 records that the signature, not improbability, is the defence.
Public-key signatures and Cards, Dossiers and fingerprints rest on computational assumptions; a Wegman-Carter suite
replaces them with pairwise pre-shared material, which is a different trust shape, each verifying pair needing an
exchange, so that verification is no longer public and the cost grows with the square of the Nodes which verify one
another.

**What is built now, and why.** Sharding, because it is wanted for four uses at once: cloud Replicas across providers,
recovery of a Principal's Keys from printed Shards held by trusted people, exchange of records by email or UDP packets,
and the distribution of key material for a future suite. On a Domain's own premises the existing mechanisms stand,
since hardware the owner controls is the trust the design already assumes. Wegman-Carter is deferred and treated as
another signature scheme a CipherSuite may name, its key material questions left open, because the architecture's
place for it exists once suites do and nothing else waits on it. A CipherSuite per SC is built now because both depend
on being able to say, from an SC's record alone, exactly how its records are protected.

**Costs.** Sharding stores n / (k - t) times the payload: with n = k = 4 and t = 2, twice; with t = 3, four times. The
Shards of one record go to n Lanes, so a Shard Group multiplies a Domain's cloud writes by n. True randomness is t bytes
per k - t bytes of payload; a hardware source's throughput, tens of kilobytes a second for an inexpensive one, bounds
the rate at which information-theoretic Shards can be made, which is why records are marked and may be sharded again
when a better source is present. Wegman-Carter would cost 128 bits of pad per message per verifying pair.

**Constraint.** Every SC names exactly one CipherSuite, and a change of suite is a new SC and a copy. Sharding is a
service of the library, usable for Replicas, Keys and messages alike, with n, k and t chosen for each use and recorded
on every Shard, the ramp's partial leakage between t and k stated wherever they are chosen, randomness never reused or
stretched, and each record marked information-theoretic or computational by its source. Cloud Replicas are a Shard
Group; a Domain's own Replicas are not. Signatures are over the stored bytes and metadata, never over a Hash, so that a
suite whose assumptions are information-theoretic can be adopted without changing what is signed.
