# Perimeters and Ingestion

## 1. Introduction

### 1.1. Purpose and scope

This document specifies how a record enters a Domain: the Perimeter, the boundary of trust which a Domain's Trusted
Nodes enforce; the three parties a Trusted Node deals with, Clients, other Trusted Nodes and Replicas; the three ways a
record arrives, Ingestion from a Client, Transfer from another Domain and Replication within the Domain, and the checks
each requires; the referral of a submission to a compliance function; what the Trusted Node writes when it admits a
record and what it answers; and the principle that authority is checked once, at admission, and carried by the
Notarisation thereafter.

It does not specify what a record is or what a Notarisation holds, which is [records.md](records.md); who may do what,
which is [domains.md](domains.md); how two Domains come to trust each other and authenticate each other's records, which
is [peering.md](peering.md); how records move between Nodes once admitted, which is [replication.md](replication.md); or
keys and ciphers, which are for the Protection document. It supersedes Sections 7, 10.3 and 12.4 of
foundations.md. A worked example, a chat message admitted in one Domain and transferred to another, is
[example-chat.md](example-chat.md).

### 1.2. Conventions

MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119. Terms in capitals are defined in the [glossary](glossary.md).
Every identifier is a Bruce ID, as [bruce-id.md] specifies, held in one fixed-width form wherever it is stored
(bruce-id.md Section 3.3); Type 0 IDs in examples are written in the Short form. "SC" means Security Context.

## 2. The Perimeter

### 2.1. Definition

Every Domain has a Perimeter, its boundary of trust, which its Trusted Nodes enforce: a Node whose Principal holds Serve
on the Domain's Root SC (domains.md Section 4.2). A record is valid within a Domain because one of that Domain's Trusted
Nodes admitted it and notarised it, and for no other reason. Everything after admission is copying between Nodes which
trust one another, or Shards held by Nodes trusted with nothing.

The Perimeter belongs to the Domain, not to a store, in three ways. It is enforced by all of the Domain's Trusted Nodes
at once, and they are one Perimeter because they apply one Domain's Principals, Memberships, Bindings and Blocks, not
because they share code or a machine. A Node whose store holds several Domains stands on the Perimeter of each Domain
whose Trusted Node it is, and applies each Domain's records to that Domain's admissions. A Replica admits records to its
store too, but has no Perimeter of the Domain: it verifies what it can and copies, and decides nothing (Section 4.3).

Where the Perimeter runs depends on the deployment. In the simplest case, one owner, one application and a few devices,
it is the bruce-db library itself; in a household it is the owner's computer and devices; in a hosted service it is the
edge servers. The checks are the same wherever they run, so that a record admitted by a household's own computer is good
when it is later shared with a cloud, with another person or with an organisation.

### 2.2. What a Trusted Node holds

To decide, a Trusted Node MUST hold current copies of the records its decisions read, whether or not it holds the data
of the SCs it serves:

- the Root SC: its own record and the Domain's, the Bindings, the Principals and Nodes indexes, and the Root SC's
  Memberships (domains.md Section 6);
- for each SC it serves, the SC's record and its Memberships, the Keys and their grants, and the Descriptors of its
  Sequences, including each Owned Sequence's Owning Principal and current head;
- for each Principal whose records it admits, the Principal's current Keys and Delegations, from its Domain's Public SC,
  this Domain's or, for a Principal of another Domain, the records of it the Peering brings (peering.md Section 4.1);
- its own sub-Block (domains.md Section 2.2), the Blocks of the Domain's other Nodes, the Blocks each peer Domain has
  declared, and a copy of the Registry's Allocations ([registry.md](registry.md)).

A Node which lacks one of these for a record it is asked to admit MUST refuse the record or hold it until it has fetched
what it lacks, never admit it on an assumption. Which Nodes a Domain makes Trusted is therefore a choice about which
machines may hold its security records in the clear; a Domain which wants a Trusted Node awake at all hours in the cloud
trusts that operator with them (Section 4.3).

## 3. The parties

A Trusted Node deals with three kinds of party, told apart by what they hold on the Domain's SCs:

- **A Client** is the program a person uses, such as an application. One with no store of its own is a **Client**: it
  uses a Trusted Node through its API, as a compliance function or a device's firmware does too, asking it for IDs
  before it composes a submission (Section 6.2). One with a store is a **Client Node**: a Node which holds a sub-Block,
  writes records offline as pending, and submits them when it can (records.md Section 4.5), and which may replicate the
  SCs it may read, of its own Domain and of another's which its Domain receives, but admits nothing. A Client of either
  kind talks only to its own Domain's Trusted Nodes (domains.md Rule 6). A Client submits, reads and follows. It is
  served records one at a time as the Memberships of its Principal allow, and MUST NOT be served a list of a Domain's
  Principals or of an SC's members, which are the Root SC's and the SC's own business (domains.md Section 6).
- **A Trusted Node** holds Serve on the Root SC. It admits records, confirms their IDs, notarises them,
  answers Clients by the access control list, and writes the Domain's indexes. It is the only party which decides.
- **A Replica** holds Replicate on an SC, or on the Root SC for the whole Domain. It holds the records as stored, or one
  Shard of each, and hands them to whoever can authenticate as a Principal the Domain knows, deciding nothing about
  authority: the key is the control on what it hands out, and refusing or throttling parties it cannot authenticate is
  hygiene, not security. It provides durability, capacity, availability and reach, never authority, so the Domain's
  security does not depend on its behaving.

A program's Principal may hold both Permissions, as Smart Home's application and devices do, and a Node is then Trusted
Node and Domain Replica at once. Holding a key is not Read: a Trusted Node MUST refuse to serve a non-member whatever
keys that party has kept. Within a Domain the access control list is checked first and the key second; on a Replica the
key is the only control.

## 4. Three ways a record arrives

A record reaches a Node in one of three ways, and the Node's duties differ for each. Ingestion and Transfer are
admissions, which end in a Notarisation by this Domain; Replication is copying between Nodes of one Domain which already
hold the record as valid.

```mermaid
flowchart LR
    app([Client: Alice's phone]) -->|Ingestion| aa[AA's Trusted Node]
    cf([Compliance function]) <-->|review, decision| aa
    aa -->|Replication| aa2[AA's second Trusted Node]
    aa -->|Shards| relay[(Relays: Replicate only)]
    relay -->|Transfer under the Peering| bb[BB's Trusted Node]
    bb -->|serves| bob([Client: Bob's application])
```

### 4.1. Ingestion

Ingestion is a record entering its Domain for the first time: a submission from a Client, whose Author is one of the
Domain's own Principals, into an SC of this Domain or, as Jeff, a Principal of BB, writing into Bruce's SC in AA, into
an SC of a peer, to which this Domain then sends it by Transfer (peering.md Section 7.2). The submission is as
records.md Section 3.1 defines it, carrying its IDs, whether written just now or held pending on a Client Node for days.
The Trusted Node MUST make the following checks, and MUST admit nothing if any fails:

1. **Form.** The submission text parses as a Submission and holds no line break (records.md Section 2.5), and has the
   fields of the kind it names (records.md Section 2.2): a Version of an Object names a Sequence the Node knows, in the
   SC that Sequence is in (records.md Section 5.5), and carries an Object ID, equal to its Version ID for a first
   Version, and its Predecessors, and its ID is neither a Type 9 ID, which only an Exception has, nor an Indexed ID
   under the ID of an Observation Sequence the Node knows; an Observation carries none of these, and its ID is an
   Indexed ID whose Base ID is the ID of an Observation Sequence the Node knows, in the SC the submission names; for a
   compound Object, the Object ID MUST be the Compound ID of the two fields it stands for (records.md Section 2.2).
2. **Authentication.** The Author's signature verifies against the Author's current Key for the SC's CipherSuite
   (protection.md Section 4.1); a Key is current if it was valid at the Node's own time, now. Where the Author did not
   sign, the Actor's signature verifies against the Actor's current Key and the Actor holds a Delegation from the Author
   which covers Write in the SC and is in force (domains.md Section 3.4), and the Notarisation names the Actor and the
   Delegation's Version ID, on whose word a reader takes the Actor's signature as the Author's; an Actor named beside
   an Author who signed, the Device the Author wrote from, is recorded and not checked. An authority never signs, so a
   write by one is always an Actor's, and a Key for an authority is refused (domains.md Section 3.1). The Author is a
   Principal of this Domain: a Foreign Member submits to its own Domain (domains.md Rule 6).
3. **Authorisation.** The Author holds Write in the SC, for an SC of a peer by the copy of its Memberships in the peer's
   Peering Security Context, and is exported to that peer (peering.md Section 7.1), by its own Membership, by a
   Permission on the Root SC, or along an Edge from an SC it is in (domains.md Section 4.5). For an Owned Sequence the
   Author is the Owning Principal, which needs no Write, this Node is its sequencer, and the Version is at the next
   position after the head (records.md Section 7). A
   security record, a Membership, an Edge, a Binding, a Peering record or a change to an SC's record, is written by a
   Principal with Admin in the SC, names as its Predecessor the current head of its Object, or none for a new Object, so
   that a change written offline cannot undo one made since (records.md Section 4.5), and would not break a Rule, the
   Root SC keeps an Admin (domains.md Section 2.5), nor bring an SC under two Peerings with the same peer (peering.md
   Section 2.2).
4. **Bindings.** Every Binding in force which is a test and which concerns the SC or the action passes: a Threshold has
   its signatures, a Chinese Wall is not breached by this Membership or Edge, a Membership of a Principal of another
   Domain is in an SC where the Foreign Members Policy, resolved up the tree to the nearest Binding, allows one, and a
   write into an SC under Review has the compliance function's acceptance (Section 5). A critical Binding whose Policy
   the Node does not know stops the Node serving the Domain at all (domains.md Section 5).
5. **Time.** The signing time is not beyond the Node's own clock by more than a margin, _recommended_ 60 seconds,
   which would be the sign of a clock which is wrong; one in the past is a claim, kept as written (records.md Section
   3.2). A security record, a Key, a Device, a Membership, a Delegation or a Node's record, is in force from the
   Notary's time, never from its signing time, so that none is backdated and a Key is never used before it was admitted,
   a Founding's records included (domains.md Section 2.4).
6. **Identifiers.** An ID the writing Node allocated lies in the sub-Block of a Node of the Author's Domain, granted to
   it and not withdrawn, or of a Trusted Node of this Domain which allocated it to a Client on request (Section 6.2);
   the Base IDs of an ID built from IDs allocated before, an Observation's or a Compound ID, lie in Blocks the Node
   knows (records.md Section 2.1); and the Node holds, with the ID (records.md Section 2.7), no Version with different
   submission bytes, and, for an Observation or a compound Object's first Version, no record of it signed by the same
   Key at the same `signedAt` with different submission bytes, which would be a duplicate and a Domain Exception
   (records.md Section 2.7, exceptions.md Section 5), unless the submission names that record's signing time as the one
   it re-encrypts and has the same Author, when it replaces the one held (exceptions.md Section 2.3). An ID it holds
   with the same submission bytes is a resubmission (Section 6.2); a record of an Observation which loses the standard
   tie-break to the one held is admitted and then dropped, or kept as contention, as its SC's policy says (records.md
   Section 6.3).
7. **Expiry and encryption.** A submission's expiry, if it has one, is no later than a Retention Binding's longest life
   allows, and one with none is refused where such a Binding requires one (domains.md Section 5); a security record
   carries none. A submission into a deleted SC is refused (protection.md Section 6.6). In an encrypted SC the
   submission carries the number of an SC Key and a nonce, and the SC Key is the newest of the SC's which the Node holds
   (protection.md Section 6.4). Once the Node holds the record of a new SC Key it refuses every earlier one, with no
   grace, and the Client re-encrypts (exceptions.md Section 2.3); this is decided by which SC Key records the Node
   holds, not by a clock. An SC Key the Node does not yet hold is held while it replicates, as an unknown range of IDs
   is (check 6). In a clear SC the submission carries neither. The Node does not decrypt and reads nothing of the
   payload.

The checks are made against the records the Node holds at that moment, and a record which passes them is then admitted
as Section 6 describes. No check is ever made again: not by this Node, not by another Node of the Domain, and not by a
Replica.

### 4.2. Transfer

Transfer is a record of another Domain arriving under a Peering: already notarised by its Domain of origin, and now to
be admitted here. A record of foreign origin which lacks this Domain's Notarisation is not valid here and MUST NOT be
served or acted on (records.md Section 4.4), so every Transfer ends in a Notarisation of this Domain or in a refusal.
The Trusted Node MUST check:

1. **The Peering.** A Peering with the Domain of origin is in force and covers the record's SC, and this Domain's
   oversight SC holds Read in that SC through an Edge, where the Domain requires it (domains.md Section 4.6).
2. **The hop.** The earlier Notarisations verify against their Notaries' Keys, as the public records of the peer's
   Trusted Nodes' Principals give them (peering.md Section 4.1); a record which has none, written by a Trusted Node as
   its own Author (records.md Section 4.2), is vouched for by its Author's signature alone, and this Node's Notarisation
   names that signature as the one before it; each Shard's signature verifies against the Key of the Node which made it
   and, where the Peering adds Shared Secret, its tag against the Peering's pool, and the record reconstructs from its
   Shards.
3. **Form**, as for Ingestion: the record's texts parse and hold no line break, and its Sequence and SC are those the
   Peering shares.
4. **The identifier.** The Base ID of the Version ID lies in a Block the Domain of origin has declared to this Domain,
   and for a Global Block in one the Registry confirms (bruce-id.md Section 9.2; records.md Section 2.6). An ID in a
   range the Node does not know, from a Domain it knows, is held while the Node refreshes that Domain's declared Blocks
   and its copy of the Registry, since a declaration may arrive after the first record issued under it (domains.md
   Section 2.2).
5. **Authorisation.** The Author is a member of the SC with Write: by this Domain's own Memberships where the SC is this
   Domain's, as for a Foreign Member's write, whose Author MUST also be a Principal the peer exports to this Domain;
   otherwise as the copy of the SC's Memberships received under the same Peering says, as at the Notary's time in the
   first Notarisation, or at the signing time of a record which has none.
6. **Bindings and Encryption**, as for Ingestion, in so far as they concern a record of foreign origin: an SC under No
   Foreign Members receives no Transfer at all.

The Node then appends its own Notarisation, of kind transfer, naming the Peering and the Domain it came from (records.md
Section 4.2), and stores the record under the hash key of its owning Domain, the Domain whose SC it is in (records.md
Section 8), so that its own Nodes tell their own records from copies at a glance. A refused Transfer is reported to the
peer in the Peering Security Context (domains.md Section 4.8), with the check which failed, so that the peer can see
what this Domain did not accept; the messages are peering.md Section 6's.

### 4.3. Replication within the Domain

Replication is a notarised record moving between Nodes of one Domain, each pulling from a peer everything after the last
change it saw. The receiving Node MUST check that the record carries its Domain's Notarisation, that the Notary held
Serve on the Root SC at the Notary's time, and that the Notarisation's signature verifies, or, for a record a Trusted
Node wrote as its own Author and so did not notarise (records.md Section 4.2), that the Author's signature verifies and
the Author held Serve on the Root SC at the signing time; then it stores the record. No clock is consulted, no
Membership is re-read for the Author, and no Binding is re-applied: the record's validity was decided at admission and
is carried by the Notarisation.

A Replica does the same with what it can check. One holding records as stored verifies the Notarisation; one holding
Shards verifies each Shard's signature, and its tag where there is a pool, and nothing within it. Either copies what
verifies and serves it to whoever authenticates, deciding nothing. A Replica cannot admit, so a write into the Domain
always needs a Trusted Node awake: a Foreign Member may read a shared SC from a Replica at any hour, but its write waits
for the Domain's Trusted Node, or for a Trusted Node the Domain chooses to run in the cloud, which means trusting that
operator with the Perimeter and with every SC held in the clear.

## 5. Review by a compliance function

A Domain which requires that what is written into an SC be reviewed before it is admitted says so with a Binding of the
Review Policy (domains.md Section 5), naming the SC and the compliance function: a Principal, usually the member of an
oversight SC which holds Read in the SC through an Edge (domains.md Section 4.6), since it must read the payload to
decide. Review serves whatever the Domain wants a reader to check before admission: the content, a card number in a chat
say; and, in an encrypted SC, that the payload decrypts under the key its period names, which a Trusted Node holding no
key cannot check itself, so that nothing enters masked by an encryption of the Author's own which no member can read. A
Policy of its own for that check, needing no human reviewer, is left for later. The function is a Client of the Trusted
Node and bruce-db never calls into it; the exchange is:

1. The Trusted Node, having made the checks of Section 4.1 but before admitting, sends the function a **review** naming
   the submission by its Version ID, with the Domain, the SC and the submission as submitted.
2. The function recovers the SC's key from its own SecurityContextMemberKey, decrypts the payload if the SC is
   encrypted, reads it and answers with a **decision**: a statement naming the submission by its Version ID, itself as
   reviewer, and accept or reject with a reason, countersigned with the submission's bytes (records.md Section 3.1), so
   that the approval is the reviewer's own statement about the exact bytes it read, not the Node's report of it, and a
   Node which sent it one text cannot use its approval for another.
3. On accept the Node admits the record, and the Notarisation carries the reviewer's signed decision (records.md Section
   4.2), which anyone holding the reviewer's Key can check. On reject the Node writes nothing and answers the Client
   with the reason.

The submission's Version ID is the correlation between review and decision, so that neither party need hold state about
the other beyond the open reviews. A submission whose function does not answer is not admitted; how long a Node waits,
and whether it then refuses or holds the submission, is an open decision (Section 10). In the single-actor case the
function MAY be the same process as the Node, the exchange then being a call; the messages are the same.

```mermaid
sequenceDiagram
    participant C as Client
    participant T as Trusted Node
    participant F as Compliance function
    C->>T: submission (Version ID V)
    Note over T: form, authentication, authorisation,<br/>Bindings, time, encryption
    T->>F: review V
    F->>F: decrypt, read
    F-->>T: decision V: accept
    Note over T: allocate Version ID, notarise,<br/>store, write indexes
    T-->>C: accepted V: Notarisation
```

## 6. Admission

### 6.1. What the Trusted Node writes

A submission which passes every check is admitted in one transaction. The Trusted Node:

1. appends its Notarisation, unless it is itself the Author, when its signature on the submission stands in its place
   (records.md Section 4.2): a statement it composes as one text, holding its Principal and Domain, its own time, the
   identifiers it confirmed, what it admitted, a write by the Author with the reviewer's signed decision if there was a
   review, and the signature of the Notarisation before it, with its countersignature over the submission's and the
   statement's bytes beside it (records.md Sections 4.2 and 4.3);
2. stores the record, value and metadata, under its hash key and sort key, and gives it the next number in its Journal,
   so that peers pulling from this Node receive it;
3. writes every index the record changes, in the same transaction: the IndexEntry, signed by this Node, which lists the
   record in an index written beside it, a Membership's reverse entry in the member's SC, a Descriptor's entry in its
   SC's index of Sequences, and the rest of domains.md Section 6, so that no index is ever behind the records it lists,
   and its Record Index (records.md Section 2.7). If the Record Index, or for an Observation the place its ID gives,
   already holds the Version ID with different submission bytes, or a record of the Observation with the same Key and
   `signedAt` and different submission bytes, the Node admits nothing and the duplicate is a Domain Exception
   ([exceptions.md](exceptions.md) Section 5), unless the new record re-encrypts the one held (check 6).

Either all of this is done or none of it; a Node which fails part way admits nothing, and the Client, receiving no
answer, resubmits (Section 6.2). The Node's own clock gives the Notary's time, which is what decides whether a Key or a
Membership was valid when the record was admitted; the sort key and the signing time play no part in that (records.md
Section 3.2).

### 6.2. The answer

The Node answers the Client by the submission's Version ID: **accepted**, with the Notarisation, or **rejected**, with
the reason, which for a failed check names the check and for a review names what the function said.

A Client which loses the answer resubmits the same submission. A Node MUST recognise a submission it has already
admitted, by its Version ID in its Record Index and the same submission bytes, and answer with the earlier Notarisation
rather than admit it again; a Node SHOULD keep a submission it has rejected long enough to answer a retry with the same
rejection.

A Client without a store asks a Trusted Node for the IDs it needs before it composes a submission. The Node allocates
them from its own sub-Block, as it would for a record of its own, and answers with them; an ID allocated and never used
is a gap, which costs nothing. The Node's check of identifiers (Section 4.1, check 6) accepts IDs it allocated this
way.

## 7. Authority is checked once

A record's validity is decided at admission and carried by the Notarisation; nobody re-derives it from history. An
access decision is therefore a read of the current records, a few reads bounded by the depth of the SC graph, never a
walk over the Domain or a replay of its past (domains.md Section 4.5). A record which arrives late, by Replication, is
subject to the store's ordinary rule: an Object's current Version is chosen from the graph of its Versions (records.md
Section 6), never by a time.

This accepts two things, and the design answers each elsewhere:

- A Trusted Node decides on the state it has. A removal made at one Node is enforced at another only once Replication
  brings it, and a record the removed member wrote in between, admitted by a Node which had not yet heard, stays valid:
  it was valid when written. The window is the Replication interval between the Domain's Trusted Nodes.
- A Trusted Node which has been compromised can notarise what it likes, within the Blocks it holds. Thresholds, which
  require more signatures than one Node can supply, and the audit trail of Notarisations, each naming its Notary, are
  the answer; so is the third check of records.md Section 2.6, which confines a compromised Node's forgeries to its own
  sub-Block.

The Notary's time, not the signing time, is what must not be backdated: it decides whether a Key or a Membership was
valid when a record was admitted, and from when a security record is in force.

## 8. Clients which act on records

bruce-db never calls application code: the store runs on devices and replicates with no application present. Application
code which must act when records arrive, the decider of an Owned Sequence (records.md Section 7), a compliance function
(Section 5), an application keeping a derived Sequence up to date, or a display refreshing, attaches to a Node as a
Client and follows changes. A Node MUST let a Client follow a Sequence, or an SC, from a Cursor, receiving each change
once and in the Node's order, which is the same feed a peer Node replicates from, and a Node SHOULD wake a waiting
Client when a change arrives rather than make it poll. On a device or a local service that is a long poll on the socket;
in the cloud it is the Lanes of the SCs the Client may read; [replication.md](replication.md) specifies the feed.

Resilience comes from the data, not from running one copy of the code. A Client which writes in response to what it
reads does so under the ordinary rules of Section 4.1, and where the write must be the only one, as in an Owned
Sequence, the Predecessor-is-head rule serialises the writers, so that several instances of the same Client may run and
the loss of any one of them loses nothing. A backend MAY use its own change stream to wake Clients, as DynamoDB Streams
feeding a function does; that is an optimisation of the same contract, and following the feed by polling MUST remain
sufficient on every backend.

## 9. Two deployments

### 9.1. The single-actor case

Where one person owns the Domain and only their own devices and applications write to it, the Perimeter protects not
against a bad actor, there being none, but against clocks, bugs and the future: records notarised correctly from the
first day need no re-signing when the Domain is later shared with a cloud, another person or an organisation. A device
which admits its own samples is a Trusted Node notarising its own Ingestions, and the checks of Section 4.1 run in the
library on the device.

### 9.2. A user's computer is one trust zone

Any process running as a user can read that user's files, so filtering between that user's applications on one computer
is a convenience, not a control. The controls are at the Domain's Perimeter, between Nodes.

```mermaid
flowchart LR
    app([Bruce's app]) -->|Ingestion: check, then notarise| mac[Bruce's Mac: Serve]
    dev([Device: its own sample]) -->|Ingestion, notarised by itself| d1[Device 1: Serve]
    jeff([Jeff's Domain, for a Foreign Member]) -->|Transfer: check, then notarise| mac
    mac <-->|Replication: verify the Notarisation| d1
    mac -->|Replication, as Shards| cloud[(Cloud: Replicate only)]
    cloud -->|reconstruct and check| mac
```

Jeff's write into Bruce's SC is an Ingestion at Bruce's Perimeter, notarised by Bruce's Node, and takes its place in
Bruce's feed; Jeff's Domain never sees it. Jeff reads the shared SC from Bruce's Perimeter, or from Bruce's Replica, as
the Read member he is, authenticated by his signature, and by the Peering's Shared Secret where it has one.

## 10. Changes from foundations.md

- Transfer is named as the third way a record arrives, distinct from Ingestion and from Replication, with its own
  checks: the Peering, the hop's authenticator, the identifier against the peer's declared Blocks, and the Author's
  Membership as copied under the Peering.
- Ingestion's checks are listed in full: form, authentication with Delegations and Foreign Members, authorisation with
  Owned Sequences and security records, Bindings, time, and encryption.
- What a Trusted Node must hold to decide is listed, Blocks and the Registry among it.
- Review is a Policy, `1-000-001-005`, bound to an SC, and the exchange with the compliance function is specified with
  the submission's Version ID as its correlation and the decision countersigned.
- Admission is one transaction, with the indexes; the answer to the Client is specified, and a resubmission is answered
  from the earlier admission by its Version ID and bytes.
- Replicas verify a Notarisation or a Shard's authenticator and copy; "Serve Node" is no longer used, only Trusted Node.
- There is no Version Time: the check of time is on the signing time, a security record is in force from its Notary's
  time and names the current head as its Predecessor, so that it may be written offline, and a submission under a
  replaced SC Key is refused with no grace period and re-encrypted by its Client.
- A submission's expiry is checked against a Retention Binding's longest life, and a submission into a deleted SC is
  refused (check 7).

## 11. Open decisions

- [ ] **The review timeout**: how long a Trusted Node waits for a compliance function, and whether it then refuses the
  submission or holds it and answers the Client "pending".
- [ ] **The clock margin**: 60 seconds is recommended (decided 30 Dec 2026), as the code allows; whether a Domain may set it by a Binding.
- [ ] **Rejected submissions**: whether a rejection is recorded anywhere but in the answer to the Client, for audit, and
  for how long a Node keeps it to answer a retry.
- [ ] **A refused Transfer**: whether the report in the Peering Security Context is required or recommended, and whether
  the peer must act on it.
- [ ] **Replication between Trusted Nodes of one Domain** of a record one has refused and another admitted: both decided
  on the state they had; whether a later Node may mark the earlier decision superseded.

[bruce-id.md]: https://github.com/bruceskingle/bruce-id/blob/main/docs/bruce-id.md
