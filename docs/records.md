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
foundations.md.

### 1.2. Conventions

MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119. Terms in capitals are defined in the [glossary](glossary.md).
Every identifier is a Bruce ID, as [bruce-id.md] specifies, held in one fixed-width form wherever it is stored
(bruce-id.md Section 3.3); Type 0 IDs in examples are written in the Short form. A worked example of the messages this
document describes, a chat between two Domains, is [example-chat.md](example-chat.md).

## 2. Identifiers

### 2.1. The Version ID

Every record has an ID, its **Version ID**: the ID of one Version of an Object, or of an Observation (Section 2.2). It
is allocated by the Node on which the record is written, from the sub-Block its Domain granted that Node (domains.md
Section 2.2), or built from IDs allocated before, and written into the submission, so that the Author's signature covers
it. Which Type of Bruce ID a Node allocates is its own choice, and any Type will do, provided the Node never gives one
ID to two Versions; Section 2.6 says which Type each kind of record is expected to have. A Node which issues Type 1 IDs
does so under a Base ID of its own, or one in its sub-Block, and allocates the Indexes below it, as Section 8 of
bruce-id.md describes, so that it spends its sub-Block on the Entities it makes and not on every Version. Because the
writer allocates, a Version, an Object and a Sequence all have their IDs before any Trusted Node sees them, and records
which refer to one another can be written together, offline, on a Client Node (Section 4.5). A Client without a store of
its own, which therefore holds no sub-Block, asks a Trusted Node for IDs before it composes its submission
(perimeters.md Section 6.2). A Node saves its counter before it uses an ID, and checks each ID against its Record Index
(Section 2.7).

A Version ID is never reused and the Version it names never changes, so a reader holding one can cache what it names for
ever. Two Versions made anywhere, by anyone, never share a Version ID, because no two Nodes hold overlapping Blocks, and
no Version shares its ID with an Observation (Section 2.7); only the records of one Observation, and the first Versions
of an Object whose ID anyone can build, share theirs, by design (Section 2.2). A Perimeter checks it: for a record of
its own Domain, that an ID the writing Node allocated lies in that Node's sub-Block, and that the Base IDs of one built
from IDs allocated before lie in Blocks it knows; for a record from another Domain, that they lie in Blocks that Domain
has declared and, for a Global Block, that the Registry confirms (bruce-id.md Sections 9.2 and 10). A Perimeter meeting
an ID in a range it does not know, from a Domain it knows, holds the record and refreshes that Domain's declared Blocks
and its copy of the Registry before deciding, since a declaration can arrive after the first record issued under it.
Which Block a Node holds, how a Domain's Blocks are sub-allocated to its Nodes and how a Domain declares them to its
peers, is in [domains.md](domains.md) Section 2.2.

bruce-id.md's Types are of two kinds (bruce-id.md Section 4.2). An **Indexed ID**, of Type 1, 2, 3 or 8, is a Base ID
followed by an **Index**: one which the Base ID's holder allocates under it, a timestamp, or a second Base ID. Every
other ID, a Type 0 ID or a Hash ID, is a **Simple ID**, one value. An Indexed ID places what it names under its Base ID,
which is what lets an Observation be found from its ID alone (Section 2.2).

### 2.2. Objects and Observations

A record is one of two kinds, and its writer says which when it writes it. In the schema, **Record** is an interface
which every record implements, with one required field, its `id`, its Version ID, and the two kinds are its
implementations:

- **Object.** An Object is a thing which changes, such as a note typed by a person, a bill fetched from a supplier, a
  setting or a Membership, and each of its records is a **Version** of it. A Version carries two fields besides its ID,
  both required: `objectId`, the Object's **Object ID**, and `predecessors`, the Versions it was made from (Section
  2.3), a list which is empty for a first Version. Its first Version is written with an ID which is both its Version ID
  and its Object ID; each later Version has a new Version ID of its own. An Object's first Version is therefore the one
  whose Object ID and Version ID are equal.
- **Observation.** An Observation is a record of a thing at an instant, such as a meter's reading for a half hour or a
  battery's level at a slot. It has no Versions and carries no other ID: no Object ID, no Predecessors, and, since its
  ID gives them, neither a Sequence nor a sort key. Every record of the same thing at the same instant has the same ID,
  whoever wrote it, so that two devices sampling one meter at one slot write two records of one Observation, neither
  knowing of the other. They are settled as Section 6.3 says.

A Perimeter checks that a submission has the fields of the kind it names (perimeters.md Section 3). A kind of record
which is neither, if one is ever needed, is another implementation of Record, and bruce-db has one of its own: the
**Exception**, a report or a resolution of something which cannot follow the normal flow, whose meaning bruce-db knows
and whose state it works out itself ([exceptions.md](exceptions.md) Section 3.2).

An Observation's ID MUST be an Indexed ID (Section 2.1). Its Base ID is the ID of its **Observation Sequence**, which
holds the Observations of one thing (Sections 2.4 and 5.1), and whose Descriptor says what is observed; its Index is its
sort key in that Sequence. Every observer therefore builds the same ID without coordination, and any Node finds an
Observation from its ID alone, at hash key `<Domain ID>/data/<Base ID>` and sort key the Index (Section 8), with no
entry in an index. The ID is expected to be a Timestamped ID, Type 2 or Type 3, whose timestamp is the instant observed;
a Type 1 ID, whose Index the Base ID's holder allocates, or a Type 8 ID, whose Index is a second Base ID, will do for an
Observation Sequence ordered otherwise. The Observation Sequence's ID is allocated once, as its Descriptor's Object ID,
when the application registers the thing observed, from the Block of the Node which registered it, and every Observation
of one Observation Sequence MUST use the same Type (bruce-id.md Section 4.2). Each kind of thing observed has an
Observation Sequence of its own: a device's power and its temperature are two, since readings of both at one instant
would otherwise have one ID. An Observation Sequence's ID, as a Base ID, names nothing else: every Indexed ID under it
is one of its Observations, and a Perimeter refuses any other record with one, so that an Object's Version and an
Observation never share an ID.

A **compound Object** is an Object identified by two Entities, which has no identity apart from them: a Membership by
its Security Context and its member, a Delegation by its Subject and its Actor, a Node's record by its Domain and its
Principal, a Peering by the two Domains. Its Object ID is the Compound ID of the two (bruce-id.md Section 4.2, Type 8),
in the order the record type states, so that the Perimeter refuses a second Object for the pair without a lookup. The
record carries the two IDs as fields as well, and the Perimeter MUST check that the Object ID is the Compound ID of
those two fields. Its history, each change of Permissions, each rotation, its removal, is the Object's Versions. Since
anyone can build its ID, two writers which create one at once, such as two Admins adding one member, write two first
Versions with one Version ID; they are two heads, contention like any other, and the standard tie-break chooses between
them until a Version naming that ID as its Predecessor resolves it (Section 6).

### 2.3. The Predecessor

A Version made by changing an existing Version carries that Version's Version ID as its Predecessor. Two Versions with
the same Predecessor were made concurrently. A first Version has no Predecessor, and nor has an Observation, each of
which is recorded independently of the others. A writer which changes an Object names as Predecessors every head of it
which it holds (Section 6), so that a Version which resolves concurrent Versions, an application's merge or a re-fetch
of a thing fetched before, carries each of them. An Object's Versions and their Predecessors are a directed graph, and
that graph, never a clock, is their order (Section 3.2). A Predecessor which names the ID of several first Versions of a
compound Object names each of them which the store holds.

### 2.4. Sequence IDs and Blob IDs

A Sequence is identified by the Object ID of its Descriptor, which is its first record (Section 5.4), and since the
writer allocates it, the Sequence's ID is known before the Descriptor is written. An Observation Sequence's Descriptor's
Object ID is a Type 0 ID, the Base ID of every Observation in it, and it holds those Observations and nothing else
(Section 2.2). A Blob is identified by an ID allocated when it is stored, and a checksum of its bytes is kept beside it.

### 2.5. Hashes and the form of a signed text

An earlier design identified Versions, Objects and Sequences by hashes of their content or of a description of them.
No identifier in bruce-db is now a function of content or of a secret: every identifier is allocated by a Node, from a
sub-Block its Domain granted it.
A Version therefore cannot be checked against its identifier; its authenticity rests on its Author's signature where
there is one, and on the Notarisations of the Domain holding it.

No hash names a record, either. A statement about a submission, a Notary's or a reviewer's, is bound to the submission's
bytes by being signed together with them, a countersignature (Section 3.1), and where a Node needs to know whether two
records with one ID are the same record, it compares their bytes (Section 2.7). An earlier version of this document
named a submission by a hash of its bytes, its Content Hash, for both. A countersignature binds as firmly, since every
signature scheme hashes what it signs, and a comparison of bytes needs no hash; a store MAY keep a digest of a record's
bytes as an optimisation of its own, which it shows to nobody.

A signature is over a text's bytes, the value of the string which carries it, never over the escaped form in which a
JSON envelope shows that string: the escaping is transport, as Base64 is in a JWS.

There is no canonical form. The earlier design needed one because identity was a hash of content, so two writers
describing one thing had to produce one byte sequence, and strings had to be normalised so that a name typed two ways
gave one ID. Now every identifier is allocated, a verifier verifies the bytes it finds and never serialises anything
again, and a Client which resubmits resends the bytes it signed. Nothing depends on two composers producing the same
bytes, so nothing requires them to. A signed text, a submission or a Notary's or reviewer's statement (Section 3.1),
MUST instead meet three conditions, each checked on the bytes without serialising them: it parses as the type its field
names; it contains no line break, U+000A or U+000D, since every SignedText may be written as one line of a file (Section
8), and JSON already requires a line break inside a string to be escaped, so this is a condition on the whitespace
between tokens; and it SHOULD contain no other insignificant whitespace, which is compact JSON and is what every library
writes by default. A Trusted Node MUST refuse a submission which fails the first two, and a Node MAY check any text it
receives in the same way. The payload is a string holding the bytes the Author wrote, which bruce-db neither parses nor
alters, and an encrypted payload is those bytes encrypted. A list in a signed text, such as the Predecessors, is in the
order the Author wrote it, and a reader draws no meaning from the order. A number in a text SHOULD be one every reader
can hold exactly, an integer within 2^53, since a JavaScript Client can read no other; that is interoperability, not
canonical form.

### 2.6. Bruce IDs in bruce-db

bruce-db identifies every Entity, among them Domains, Principals, Security Contexts, Nodes and Objects, by a Bruce ID in
place of the hash it used before. Each bruce-db Domain holds a Block, Global or Private, and sub-allocates it to its
Nodes, which issue IDs from their sub-Blocks as bruce-id.md Section 8 describes. Which Type each kind of Entity uses is
in the table below, and the documents which define the Entities say more. An Entity is never named by a Hash ID
(bruce-id.md Section 1.3). An allocated ID carries nothing of what it identifies, so bruce-db keeps whatever checksum or
authenticator a record needs beside the ID, never within it. A thing which is identified by two Entities, such as a
Membership by its Security Context and its member, is named by the Compound ID of the two (Section 2.2), so that every
Node constructs the same name for it.

| Entity | Type expected | Issued by |
| --- | --- | --- |
| A Domain | 0 | the first ID of its Block, at Founding |
| A Principal, user or system | 0 | a Node of its Domain; the founding Owner is the Block's second ID |
| A Security Context | 0 | a Node of its Domain; the Root SC is the Block's third ID |
| A Key, a Device | 0 | a Node of its Domain |
| A Policy, a CipherSuite, a Binding | 0 | the publisher; bruce-db's in Section 6.3's ranges |
| An Object, its first Version | 0, or 1 | the writing Node, from its sub-Block or as an Index under a Base ID of its own |
| A later Version of an Object | any; 1 expected | the writing Node: its Base ID, and an Index it counts, reserved under a mark (bruce-id.md Section 8) |
| A Sequence | its Descriptor's; 0 for an Observation Sequence | its Descriptor's Object ID |
| A Blob | 0, or 1 | the Node which stores it |
| An Exception | 9 | its handler's Domain Exceptions Sequence's Base ID and the digest of its subject |
| An Observation | Indexed, MUST; 2 or 3 expected | its Observation Sequence's ID, and the instant observed |
| A Membership, an Edge, a Delegation, a Node's record, a Peering, a SecurityContextMemberKey | 8 | constructed from its two Entities |

A bruce-db Node accepts a record from another Domain only if three checks pass: the writer is authenticated; the
record's Security Context allows the writer to write it; and, for a new record, the Base IDs of its Version ID lie in a
Block the issuing Domain holds, as that Domain has declared to the receiver and, for a Global Block, as the receiver's
copy of the Registry confirms (bruce-id.md Section 9.2; [registry.md](registry.md)). Which Node within the issuing
Domain issued it is that Domain's own affair, checked by its Perimeter and vouched for by its Notarisation. The third
check is what makes allocated IDs worth their Registry: a compromised Domain can poison only its own Blocks. Because
replication relays records, the third check is made against the issuer, not the sender; how a receiver knows the issuer
of a relayed record is the Notarisation chain of Section 4. For content named by a Hash ID, which no Node issues, the
third check is instead that the receiver recomputes the digest of the content and it equals the ID, so that no Node can
put content under a name which is not its own.

### 2.7. The Record Index

A record refers to another by its ID: a Version ID for one Version, an Object ID for an Object's current Version, an
Observation's ID for the Observation as Section 6.3 settles it. Every Node keeps a **Record Index**, from each ID it
holds to where its record is, its hash key and sort key, so that a reference is followed with one lookup, whichever
Sequence, Security Context or Domain the record is in. An Object needs no entry of its own, since its Object ID is its
first Version's Version ID, whose entry says where its Versions are. A record of another Domain is found the same way in
a copy of it, such as a Client Node keeps of a Domain it may read; the ID's Block says which Domain issued it (Section
2.1).

In the model every record has an entry. An Observation's entry, though, would say only what its ID already says, its
Observation Sequence and its Index (Section 2.2), and a capture device writes thousands of Observations a day, so a Node
MAY leave Observations out of its Record Index, and Exceptions likewise, whose Type 9 IDs give their place
(exceptions.md Section 3.2). A read which names the kind it expects is then one operation either way: an Object's
Version through the Record Index, an Observation at the place its ID gives. A read of unknown kind looks in the Record
Index and, finding no entry, for an Observation at the place the ID gives, two operations, and returns the record as the
kind it found; where the ID's Base ID is an Observation Sequence the Node knows, it looks at the place first, since the
ID space is the Observations' (exceptions.md Section 6.1). For now every Node leaves Observations out; a store with room
to spare, such as one on DynamoDB, might keep them.

An ID names one Version, one Observation or one Exception, never two of them (Section 2.1), and its Type and Base ID say
which it can be: a Simple ID only an Object's Version, since an Observation's ID is Indexed; a Type 9 ID only an
Exception, since only an Exception has one ([exceptions.md](exceptions.md) Section 3.2); and another Indexed ID an
Observation where its Base ID is an Observation Sequence's ID, and otherwise only an Object's Version. A Node knows its
Observation Sequences, whose Descriptors it holds, which are few, so it tells which from memory, and a duplicate is
checked with one read, of the one place the record could be, which the put reads anyway: the Record Index for a Version,
the place its ID gives for an Observation or an Exception. A Version with an Indexed ID admitted under an Observation
Sequence's ID before that Observation Sequence's Descriptor reached the Node is found when it does, as a Domain
Exception (exceptions.md Section 6.1).

The Record Index is also how a duplicate ID is found. A Version ID names one Version for ever, and a Node adding a
Version whose Version ID it already holds with different submission bytes has found a Node which issued an ID twice,
unless the record declares, under its Author's signature, that it re-encrypts the one held (Section 4.5). The records
which share an ID by design, an Observation's and a compound Object's first Versions, have a narrower duplicate: two of
them signed by one Key at one signing time with different submission bytes, which no correct Node writes, since a Node's
signing times strictly increase (Section 3.2). A Perimeter refuses a duplicate it is given, and where two Trusted Nodes
each admitted one of the two before either saw the other, every Node holding both chooses between them by the standard
tie-break (Section 6.1), so that every Node serves the same one. A duplicate is a Domain Exception
([exceptions.md](exceptions.md) Section 5): both records are kept until it is resolved.

This is **Rule 5** of [domains.md](domains.md) Section 2.5. A Node which issues IDs checks each against its own Record
Index before using it, so that a Node at fault, such as one whose counter went back, finds its own duplicate before
anything it wrote leaves it. A Node's Record Index lacks only what it issued and no longer holds, which happens when its
store is restored or rebuilt; such a store comes back as a new Node, with a sub-Block of its own (domains.md Section
2.2), so that it never issues again what the old one did. A duplicate found anywhere else,
by a Trusted Node receiving a Node's records, is therefore a fault the Node's own checks did not catch, or the work of a
hostile Node, and is handled as one (exceptions.md Section 5). A Client Node's Record Index also lets references to the
records it holds resolve offline.

How each backend keeps the Record Index is [backends.md](backends.md) Section 3.4.

## 3. The Version

### 3.1. Value and metadata

A record has two parts. The **value** is the Version itself, immutable, the same bytes on every copy. It is made of the
**submission**, one JSON text which the Author's Client composed and signed, carried as a string with the signature
beside it; and its IDs, copied from the submission so that a reader finds them without parsing it. The submission text
holds:

- its kind, Object or Observation, and its Version ID (Section 2.1), and, for a Version of an Object, the Object ID: for
  its first Version the same as its Version ID, and otherwise the Object's, which the Author knows; an Observation
  carries none (Section 2.2);
- for a Version of an Object, the Sequence; and the Security Context the record is in;
- the Author, and the Actor where the write was delegated;
- for a Version of an Object, the Predecessors, a list which is empty for a first Version;
- for a Version of an Object in an Application Sequence, the sort key, the application's, an Observation's being its
  ID's Index (Section 2.2); and the signing time (Section 3.2);
- the expiry, `expires`, a time to live, where the writer chose one (Section 3.2);
- where the submission re-encrypts a pending one, the signing time of the one it replaces, as `reencrypts` (Section
  4.5);
- the payload, a string holding the bytes as the Author wrote them, with its content type, a media type, and, in an
  encrypted Security Context, the number of the SC Key which encrypted it and the nonce; bruce-db never reads it.

Beside the text is the Author's signature over the text's bytes, by the scheme the Security Context's CipherSuite
names. Every submission is signed, in every Domain and whatever Peering it may later cross; Shared Secret protects hops
and replaces no signature (peering.md Section 4).

Everything signed in bruce-db is carried this way, as a SignedText (record-types.md Section 2): one text in a field
which is a string on the wire, with its signature beside it and never inside it. The signer composes the text once, as
one line (Section 2.5), and signs its bytes; a verifier verifies the bytes it finds in the field, and nothing is ever
serialised again to check anything, so a store, a schema version which does not know a field, or a library which spells
a number differently can break no signature. A reader parses the text for its fields. A statement about what is already
in the record is **countersigned**: its signer signs the submission's bytes followed by its own statement's, each
preceded by its length in bytes, as eight bytes, most significant first, so that the signature binds the statement to
the exact bytes the signer read, and a verifier, which holds the submission in the record, checks it with no hash of its
own. A reviewer's and a Notary's statements are countersigned. What is not in the record is carried whole, as a text
with its signature: the Notary's statement carries the reviewer's Review whole, since nothing else holds it. The same
rule one level down makes the payload a string, never JSON embedded in the submission, so that the bytes a reader
decrypts or hands to an application are the bytes in the record, and a clear and an encrypted payload have one shape,
which no store parses, indexes or normalises. The payload names no key: the Security Context's record says whether its
payloads are encrypted, fixed when the SC is made, and a member holds the key for a period through a
SecurityContextMemberKey (domains.md Section 4.7; record-types.md Section 4.4).

Both IDs are in the submission, so the Author's signature covers them; a Notary confirms them, and adds nothing to the
value.

The **metadata** is what the store keeps beside the value and may add to as the record travels: its hash key and sort
key, the Notarisations it has gathered (Section 4), and the NodeID through which it came, which is its Lane. A copy of a
record on one Node may carry more Notarisations than a copy on another; the value is identical on both.

A Node given a record it holds, the same ID and the same submission bytes, already holds the value, and merges the
metadata. It verifies each Notarisation it does not hold, its signature, that its Notary held Serve on its Domain's Root
SC at its time, and that it names the signature before it, and adds it; it removes none. Since each Notarisation names
the one before, a record's Notarisations form a tree rooted at the Author's signature, and two copies merge to the union
of theirs. A Notarisation which does not verify is not added, and is a Domain Exception (exceptions.md Section 6.2).
What is the Node's own stays as it was: its Lane, and its marks on a record of its own which is pending or refused
(Section 4.5).

### 3.2. The sort key, the signing time and the expiry

No order of Versions is taken from a clock. Time is subjective in a distributed system: two Nodes' clocks, or two
observers' records of one moment, say nothing reliable about the order in which things happened, so the order of an
Object's Versions is the graph of their Predecessors (Section 6). Clocks are compared only to decide whether a Key or an
authority was in force (perimeters.md Section 4.1), and to make the standard tie-break's arbitrary choice among
contending records, which orders no Versions (Section 6.1). The submission holds three values which look like times and
order no Versions:

- **The sort key**, the application's, which places the Version in its Sequence (backends.md Section 3.3): for an
  Observation, its ID's Index, which for a Timestamped ID is the instant it is of, so that a month of readings is a
  range of keys and a Volume a period of them (Section 5.3); for an entry of an ordered collection, the key its
  DataSetType orders by. It is a label of what the record is about. The store sorts by it and cuts Volumes by it, and
  concludes nothing else from it. A Version in a Version Sequence has none, since that Sequence's keys are the store's
  (Section 5.1).
- **The signing time**, `signedAt`, the writer's clock when it signed. It is what a record which has no Notarisation of
  its Domain is judged by, as one a Trusted Node writes as its own Author (Section 4.2): which of the Author's Keys and
  authority were in force. For every other record the Notary's time is. A signing time beyond the Perimeter's clock by
  more than a margin is refused, as the sign of a clock which is wrong (perimeters.md Section 4.1); one in the past is a
  claim, kept, so that a device which was offline for a week loses nothing. A Node's signing times strictly increase for
  each of its signing Keys: it never signs a `signedAt` at or before the last it signed with that Key, and where its
  clock says otherwise, as after a restart or a correction of the clock, it uses the last plus a nanosecond. A record
  which revises one its own Key signed therefore always wins the standard tie-break against it (Section 6.1).
- **The expiry**, `expires`, which the writer MAY give: a time to live, after which the record is deleted (protection.md
  Section 6.6). The current Version's expiry is its Object's, so that an Object's history goes with it, and a new
  Version gives it another, or none; an Observation's is that of the record which settles it (Section 6.3). Comparing it
  with a Node's clock decides when a record goes, never the order of anything.

A time which a person cares about, such as when a message was written or what period a bill is for, belongs in the
payload.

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
- the Version's Version ID and Object ID, which the Notary confirms;
- what it admitted: a write by the Author, with the reviewer's signed decision if there was a review, or a transfer
  under a named Peering from a named Domain;
- the signature of the Notarisation before it, if any, so that the chain is by value.

A Version whose Author is the admitting Trusted Node's own Principal, such as a reading a capture device takes and
stores itself, is not notarised by that Node: the Author's signature is the Node's vouching, and a statement by the same
Key over the same identifiers would add nothing but bytes. Such a record carries no Notarisation until it first crosses
a Perimeter, where the Notary which admits it names the Author's signature as the one before its own, so that the chain
is by value from the first signature. Until then the signing time stands where the Notary's time would, since the Author
and the Node whose clock would have stamped it are one. perimeters.md Sections 4.3 and 6.1 say what the Node writes and
what a receiving Node checks.

### 4.3. The signature

The Notary countersigns the submission with its statement (Section 3.1), with its own Key, always, which binds the
statement to the Version's bytes. Since the signature covers the submission and the statement carries the previous
Notarisation's signature, the chain can be checked by anyone holding the Notaries' public keys, in any Domain and at any
later time, from the bytes as carried. Where the record crossed a hop which its Peering protects with Shared Secret
(peering.md Section 4.2), the tag which authenticated the hop was verified by the Notary at Transfer and is not kept,
since only the two parties to the hop could ever check it; the signature remains the proof.

### 4.4. Which Notarisation counts

Validity is decided per Domain. Within Domain BB, a record is valid because BB's own Trusted Node notarised it; AA's
Notarisation is provenance, which says where the record came from and lets it be traced to its Author and its Domain of
origin. A Node MUST NOT serve or act on a record of foreign origin which lacks its own Domain's Notarisation, which is
to say that every record enters through the Perimeter. The Domain of origin is that of the first Notarisation, or the
Author's where the record has none yet (Section 4.2), The record's hash key names its **owning Domain**, the Domain
whose SC it is in (Section 8), which is the Domain of origin but for a Foreign Member's write: the member's own Domain
notarises it first and sends it to the owning Domain (peering.md Section 7.2), and holds its copy as pending, valid in
the owning Domain's SC only once it carries the owning Domain's Notarisation.

A Domain may admit one Version more than once, as when a Client which had no answer from one Trusted Node submits it
again to another before the first admission has reached the second. It is still one record, and its metadata keeps
both Notarisations (Section 3.1); none is chosen over the other. Each is checked on its own, and the record is valid in
the Domain if any of the Domain's Notarisations on it verifies. A security record so admitted is in force from the
earliest of them. A Notary which later transfers the record names as the one before its own whichever it holds, since
a record's Notarisations form a tree (Section 3.1).

### 4.5. Pending records

A record written on a Client Node (perimeters.md Section 3) has its IDs and its Author's signature, and no Notarisation:
it is **pending**. The Client Node holds it in its own store, shows it to its user as not yet admitted, refers to it and
builds on it, and serves it to nobody else; it is not replicated, since no Node of the Domain holds it as valid. When
the Client Node reaches a Trusted Node it first replicates, so that it holds what changed while it was away, and then
submits its pending records, in the order it wrote them, by Ingestion (perimeters.md Section 4.1). The Trusted Node
answers each with its Notarisation, which the Client Node adds to the record's metadata (Section 3.1), and the record
is pending no longer; the value is unchanged, and the copy which later reaches the Client Node by Replication is one it
already holds.

Admission is decided at the Notary's time, not when the record was written. A record written offline with a Key, or
under a Membership, which is revoked before the record reaches a Trusted Node is refused, which is the point of revoking
a lost phone's Key. A security record, a Key, a Membership or a Delegation, may be written offline: it is in force from
its Notary's time, never from when it was written, and it MUST name the current head of its Object as its Predecessor
(perimeters.md Section 4.1, checks 3 and 5), so that a change made offline to what someone else has since changed is
refused rather than undoing their change.

A pending record which is refused is never dropped. The Client Node records the refusal as a Local Exception, which it
resolves itself where it can and otherwise shows its user ([exceptions.md](exceptions.md) Section 2). The commonest is a
payload encrypted under an SC Key which an Admin replaced while the Client Node was away (protection.md Section 6.4):
the Client Node decrypts the payload with the old key, which it holds, encrypts it again under the new SC Key, which
reached it by Replication, signs the new submission, and submits that. The re-encrypted submission keeps every ID, the
Predecessors and the sort key, so that the records which refer to it are unaffected, and names the signing time of the
one it replaces as `reencrypts`. A Node which holds both, since the first was admitted somewhere after all, keeps the
re-encrypted one and holds the other as replaced; the Author's signature over the declaration is what distinguishes a
re-encryption from a duplicate ID (Section 2.7).

## 5. Sequences

### 5.1. The three SequenceTypes

A Version Sequence holds one Object's Versions, at the hash key `<Domain ID>/<Kind>/<Object ID>`, with the set of its
heads beside them, so that the current Version is found without reading the rest (backends.md Section 3.3). Its order is
the graph of the Versions' Predecessors (Section 6), not the order of its keys. An Application Sequence holds a
collection kept by an application, cut into DataSets by its DataSetType. An **Observation Sequence** holds the
Observations of one thing, at `<Domain ID>/data/<Sequence ID>`, its ID being the Base ID of every Observation in it and
its Observations' Indexes its sort keys (Section 2.2), and nothing else; it is cut into DataSets as an Application
Sequence is. The store needs to know only which of the three a Sequence is; everything about what its Objects mean
belongs to the application.

Observations, such as a reading or a sample, are held inline in their Observation Sequence, since they have no Versions
and need no Version Sequence: a month of readings is one Query, never 1,488 Gets.

### 5.2. Entries

An entry in an Application Sequence is either a copy of a Version or a pointer to one:

- The default pointer is an Object ID, meaning the Object's current Version (Section 6), which needs no update when the
  Object changes. A Version ID is a pointer to a deliberate snapshot. Either is followed through the Record Index
  (Section 2.7).
- Copies in place of pointers, for speed at a scale where the extra lookup matters, are a cache, to be added later.
- A Blob is a Version held in the blob store or in S3, with a pointer in the Sequence.

### 5.3. DataSets and Volumes

An Application or Observation Sequence's DataSetType is one of SingleRecord, List, OrderedList, Monthly,
MonthlyFixedSlot or MultiQuery, and says how the Sequence is cut into the DataSets an application reads as a unit. A
Volume is the records of a Sequence for one period of its sort key, such as a month, and is the unit in which records
are kept, copied between Nodes, and dropped by a device which has run out of room, to be fetched from another Node when
asked for (replication.md Section 7.1). It is not what retention deletes: a record is deleted at its expiry, in
whichever Volume it is (protection.md Section 6.6). A Version Sequence has no DataSets, and is one Volume.

### 5.4. Descriptors

A Descriptor has two parts:

- In the clear, what the store acts on: the Security Context, the SequenceType (Section 5.1), the DataSetType, and the
  Owning Principal if there is one.
- The application's part, which MAY be encrypted: what the Sequence is about, such as a meter's number, and a reference
  to the application's schema, if it has one.

The Sequence's ID is the Descriptor's Object ID, allocated by the Node which made the Sequence, and known before the
Descriptor is written, so the Descriptor's own submission names it. The Descriptor is the Sequence's first record, at
sort key `-`. An Observation Sequence's Descriptor has a Type 0 Object ID, which is the Base ID of its Observations.

### 5.5. Permanence of a Sequence's Security Context

A Sequence's Security Context is permanent: it decides the Sequence's Lane, and a Sequence whose Security Context could
change would have to appear in two Security Contexts' feeds. Moving data to another Security Context is copying it into
a new Sequence, which is checkable and agrees with how a removed member is kept from what is written after its
removal. Deciding the division into Security Contexts at the start is therefore worth care; changing it later is a
rewrite.

### 5.6. Sets

Whatever an application enumerates, such as a household's Sequences, is a Set: an Application Sequence of IDs which
the application maintains. bruce-db's own indexes are System Entities, not Sets.

## 6. Contending records

### 6.1. The standard tie-break

Several records can contend for one place: the heads of an Object, the records of one Observation, or two records which
claim one ID. Every Node chooses among them by one **standard tie-break**, so that every Node holding the same records
makes the same choice, whatever order they arrived in. It compares two records by the first of these in which they
differ:

1. **The signing time.** The later `signedAt` wins.
2. **The Author.** The lowest Author ID wins.
3. **The signing Key's ID.** The lowest wins, between two of one Author's Devices signing at one instant.
4. **The submission.** The lower submission bytes win. Two records reach this step only when they have one ID, one Key
   and one `signedAt`, which no correct Node writes: it is a duplicate (Section 2.7).
5. **The signature.** The lower signature bytes win. Two records which reach this step are one submission signed twice
   by a randomised signature scheme: the same content, which does not contend, and a Node keeps one of them.

The tie-break is an arbitrary choice which every Node makes alike, not an order of events. The signing time is as good a
basis for it as any other, since every Node compares the same signed values, whatever any clock says; it gives the
answer a person expects in most cases, the latest report or change; and where it does not, the harm is bounded, since a
Perimeter refuses a signing time ahead of its clock by more than a margin (Section 3.2), and a Version's contention goes
to a person or the application to resolve (Section 6.4). It never orders an Object's Versions, which their Predecessors
do. It is the answer wherever the store needs one record and has several: the record it acts on, for a record the
database interprets, such as a Membership, a Key or a Policy, and the record a reader is given when it asks for one.

### 6.2. An Object's Versions

An Object's Versions form a directed graph, each naming its Predecessors (Section 2.3), and that graph is their only
order. A **head** is a Version which no Version held names as a Predecessor. When an Object has one head, it is the
Object's current Version. It has several when Versions are concurrent: two writers each changing the same Version, or
two writers creating one compound Object (Section 2.2). Between concurrent Versions there is no true order, and a clock
would only guess at one (Section 3.2). A reader MAY ask for every head, or for one, and is then given the head which
wins the standard tie-break.

Several heads are resolved by a new Version naming each of them as a Predecessor, which leaves it the one head: an
application's merge, an Admin's choice, or the next re-fetch of a thing fetched before. A Node MAY drop a Version which
a Version it holds names as a Predecessor; it MUST NOT drop a head, since a later Version which names only one head
would then leave Nodes disagreeing on which is current.

A Node which drops a Version keeps its ID with the Version which superseded it, and those it had superseded, as the
store's own, beside the record and not in it, never signed, and given only with the record in the feed and a Full Copy
(replication.md Sections 3.2 and 5.2), as the word of the Trusted Node which sends it. A store which
holds an earlier Version, and never saw the Versions between, then settles a later one as superseding it, not as a
second head, and an earlier Version sent again is stale, not a fork.

Averaging is no resolution the store makes: it makes a new value, which belongs in an application's own Sequence of
derived records.

### 6.3. An Observation's records

An Observation's records have no Predecessors and are not Versions of one another: each is one writer's record of the
same thing at the same instant, as two devices sampling a battery at one slot obtain slightly different values of the
one true value. Several writers are there for redundancy, not for several answers, so a Node keeps one record of an
Observation, the one which wins the standard tie-break, and a record which loses to the one it holds is dropped, or put
in a contention record where its SC's policy is Resolve (Section 6.4). Since the tie-break orders every pair of records
the same way, every Node keeps the same record whatever order they arrived in. The latest report wins, so that a source
which revises what it reported, as a supplier re-rates a half hour weeks later, is honoured whichever device fetches the
revision.

### 6.4. Contention

Records which contend are put to a person, or to an application, to resolve, as a **Domain Exception**
([exceptions.md](exceptions.md) Section 3): a Node which finds an Object with several heads, or records which claim one
ID, reports them in the Domain Exceptions Sequence of the SC which handles their SC's Exceptions, under an ID built from
what they contend for, so that every Node which finds the same contention reports it as one Exception. A record the
database interprets is resolved by an Admin, or an Owner for the Root SC; an application's Object by the application,
which reads the Domain Exceptions Sequence and does with it what it chooses, which is presumably to show the records to
a person (exceptions.md Section 3.4).

Several heads are resolved by a new Version naming every one of them as a Predecessor (Section 6.2), which covers them
all, and the Exception is closed by that alone. Until it is resolved the store acts on, and gives readers, the winner of
the standard tie-break.

The SC's **ConflictResolutionPolicy**, fixed in its record (domains.md Section 4.1), says what is done with Observations
from different Keys, which differ as a matter of course:

- **Settle**: the standard tie-break chooses, no Exception is reported, and the losing records are dropped, as a
  household's readings need;
- **Resolve**: they are contention like any other, and the losing records are kept whole in the Exception's report.

Records which claim one ID, a duplicate, are a Domain Exception whatever the policy, of the Root SC, since they mean a
broken or hostile Node (exceptions.md Section 5).

## 7. Owned Sequences and Proposals

Where writes must be transactional, as when a seat is sold once or a sale is recorded with its reservation, a Sequence
names an Owning Principal in its Descriptor, and the Perimeter MUST refuse a write to it by any other Principal. Other
parties write to a companion Sequence of Proposals: an ordinary Application Sequence in the same Security Context, whose
Descriptor names the Owned Sequence as the one it proposes to, and to which anyone with Write MAY append.

The decisions are made by application code, the decider, acting as the Owning Principal or as an Actor under its
Delegation, which follows the Proposals Sequence from a Cursor as a Client of a Node. It writes the outcome: an accepted
Proposal becomes a new Version in the Owned Sequence, citing the Proposal's Version ID; a rejected one becomes an
outcome record beside the Proposal. A Proposal MAY carry an expiry, which is a reservation's time to live. The proposer
learns the outcome by Replication; nothing is sent anywhere. The same shape serves a request to join a Domain. A request
to delete is never sent to another Domain, which deletes by its own Policies (peering.md Section 8.5).

The single place of decision is the Owned Sequence's **sequencer**, the one Trusted Node its Descriptor names, which
alone admits its Versions, so that one store decides their order; any other Node refuses one, naming the sequencer to
submit it to. Each Version takes the next **position**, one after the head's, as its sort key, written in twenty digits
so that the keys sort as the positions count, and the sequencer refuses any other. Any number of instances of the
decider may therefore run at once: two which take the same Proposal both attempt the next position, one succeeds, and
the other is refused, reads the new head and finds the Proposal decided. The order of decisions is the order of the
positions, which every copy sees alike, and a Version's Predecessors keep their meaning, the earlier Versions of its own
Object, none for a new one. No lease or fencing row is needed, and the rule is trivially satisfied by a single decider
on a device. While the sequencer is down nothing is written to the Sequence, though Proposals still are; moving the
role, cleanly or by force, is future work (domains.md Section 8). The Owning Principal needs no Write in the SC: owning
the Sequence is the permission. The first Owned Sequence is the Domain's sub-Blocks (domains.md Section 2.2).

## 8. Keys and storage

A hash key is `<Domain ID>/<Kind>/<Sequence ID>`, each ID in Canonical form; an Observation's is `<Domain ID>/data/<Base
ID>`, its Base ID being its Observation Sequence's ID, and its sort key its ID's Index (Section 2.2). The Domain is the
record's owning Domain, the Domain whose SC it is in (Section 4.4), so that a Node tells its own records from its copies
of another Domain's by the first part of the key, and an Object's Versions are under one hash key whichever Domain wrote
each. The Kind is bruce-db's: `principal`, `security.*` and `directory`, each SC's directory of Attestations (domains.md
Section 3.6), for System Entities, among them `security.keys` for the SecurityContextMemberKeys, kept apart so that a
backup can be made without them (protection.md Section 6.6), `exceptions` for the Domain Exceptions Sequences, `local`
for a Client Node's Local Exceptions, which Replication never sends (exceptions.md Section 2.1), and `data` for every
Application Sequence; an application never defines one. A hash key therefore names no application thing: a server, a
backup or DynamoDB sees `<Domain ID>/data/<Sequence ID>` and learns nothing of which applications are in use or what is
kept. DynamoDB places an item by a hash of its whole partition key, so the keys spread over its partitions, and listing
by prefix, which DynamoDB cannot do, is never relied upon.

On disk, every Sequence is placed in a directory by a CRC32 of its hash key, as DynamoDB places an item by a hash of its
partition key, so that the spread is even whatever kind of ID the Sequence has; the function is a setting of the store
([backends.md](backends.md) Section 4.1 and Appendix A.1).

The hash key and the sort key are part of the stored record on every backend, written into it beside the value and the
metadata (record-types.md Section 3.5), as well as being DynamoDB's keys or a file's path and position. The redundancy
is deliberate: a record read from any backend, or copied out of one, carries its own keys. A backend MAY derive what its
layout already encodes rather than store it again, as a file-backed store may take the hash key from the path, provided
every record it serves carries both.

The IDs of the stored record's own fields, the keys, the Version's identifiers, the Node and the Keys named in
signatures, are held in one text form throughout a store, as bruce-id.md Section 3.3 asks of any one context, and in a
store whose hash keys become file paths that form is the Canonical one, since a path must survive a case-insensitive
file system and a Block is a prefix of the Canonical form alone. The IDs inside a SignedText are the signer's and are
kept as written, in whatever form the signer chose, so a record may hold the same ID in two forms, once in the store's
and once in the Author's; the store's form is the one it sorts and compares by.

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

- The Absolute Hash is replaced by the Version ID, allocated; the Relative Hash by the Object ID, allocated or
  constructed; the Base by the Predecessor, renamed to avoid the Base ID of bruce-id.md.
- A record is a Version of an Object, or an Observation, which has no Versions: several writers' records of one
  Observation share its ID and are settled by the standard tie-break (Sections 2.2 and 6.2). An earlier version of this
  document made every reading a Version of an "observed Object", and called the Version ID the Absolute ID, and an
  Object's first Version a "made Object". An Object's first Version now carries its Object ID.
- The two kinds of record are explicit, the two implementations of one Record interface: an Object's Version carries its
  Object ID and its Predecessors, and an Observation no other ID. An Observation's ID MUST be an Indexed ID, a Base ID
  with an Index, whose Base ID is its Observation Sequence's ID and whose Index is its sort key, so that it is found
  from its ID alone, and a Node MAY leave Observations out of its Record Index, which an earlier version of this
  document called the index by ID and gave an entry for each Observation (Sections 2.2 and 2.7). bruce-id.md's Suffix is
  now the Index of a Type 1 ID. An Observation's Sequence is a SequenceType of its own, the Observation Sequence. An
  Observation Sequence's ID names nothing but its Observations as a Base ID, and only an Exception has a Type 9 ID, so
  that an ID's Type and Base ID say which kind of record it can be, and a duplicate is checked with one read.
- A record identified by a pair of Entities, such as a Membership, has no ID of its own: its Object ID is the Compound
  ID of the pair, bruce-id.md's Type 8, and its changes are its Versions.
- A Trusted Node writing as its own Author, a device storing its own readings, writes no Notarisation: its signature is
  the vouching, and the chain starts at the first Perimeter crossed.
- The signed texts are a scalar of their own, SignedText, which a store holds byte-exact in its own byte-string form,
  detached from the record's line in a JSON lines file (Section 8).
- Identity Objects and Identity Hashes are gone, since nothing is identified by a hash, and with them the canonical form
  of foundations.md Section 3.3, RFC 8785 with NFC, the number rule and sorted sets: a signed text parses as its type,
  holds no line break and is compact by convention (Section 2.5).
- Version IDs are allocated by the Node on which a Version is written, from its own sub-Block, and signed in the
  submission, so that records can be written offline and refer to one another before any Trusted Node sees them, as
  hashes allowed; a Trusted Node confirms them. A Node chooses their Type, a Type 1 ID, a Base ID with an Index, being
  expected for a later Version, so that a Node's sub-Block is spent on Entities and never on Versions. An earlier
  version of this document had the admitting Trusted Node assign them, which made every write wait for one.
- A Sequence's ID is its Descriptor's Object ID, not a hash of the Descriptor; a schema's ID is allocated, not
  derived from the publisher's Key.
- A Trusted Node which admits others' records keeps a Record Index (Section 2.7, Rule 5): foundations.md's hashes both
  named and checked what they referred to, and once IDs were allocated an ID said neither where its record was nor
  whether two records claimed it. The index answers both, and a duplicate ID is a Domain Exception (exceptions.md).
- Notarisation is a chain, one entry per Perimeter crossed, each signed by its Notary.
- A hash key names the record's owning Domain, the Domain whose SC it is in, not its Domain of origin, which differ only
  for a Foreign Member's write, which its own Domain notarises first (Sections 4.4 and 8).
- The Version Time is gone, and no order of Versions is taken from a clock: the order of an Object's Versions is the
  graph of their Predecessors, the standard tie-break chooses among concurrent heads, and the submission holds instead
  the application's sort key and the writer's signing time (Sections 3.2 and 6).
- One standard tie-break, by signing time, Author, Key, submission bytes and signature bytes, chooses among contending
  records everywhere, and contention is a Domain Exception, for a person or the application to resolve (Section 6). The
  ConflictResolutionPolicy is the SC's, not a Sequence's, and says only whether Observations from different Keys are
  settled or resolved; Ordered and KeepAll are gone, since a reader asks for every head or for the winner. Two records
  with one Version ID are no longer quarantined: the winner is served while an Admin resolves the Exception.
- Contention is a Domain Exception, kept in the Domain Exceptions Sequence of the SC which handles the contending
  records' SC's Exceptions, not in a contention Sequence of each SC, and the faults earlier called Incidents are Domain
  Exceptions too. An Exception is bruce-db's own kind of record, named by a Type 9 ID, a Base ID with the digest of its
  subject, whose state bruce-db works out from all its reports and resolutions (exceptions.md Section 3).
- There is no Content Hash: a Notary's and a reviewer's statements are countersigned with the submission's bytes, two
  records with one ID are compared by their bytes, and a re-encryption names the signing time of the record it replaces
  (Sections 2.5 and 3.1). A Node given a Version it holds merges the metadata (Section 3.1).
- A pending record which is refused is a Local Exception which its Client Node resolves, re-encrypting it if it was
  refused for its SC Key (Section 4.5).
- A record MAY carry an expiry, a time to live, after which every Node deletes its Object (Section 3.2); a Volume is
  dropped only for room, and fetched again from another Node (Section 5.3).
- The Author's signature is always part of the value; Shared Secret protects hops and replaces no signature.

## 11. Open decisions

- [x] **Where Notarisations are kept**: in the record's metadata on its own line, beside the value (backends.md
      Section 4.5).
- [ ] **The name Object ID.** overview.md calls the same thing the Base ID of a resource, which collides with the Base
      ID of bruce-id.md; one of the two names should go.

[bruce-id.md]: https://github.com/bruceskingle/bruce-id/blob/main/docs/bruce-id.md
