# Records and Versions

## 1. Introduction

### 1.1. Purpose and scope

This document specifies the record, the unit bruce-db stores, copies and acts on: how a record and the Object it is a
Version of are identified, what a Version is made of, the Notarisations a record gathers as it crosses Perimeters, the
Sequences records are kept in and their Descriptors, how several Versions of one Object are resolved, Owned Sequences,
hash keys, and schemas.

It does not specify who may read or write a record, which is for the Security Contexts document; how a record enters a
Domain, which is [perimeters.md](perimeters.md); how records move between Nodes, which is
[replication.md](replication.md);
or how they are protected, which is for the Protection document. It supersedes Sections 2.2, 3, 4 and 7.4 of
[foundations.md](foundations.md).

### 1.2. Conventions

MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119. Terms in capitals are defined in the [glossary](glossary.md).
Every identifier is a Bruce ID, as [bruce-id.md] specifies, held in one fixed-width form wherever it is stored
(bruce-id.md Section 3.3); Type 0 IDs in examples are written in the Short form. A worked example of the messages this
document describes, a chat between two Domains, is [example-chat.md](example-chat.md).

## 2. Identifiers

### 2.1. The Absolute ID

Every Version has an Absolute ID: a Type 1 Bruce ID, a Base ID with a Suffix (bruce-id.md Section 4.2), allocated by the
Trusted Node which admits the Version to its Domain. The Base ID is the Node's own, or one in a Block the Node holds,
and the Suffix the Node allocates below it, as Section 8 of bruce-id.md describes, so that a Node spends its Block on
the Entities it makes and never on Versions. A Client does not choose the Absolute ID: it submits the Version and is
given the Absolute ID in return (Section 2.5). An Absolute ID is never reused and the Version it names never changes, so
a reader holding an Absolute ID can cache what it names for ever. Two Versions made anywhere, by anyone, never share an
Absolute ID, because no two Nodes hold overlapping Blocks, and a Perimeter checks it: for a record of its own Domain,
that the Base ID of the Absolute ID lies in the sub-Block of the Node which issued it; for a record from another Domain,
that it lies in a Block that Domain has declared and, for a Global Block, that the Registry confirms (bruce-id.md
Sections 9.2 and 10). A Perimeter meeting an ID in a range it does not know, from a Domain it knows, holds the record
and refreshes that Domain's declared Blocks and its copy of the Registry before deciding, since a declaration can arrive
after the first record issued under it. Which Block a Node holds, how a Domain's Blocks are sub-allocated to its Nodes
and how a Domain declares them to its peers, is in [domains.md](domains.md) Section 2.2.

### 2.2. The Object ID

Every Version carries the Object ID of the Object it is a Version of, so that "the latest Version of this Object" is a
question with a name. An Object ID arises in one of two ways, and the Sequence's Descriptor says which its Objects use:

- **A made Object** is given the Absolute ID of its first Version as its Object ID, by the Trusted Node which admits
  that Version. Its first Version is therefore the one whose Object ID and Absolute ID are equal. A thing made by one
  writer, such as a bill fetched from a supplier or a note typed by a person, is a made Object.
- **An observed Object** has an Object ID which every observer can construct without coordination: a Timestamped ID,
  Type 2 or Type 3, whose Base ID is the ID of the Entity observed and whose timestamp is the time the Observation is
  of. A meter's reading for a half hour has the Object ID formed from the meter's ID and the slot's start, so that two
  devices sampling the same meter at the same slot write Versions of one Object, neither knowing of the other. The ID of
  the Entity observed is allocated once, when the application registers that Entity, from the Block of the Node which
  registered it, and every Observation of one Entity MUST use the same Type (bruce-id.md Section 4.2).
- **A compound Object** is identified by two Entities and has no identity apart from them: a Membership by its Security
  Context and its member, a Delegation by its Subject and its Actor, a Node's record by its Domain and its Principal, a
  Peering by the two Domains. Its Object ID is the Compound ID of the two (bruce-id.md Section 4.2, Type 8), in the
  order the record type states, so that two writers anywhere make Versions of one Object and the Perimeter refuses a
  second Object for the pair without a lookup. The record carries the two IDs as fields as well, and the Perimeter MUST
  check that the Object ID is the Compound ID of those two fields. Such a record has no `id` of its own; its history,
  each change of Permissions, each rotation, its removal, is the Object's Versions.

A Version of an observed or a compound Object never has its Object ID as its Absolute ID.

### 2.3. The Predecessor

A Version made by changing an existing Version carries that Version's Absolute ID as its Predecessor. Two Versions with
the same Predecessor were made concurrently. A first Version has no Predecessor, and nor has an Observation, each of
which is recorded independently of the others. A Version which an application writes to resolve a KeepAll conflict
(Section 6) carries each of the Versions it resolved as a Predecessor.

### 2.4. Sequence IDs and Blob IDs

A Sequence is identified by the Absolute ID of its Descriptor, which is its first record (Section 5.4). A Blob is
identified by an Absolute ID allocated when it is stored, and its Content Hash is kept beside it as a checksum.

### 2.5. Hashes and the form of a signed text

An earlier design identified Versions, Objects and Sequences by hashes of their content or of a description of them.
No identifier in bruce-db is now a function of content or of a secret: every identifier is allocated by a Trusted Node.
A Version therefore cannot be checked against its identifier; its authenticity rests on its Author's signature where
there is one, and on the Notarisations of the Domain holding it.

A hash has one role left. A Client submitting a Version to a Trusted Node has no Absolute ID for it yet, so it names the
submission by its **Content Hash**: a Hash ID (bruce-id.md Section 4.2), of the Type the Security Context's CipherSuite
names, of the submission text's bytes (Section 3.1). The Trusted Node answers with the Absolute ID it assigned,
against that hash, or with the reason the submission was refused, and keeps the hash with the record; its Notarisation
names the Version by it (Section 4.3). It identifies nothing: two equal submissions have one Content Hash and are one
Version.

The hash is over the text's bytes, the value of the string which carries it, never over the escaped form in which a JSON
envelope shows that string: the escaping is transport, as Base64 is in a JWS. The Client computes the hash of the text
it composed and names its submission by it; the Trusted Node computes the hash of the text it received, refuses the
submission if the two differ (perimeters.md Section 4.1), and stores and names the Version by its own computation.

Every signature scheme hashes what it signs before signing, so a statement which names content by its Content Hash
rests on no weaker an assumption than the signature over it already makes, provided its hash is at least as strong: a
CipherSuite MUST NOT name as the Type of its Content Hashes a hash weaker than any its signature scheme uses internally,
so that no statement rests on a weaker hash than its own signature does. Suites 1 and 3 both use SHA-512 (protection.md
Section 3). Which signed texts name content by hash and which carry it whole is Section 3.1's.

There is no canonical form. The earlier design needed one because identity was a hash of content, so two writers
describing one thing had to produce one byte sequence, and strings had to be normalised so that a name typed two ways
gave one ID. Now every identifier is allocated, the Content Hash names the bytes of one submission, a verifier hashes or
verifies the bytes it finds and never serialises anything again, and a Client which resubmits resends the bytes it
signed. Nothing depends on two composers producing the same bytes, so nothing requires them to. A signed text, a
submission or a Notary's or reviewer's statement (Section 3.1), MUST instead meet three conditions, each checked on the
bytes without serialising them: it parses as the type its field names; it contains no line break, U+000A or U+000D,
since every SignedText may be written as one line of a file (Section 8), and JSON already requires a line break inside a
string to be escaped, so this is a condition on the whitespace between tokens; and it SHOULD contain no other
insignificant whitespace, which is compact JSON and is what every library writes by default. A Trusted Node MUST refuse
a submission which fails the first two, and a Node MAY check any text it receives in the same way. The payload is a
string holding the bytes the Author wrote, which bruce-db neither parses nor alters, and an encrypted payload is those
bytes encrypted. A list in a signed text, such as the Predecessors, is in the order the Author wrote it, and a reader
draws no meaning from the order. A number in a text SHOULD be one every reader can hold exactly, an integer within 2^53,
since a JavaScript Client can read no other; that is interoperability, not canonical form.

### 2.6. Bruce IDs in bruce-db

bruce-db identifies every Entity, among them Domains, Principals, Security Contexts, Nodes and Objects, by a Bruce ID in
place of the hash it used before. Each bruce-db Domain holds a Block, Global or Private, and sub-allocates it to its
Nodes, which issue IDs from their sub-Blocks as bruce-id.md Section 8 describes. Which Type each kind of Entity uses is
in the table below, and the documents which define the Entities say more. An Entity is never named by a Hash ID
(bruce-id.md Section 1.3). An allocated ID carries nothing of what it identifies, so bruce-db keeps whatever checksum or
authenticator a record needs beside the ID, never within it. A thing which is identified by two Entities, such as a
Membership by its Security Context and its member, is named by the Compound ID of the two (Section 2.2), so that every
Node constructs the same name for it.

| Entity | Type | Issued by |
| --- | --- | --- |
| A Domain | 0 | the first ID of its Block, at Founding |
| A Principal, user or system | 0 | a Node of its Domain; the founding Owner is the Block's second ID |
| A Security Context | 0 | a Node of its Domain; the Root SC is the Block's third ID |
| A Key, a Device | 0 | a Node of its Domain |
| A Policy, a CipherSuite, a Binding | 0 | the publisher; bruce-db's in Section 6.3's ranges |
| A Version, its Absolute ID | 1 | the admitting Node: its Base ID, and a Suffix of its store's generation and Journal number |
| A Sequence | 1 | its Descriptor's Absolute ID |
| A Blob | 1 | the Absolute ID allocated when it is stored |
| A made Object | 1 | its first Version's Absolute ID |
| An observed Object | 2 or 3 | the observed Entity's Base ID and the time observed |
| A Membership, an Edge, a Delegation, a Node's record, a Peering, a SecurityContextMemberKey | 8 | constructed from its two Entities |
| A Content Hash | 5 | the hash of the bytes it names, Suite 1's and Suite 3's |

A bruce-db Node accepts a record from another Domain only if three checks pass: the writer is authenticated; the
record's Security Context allows the writer to write it; and, for a new record, the Base ID of its Absolute ID lies in a
Block the issuing Domain holds, as that Domain has declared to the receiver and, for a Global Block, as the receiver's
copy of the Registry confirms (bruce-id.md Section 9.2; [registry.md](registry.md)). Which Node within the issuing
Domain issued it is that Domain's own affair, checked by its Perimeter and vouched for by its Notarisation. The third
check is what makes allocated IDs worth their Registry: a compromised Domain can poison only its own Blocks. Because
replication relays records, the third check is made against the issuer, not the sender; how a receiver knows the issuer
of a relayed record is the Notarisation chain of Section 4. For content named by a Hash ID, which no Node issues, the
third check is instead that the receiver recomputes the digest of the content and it equals the ID, so that no Node can
put content under a name which is not its own.

## 3. The Version

### 3.1. Value and metadata

A record has two parts. The **value** is the Version itself, immutable, the same bytes on every copy. It is made of the
**submission**, one JSON text which the Author's Client composed and signed, carried as a
string with the signature beside it; and the identifiers the Trusted Node assigned when it admitted the submission. The
submission text holds:

- the Sequence, and the Security Context the Object is in;
- the Author, and the Actor where the write was delegated;
- the Object ID, where the Author knows it: a later Version of a made Object, or any Version of an observed or a
  compound Object;
- the Predecessors;
- the Version Time;
- the payload, a string holding the bytes as the Author wrote them, with its content type, a media type, and, in an
  encrypted Security Context, the period of the Security Context's key which encrypted it and the nonce; bruce-db never
  reads it.

Beside the text is the Author's signature over the text's bytes, by the scheme the Security Context's CipherSuite
names. Every submission is signed, in every Domain and whatever Peering it may later cross; Shared Secret protects hops
and replaces no signature (peering.md Section 4).

Everything signed in bruce-db is carried this way, as a SignedText (record-types.md Section 2): one text in a field
which is a string on the wire, with its signature beside it and never inside it. The signer composes the text once, as
one line (Section 2.5), and signs its bytes; a verifier hashes or verifies the bytes it finds in the field, and
nothing is ever serialised again to check anything, so a store, a schema version which does not know a field, or a
library which spells a number differently can break no signature. A reader parses the text for its fields. A signed text
names by Content Hash what is already in the record, and carries whole, as a text with its signature, what is not: a
reviewer's or a Notary's statement names the submission by its hash, since the submission is the record's value, and the
Notary's statement carries the reviewer's Review whole, since nothing else holds it. Whoever names content by its hash
MUST have computed that hash from the bytes themselves (perimeters.md Section 5). The same rule one level down makes the
payload a string, never JSON embedded in the submission, so that the bytes a reader decrypts or hands to an application
are the bytes in the record, and a clear and an encrypted payload have one shape, which no store parses, indexes or
normalises. The payload names no key: the Security Context's record says whether its payloads are encrypted, fixed when
the SC is made, and a member holds the key for a period through a SecurityContextMemberKey (domains.md Section 4.7;
record-types.md Section 4.4).

The Trusted Node adds the Absolute ID and, for the first Version of a made Object, the Object ID. These are covered by
its Notarisation (Section 4), not by the Author's signature, which was made before they existed.

The **metadata** is what the store keeps beside the value and may add to as the record travels: its hash key and sort
key, the Notarisations it has gathered (Section 4), the NodeID through which it came, which is its Lane, and the
Content Hash. A copy of a record on one Node may carry more Notarisations than a copy on another; the
value is identical on both.

### 3.2. Version Time

The Version Time is the time a Version is of, asserted by its Author as part of the value. It is never the time at
which the Version was signed or stored. The Author MUST set it as follows:

- For an Observation, the time of the thing observed, such as the start of the polling slot a sample is of, so that
  every observer of one event writes the same Version Time and the Ordered policy (Section 6) breaks the tie the same
  way everywhere.
- For a thing made or fetched, the time of making or fetching, so that a later correction, or a re-fetch of a revised
  bill, supersedes what went before, including an earlier Version by the same Author.

A Version Time beyond the admitting Perimeter's clock is refused, which stops a writer winning every record for ever
with a Version dated 2099. A Version Time in the past is a claim, kept and harmless, so that a device which was offline
for a week, or a member synchronising a day later, loses nothing. What must not be backdated, such as whether a Key or
a Membership was valid when a record was written, is judged by the Notary's time, not the Version Time.

### 3.3. Immutability

A Version is a value, which can be cached, verified and compacted. The store MUST NOT merge Versions and MUST NOT
accept change instructions in place of Versions: an instruction is none of those things, and cannot be applied to
ciphertext. Changing an Object is writing a new Version with the old as its Predecessor; the old remains what it was.

## 4. Notarisation

### 4.1. Why records are notarised

A record enters a Domain once, through one of the Domain's Trusted Nodes, which checks who sent it and what they may do
and stamps it with its own time. Everything after that is copying between Nodes which trust one another. The stamp is
the Notarisation, and the record's validity within the Domain is decided by it, once, at Ingestion; nobody re-derives
it from history. An access decision is therefore a read of the current records. Where the Domain requires it, admission
includes a compliance decision: the Trusted Node passes the submission to a compliance function the Domain designates,
which holds Read in the Security Context, reads the payload, decrypting it if need be, and accepts or rejects it; a
rejection goes back to the Client with its reason. How the Trusted Node and the compliance function exchange this is
perimeters.md Section 5.

### 4.2. The chain

A record may cross several Perimeters in its life. An Author in Domain AA writes a Version and submits it to one of
AA's Trusted Nodes, which notarises it. Under a Peering between AA and BB the record passes to BB, where one of BB's
Trusted Nodes checks it against the Peering and notarises it again. Should BB pass it on under a further Peering, a
third Notarisation follows. Each Notarisation is appended to the record's metadata; none is ever removed or replaced,
so the metadata records the record's whole path. A Notarisation is a statement, one text the Notary composed, with the
Notary's signature beside it (Section 4.3). The statement holds:

- the Notary's Principal ID and its Domain's ID;
- the Notary's time;
- the Version's Absolute ID and Object ID, which the Notary assigned on a write and confirms on a transfer, and the
  submission's Content Hash, which binds the statement to the Version's bytes;
- what it admitted: a write by the Author, with the reviewer's signed decision if there was a review, or a transfer
  under a named Peering from a named Domain;
- the signature of the Notarisation before it, if any, so that the chain is by value.

A Version whose Author is the admitting Trusted Node's own Principal, such as a reading a capture device takes and
stores itself, is not notarised by that Node: the Author's signature is the Node's vouching, and a statement by the same
Key over the same identifiers would add nothing but bytes. Such a record carries no Notarisation until it first crosses
a Perimeter, where the Notary which admits it names the Author's signature as the one before its own, so that the chain
is by value from the first signature. Until then the Version Time stands where the Notary's time would, since the Author
and the Node whose clock would have stamped it are one. perimeters.md Sections 4.3 and 6.1 say what the Node writes and
what a receiving Node checks.

### 4.3. The signature

The Notary signs its statement's bytes with its own Key, always. Since the statement names the Version by Content Hash
and carries the previous Notarisation's signature, the chain can be checked by anyone holding the Notaries' public keys,
in any Domain and at any later time, from the bytes as carried. Where the record crossed a hop which its Peering
protects with Shared Secret (peering.md Section 4.2), the tag which authenticated the hop was verified by the Notary at
Transfer and is not kept, since only the two parties to the hop could ever check it; the signature remains the proof.

### 4.4. Which Notarisation counts

Validity is decided per Domain. Within Domain BB, a record is valid because BB's own Trusted Node notarised it; AA's
Notarisation is provenance, which says where the record came from and lets it be traced to its Author and its Domain
of origin. A Node MUST NOT serve or act on a record of foreign origin which lacks its own Domain's Notarisation, which
is to say that every record enters through the Perimeter. The Domain of origin is that of the first Notarisation, or the
Author's where the record has none yet (Section 4.2), and the record's hash key names it (Section 8).

## 5. Sequences

### 5.1. The two SequenceTypes

A Version Sequence holds one Object's Versions in version order, newest last. An Application Sequence holds a
collection kept by an application, cut into DataSets by its DataSetType. The store needs to know only which of the two
a Sequence is; everything about what its Objects mean belongs to the application.

### 5.2. Entries

An entry in an Application Sequence is either a copy of a Version or a pointer to one:

- The default pointer is an Object ID, meaning "the latest", which needs no update when the Object changes. An
  Absolute ID is a pointer to a deliberate snapshot.
- Small immutable Observations, such as a reading or a sample, are held inline, and their Version Sequence is never
  materialised: a month of readings is one Query, never 1,488 Gets.
- Copies in place of pointers, for speed at a scale where the extra lookup matters, are a cache, to be added later.
- A Blob is a Version held in the blob store or in S3, with a pointer in the Sequence.

### 5.3. DataSets and Volumes

An Application Sequence's DataSetType is one of SingleRecord, List, OrderedList, Monthly, MonthlyFixedSlot or
MultiQuery, and says how the Sequence is cut into the DataSets an application reads as a unit. A Version Sequence has
no DataSets. A Volume is the records of a Sequence for one period of its sort key, such as a month, and is the unit in
which records are kept, copied between Nodes, dropped by a device which has run out of room and destroyed when a
Domain destroys them.

### 5.4. Descriptors

A Descriptor has two parts:

- In the clear, what the store acts on: the Security Context, the SequenceType, the DataSetType, how its Objects are
  identified (Section 2.2), the ConflictResolutionPolicy, and the Owning Principal if there is one.
- The application's part, which MAY be encrypted: what the Sequence is about, such as a meter's number, and a reference
  to the application's schema, if it has one.

The Sequence's ID is the Descriptor's Absolute ID, allocated by the Node which made the Sequence. The Descriptor is the
Sequence's first record, at sort key `-`.

### 5.5. Permanence of a Sequence's Security Context

A Sequence's Security Context is permanent: it decides the Sequence's Lane, and a Sequence whose Security Context could
change would have to appear in two Security Contexts' feeds. Moving data to another Security Context is copying it into
a new Sequence, which is checkable and agrees with how a removed member is kept from what is written after its
removal. Deciding the division into Security Contexts at the start is therefore worth care; changing it later is a
rewrite.

### 5.6. Sets

Whatever an application enumerates, such as a household's Sequences, is a Set: an Application Sequence of IDs which
the application maintains. bruce-db's own indexes are System Entities, not Sets.

## 6. Several Versions of one Object

Two writers may change one Object concurrently, each writing a Version with the same Predecessor; and several Nodes may
observe one event, as two devices sampling a battery at the same slot obtain slightly different values of the one true
value, and write Versions of one Object. The Sequence's ConflictResolutionPolicy, stated in its Descriptor, says what
the store does with them:

- **Ordered**: a fixed order over the Versions' values: the latest Version Time first, then the lowest Author ID. The
  first is the head; a Node MAY drop the rest. It serves readings, a re-fetch of a revised bill and the security
  records alike, and it is deterministic on every Node with no application code. The Version Time carries supersession
  and the Author ID is only the tie-break behind it, which is why Section 3.2 binds how the Version Time is set.
- **KeepAll**: no choice is made. Every Version is kept in the Object's Version Sequence. An application reads the
  heads and resolves them, if it wishes, by writing a new Version naming those heads as its Predecessors, which is a
  three-way merge when there are two. This is the only form of "the application decides" the store can honour: the
  store runs on devices and replicates without any application present, so it cannot call one.

The following are not policies: averaging, which makes a new value and belongs in an application's own Sequence of
derived records; and oldest wins, which rewards backdating and has no use.

## 7. Owned Sequences and Proposals

Where writes must be transactional, as when a seat is sold once or a sale is recorded with its reservation, a Sequence
names an Owning Principal in its Descriptor, and the Perimeter MUST refuse a write to it by any other Principal. Other
parties write to a companion Sequence of Proposals: an ordinary Application Sequence in the same Security Context, whose
Descriptor names the Owned Sequence as the one it proposes to, and to which anyone with Write MAY append.

The decisions are made by application code, the decider, acting as the Owning Principal or as an Actor under its
Delegation, which follows the Proposals Sequence from a Cursor as a Client of a Node. It writes the outcome: an accepted
Proposal becomes a new Version in the Owned Sequence, citing the Proposal's Absolute ID; a rejected one becomes an
outcome record beside the Proposal. A Proposal MAY carry an expiry, which is a reservation's time to live. The proposer
learns the outcome by Replication; nothing is sent anywhere. The same shape serves a request to delete something held by
another Domain and a request to join a Domain.

The single place of decision is the Owned Sequence itself, not a single process. A write to an Owned Sequence MUST name
as its Predecessor the Sequence's current head, and the Perimeter MUST refuse a write whose Predecessor is not the head.
Any number of instances of the decider may therefore run at once: two which take the same Proposal both attempt a
write, one succeeds, and the other sees the new head, reads again and finds the Proposal decided. The order of
decisions is the order of the Owned Sequence's Versions, which every copy sees alike. No lease or fencing row is needed,
and the rule is trivially satisfied by a single decider on a device.

## 8. Keys and storage

A hash key is `<Domain ID>/<Kind>/<Sequence ID>`, each ID in Canonical form. The Domain is the record's Domain of
origin, so that a Node tells its own records from its copies of another Domain's by the first part of the key. The Kind
is bruce-db's: `principal`, `security.*` and `directory` for System Entities, and `data` for every Application
Sequence; an application never defines one. A hash key therefore names no application thing: a server, a backup or
DynamoDB sees `<Domain ID>/data/<Sequence ID>` and learns nothing of which applications are in use or what is kept.
DynamoDB places an item by a hash of its whole partition key, so the keys spread over its partitions, and listing by
prefix, which DynamoDB cannot do, is never relied upon.

On disk, every Sequence is placed in a directory by the last characters of its Sequence ID, which vary, since a Type 1
ID's leading characters are those of the Node which made it; how many is a setting of the store
([backends.md](backends.md) Section 4.1).

The hash key and the sort key are part of the stored record on every backend, written into it beside the value and the
metadata (record-types.md Section 3.5), as well as being DynamoDB's keys or a file's path and position. The redundancy
is deliberate: a record read from any backend, or copied out of one, carries its own keys. A backend MAY derive what its
layout already encodes rather than store it again, as a file-backed store may take the hash key from the path, provided
every record it serves carries both.

The IDs of the stored record's own fields, the keys, the Version's identifiers, the Content Hash, the Node and the Keys
named in signatures, are held in one text form throughout a store, as bruce-id.md Section 3.3 asks of any one context,
and in a store whose hash keys become file paths that form is the Canonical one, since a path must survive a
case-insensitive file system and a Block is a prefix of the Canonical form alone. The IDs inside a SignedText are the
signer's and are kept as written, in whatever form the signer chose, so a record may hold the same ID in two forms, once
in the store's and once in the Author's; the store's form is the one it sorts and compares by.

A SignedText, the submission and each Notary's or reviewer's statement (Section 3.1), is held by every store exactly as
its bytes were signed, in the byte-string form the store has: a String or Binary attribute in DynamoDB, a byte string in
a binary encoding such as CBOR, and in a JSON lines file either inline, as the JSON string the wire carries, or
detached. A detached text's field holds `{"bytes": n}` in the record's line, and the text itself follows the line as the
next n bytes and a newline, the detached texts of a record following it in the order their fields appear. Only a
SignedText field may be detached, which is what makes the object form unambiguous to a reader of the schema, and a
SignedText holds no line break (Section 2.5), so the file stays one of lines. Detaching exists because a JSON text
inside a JSON string pays a backslash for every quotation mark, and a signed text inside a record is JSON twice over
(example-smart-home.md Section 4); a store which holds byte strings natively has nothing to detach.

## 9. Schemas

Schemas belong to applications. bruce-db never reads a payload, so nothing the store does can depend on a schema; an
application which wants one names it in the application's part of the Descriptor. As advice to applications rather
than a mechanism: a schema SHOULD be identified by a Bruce ID its publisher allocates once and publishes with the
schema, so that every installation knows it without deriving anything and two applications agreeing a format share one;
a minor change is additive, and a new major version is a new schema and new Sequences.

## 10. Changes from foundations.md

For checking against the master, this document departs from foundations.md as follows:

- The Absolute Hash is replaced by the Absolute ID, allocated; the Relative Hash by the Object ID, allocated or
  constructed; the Base by the Predecessor, renamed to avoid the Base ID of bruce-id.md.
- A record identified by a pair of Entities, such as a Membership, has no ID of its own: its Object ID is the Compound
  ID of the pair, bruce-id.md's Type 8, and its changes are its Versions.
- A Trusted Node writing as its own Author, a device storing its own readings, writes no Notarisation: its signature is
  the vouching, and the chain starts at the first Perimeter crossed.
- The signed texts are a scalar of their own, SignedText, which a store holds byte-exact in its own byte-string form,
  detached from the record's line in a JSON lines file (Section 8).
- Identity Objects and Identity Hashes are gone, since nothing is identified by a hash, and with them the canonical
  form of foundations.md Section 3.3, RFC 8785 with NFC, the number rule and sorted sets: a signed text parses as its
  type, holds no line break and is compact by convention (Section 2.5). The Content Hash names a submission until it
  has an Absolute ID.
- Absolute IDs are assigned by the admitting Trusted Node and returned to the Client, not chosen by the writer, and
  are Type 1 IDs, a Base ID with a Suffix, so that a Node's Block is spent on Entities and never on Versions.
- A Sequence's ID is its Descriptor's Absolute ID, not a hash of the Descriptor; a schema's ID is allocated, not
  derived from the publisher's Key.
- Notarisation is a chain, one entry per Perimeter crossed, each signed by its Notary.
- The Author's signature is always part of the value; Shared Secret protects hops and replaces no signature.

## 11. Open decisions

- [x] **Where Notarisations are kept**: in the record's metadata on its own line, beside the value (backends.md
      Section 4.5).
- [ ] **The name Object ID.** overview.md calls the same thing the Base ID of a resource, which collides with the Base
      ID of bruce-id.md; one of the two names should go.

[bruce-id.md]: https://github.com/bruceskingle/bruce-id/blob/main/docs/bruce-id.md
