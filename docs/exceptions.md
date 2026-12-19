# Exceptions

## 1. Introduction

### 1.1. Purpose and scope

An **Exception** is anything which cannot follow the normal flow: a record refused, records which contend for one place,
or a fault such as a Node issuing an ID twice. This document specifies what bruce-db does with each. Nothing is resolved
silently, by dropping a record: a record which was written stays until a person, or a rule that person set, decides what
becomes of it, the one rule of that kind being an SC's ConflictResolutionPolicy, which MAY settle its Observations
(records.md Section 6.4).

There are two kinds, by where they are kept:

- **A Local Exception** is a Client Node's own work refused: a pending record (records.md Section 4.5) which a Trusted
  Node would not admit. Most are expected, such as a record encrypted under an SC Key replaced while the Client Node was
  away, and the Client Node resolves them itself; the rest it shows to its user. It concerns records no other Node
  holds, so it is kept on the Client Node alone. Section 2.
- **A Domain Exception** is something in the Domain which every Node holding the records concerned can find, and on
  which every Node must agree: records which contend, an ID issued twice, a signature which does not verify, a Rule
  broken. It is kept in an SC's Domain Exceptions Sequence, replicates with it, and waits for an Admin, an Owner or the
  application to resolve it. Sections 3 to 6. An earlier version of this document called the faults among them
  Incidents, and kept them apart.

What a Domain finds in what it receives over a Peering is its own Domain Exception, which it resolves by its own
Policies, since every Domain is sovereign ([peering.md](peering.md)).

### 1.2. Conventions

MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119. Terms in capitals are defined in the [glossary](glossary.md).

## 2. Local Exceptions

### 2.1. The Local Exceptions Sequence

A Client Node keeps its Local Exceptions in a Sequence of its own, at hash key `<Domain ID>/local/<Node ID>`, in
bruce-db's Kind `local`, which Replication never sends, since it concerns records no other Node holds as valid
(records.md Section 8). Each refused record has one Local Exception, an Object whose Versions are the changes to its
state, which the Client Node alone writes, as its own Author, at the refused record's Version ID as its sort key, so
that the one is found from the other. A Local Exception holds:

- the Version ID of the pending record refused;
- the reason, as a code, with the Trusted Node's words: `SC_KEY_REPLACED`, `NO_ANSWER`, `RANGE_UNKNOWN`, `NOT_HEAD`,
  `NOT_PERMITTED` or `REVIEW_REJECTED` (Section 2.4);
- its state: `WAITING`, for something to arrive by Replication; `RETRYING`; `NEEDS_USER`; or `RESOLVED`, with how:
  `RESUBMITTED`, `REENCRYPTED`, `COPIED` or `ABANDONED`.

The refused record stays in the Client Node's store, marked refused, and the Client Node goes on showing it to its user
as not yet admitted. The records which refer to it stay pending until it is resolved, and are submitted after it, in the
order they were written (records.md Section 4.5).

### 2.2. Replication first

A Client Node which reaches a Trusted Node replicates before it submits, so that it holds what changed while it was
away: a new SC Key and its wrap, a revoked Key, a Membership changed, a security record's new head. It can then resolve,
before submitting, much of what would otherwise be refused, and each Replication which brings something a Local
Exception is waiting for wakes that Exception.

### 2.3. Re-encryption

A Trusted Node refuses a submission encrypted under an SC Key which a later SC Key of the Security Context has replaced
(protection.md Section 6.4). The Client Node holds the old SC Key, so it can decrypt what it wrote, and it receives the
new SC Key by Replication, in its SecurityContextMemberKey, once an Admin's Client has written it. It then:

1. decrypts the payload under the old key;
2. encrypts it under the new SC Key, with a new nonce;
3. composes a new submission which keeps every ID, the Predecessors and the sort key, so that the records which refer to
   it are unaffected, and which names the signing time of the one it replaces as `reencrypts`;
4. signs it with its Author's Key, and submits it.

Until the wrap arrives the Local Exception waits. Re-encryption needs the Author's Key: where that has been revoked, the
Local Exception needs the user instead.

Rarely, the first submission was admitted after all, by a Trusted Node whose answer was lost, and the re-encrypted one
is admitted by another before the first admission reaches it. Two records then hold one Version ID, which would be a
duplicate ID (Section 5) but for the declaration: a Node which holds both, and finds that the second names the first's
signing time as the one it re-encrypts, under the same Author's signature, keeps the re-encrypted record as the ID's,
holds the other as replaced, and reports no Domain Exception. The declaration needs the Author's signature, so a broken
or hostile Node cannot use it to hide a real duplicate, and it gains an Author nothing, since an Author may write any
Version it likes.

### 2.4. What is refused, and what is done

| Refused because | Code | Resolved by | What is done |
| --- | --- | --- | --- |
| encrypted under a replaced SC Key | `SC_KEY_REPLACED` | the Client Node | wait for the wrap, re-encrypt, submit (Section 2.3) |
| no answer | `NO_ANSWER` | the Client Node | submit the same bytes again (perimeters.md Section 6.2) |
| an ID in a range not yet known | `RANGE_UNKNOWN` | the Client Node | submit again once the Domain's Blocks are refreshed |
| a security record's Predecessor not the head | `NOT_HEAD` | the user, or the application | decide again against the new head |
| Write not held, a Key revoked, a Delegation ended | `NOT_PERMITTED` | the user | copy it to where they may write, or abandon it |
| a compliance function's rejection | `REVIEW_REJECTED` | the user | given its reason (perimeters.md Section 5) |

A Trusted Node which admitted bytes submitted again recognises them by its Record Index and answers with its
Notarisation. An abandoned record is kept, marked abandoned, as every record is, until the user deletes it from their
own store.

## 3. Domain Exceptions

### 3.1. Which SC handles them

Every SC's record says whether it **handles its own Exceptions** (domains.md Section 4.1). One which does has a **Domain
Exceptions Sequence**, whose ID, a Type 0 ID allocated when the SC is made, its record names. One which does not names
an **exceptions parent**; its Exceptions go to the SC which handles its exceptions parent's, and so on up to the Root
SC, which always handles its own. The exceptions parent is named when the SC is made, and is one of the SCs in scope
then; since it exists before the SC, the chain has no loop.

Naming an exceptions parent says only where the SC's Exceptions are sent: it gives the exceptions parent, and those who
see its Exceptions, no Permission on the SC, and the exceptions parent need hold none. Those who resolve an SC's
Exceptions are given the Permissions they need on that SC itself, as anyone else is, by a Membership or an Edge.

A Domain Exception about the records of an SC goes to the SC which handles that SC's. The Root SC handles its own, but
only those about its own records; the Domain's others go to the **Exceptions SC**, made at Founding (domains.md Section
6), which the Public, Directory and Nodes SCs and every Principal's own SC name as their exceptions parent, so that
nobody need be given a Permission on the Root SC to resolve them. One about a Node, a Key or the Domain itself, such as
an ID issued twice or a signature which does not verify, goes to the SC which handles the record's, the Exceptions SC
for those Founding made, whose Admins are the Owners, since it concerns the Domain's trust in that Node or Key.

### 3.2. The Exception record

A Domain Exception is bruce-db's own kind of record, the third implementation of Record beside the Object and the
Observation (records.md Section 2.2). bruce-db is the application which reads it, so it knows what each means and works
out an Exception's state itself (Section 3.3).

Its ID is a Type 9 ID (bruce-id.md Section 4.2): the Base ID of its handler's Domain Exceptions Sequence, followed by
the SHA-256 digest of what the Exception is about, its **subject**: the Exception's kind, then the subject's ID in
Canonical form, each preceded by its length in bytes, as eight bytes, most significant first, as a countersignature
frames what it covers (records.md Section 3.1). The kinds are `HEADS`, `DUPLICATE_ID`, `OBSERVATION_RECORDS`,
`KEY_REVOKED`, `NOTARISATION_INVALID`, `RULE_BROKEN`, `STORE_DAMAGED`, `KEY_STOLEN` and
`VERSION_UNDER_OBSERVATION_SEQUENCE`, as record-types.md writes them. The subject is the duplicated ID for a duplicate,
the Object ID for several heads, the Observation's ID for its differing records, and the record, Node or Key concerned
for another fault. Every Node which finds an Exception about one subject builds the same ID without coordination, and
finds the Exception from its ID alone, at hash key `<Domain ID>/exceptions/<Base ID>` and sort key the digest. Only an
Exception has a Type 9 ID: a Perimeter refuses any other record with one. A Node therefore MAY leave Exceptions out of
its Record Index, as it does Observations, and checks an Exception for a duplicate at its own place alone (records.md
Section 2.7).

Every record of one Exception has its ID, and every one is kept, at the Exception's sort key followed by its signing
Key's ID and its `signedAt`. There are two kinds:

- **A report**, written by a Node which found the Exception, as its own Author, holding: the kind and the subject; the
  **evidence**, the records concerned, each named by its Version ID, its signing Key and its `signedAt`, and carried
  whole where the store does not otherwise keep it, as the loser of a duplicate is, or under Resolve a losing
  Observation record; who is concerned, the Node, Author or Domain whose fault it appears to be; what was done
  automatically (Section 4); and the records written meanwhile which refer to the subject, since their writers may have
  meant any of the evidence.
- **A resolution**, written by an Admin of the handling SC, or an Owner for the Root SC, holding the records of the
  evidence it decides, which it **covers**, and what was decided, and why.

A Client Node which finds a Domain Exception submits its report to a Trusted Node, which admits it as any submission.
Domain Exceptions are in the clear in every SC, encrypted or not, since bruce-db acts on them: a record carried whole in
one keeps its payload as it was, encrypted where it was, and what the clear part shows is IDs, Keys, times and
decisions.

### 3.3. An Exception's state

An Exception's state is worked out from the set of its records a Node holds, never kept in one of them, so that every
Node holding the same records sees the same state, whatever order they arrived in, and no record has an owner or a
Predecessor:

- its **evidence** is every record which any of its reports names;
- a record of the evidence is **covered** by a resolution which names it, or, for several heads, by a Version of the
  Object which names it as a Predecessor (records.md Section 6.2);
- the Exception is **open** while any record of its evidence is not covered, or, for a kind whose records are found
  when it is resolved rather than named in its reports, while the Node holds one not yet dealt with (Section 6.1).

Two resolutions which cover one record with different decisions are the one true conflict: the standard tie-break
(records.md Section 6.1) chooses which counts, and what follows from a resolution, such as which record keeps an ID, is
worked out from the one which counts, never done as a separate write, so that every Node acts on the same decision. The
Admin whose resolution did not count sees that it was overruled.

A Node writes a report only of evidence which no report of the Exception it holds names: a second Node finding the same
writes nothing, and one which finds more, such as a third record claiming an ID two already claim, writes a report
naming it, so that the duplicates of A and B and of A and C are one Exception, of A, B and C. Two Nodes which find the
same evidence before either sees the other's report write two, which name the same records and change nothing. A record
found after the evidence was resolved, such as a third claimant of an ID after an Admin chose between the first two, is
evidence not covered: the Exception is open again, with that record alone unresolved, and its history with it.

### 3.4. Who resolves, and what is served meanwhile

- Records the database interprets, and every fault: an Admin of the handling SC, or an Owner for the Root SC.
- An application's Object: the application, which reads its handler's Domain Exceptions Sequence and does with it what
  it chooses, which is presumably to show the records to a person, and resolves several heads by a new Version naming
  each of them as a Predecessor.

Until an Exception is resolved, the store acts on, and gives readers, the winner of the standard tie-break, and a reader
of a disputed ID learns that it is disputed, and the Exception's ID. An application which shows a Domain to its Admins
MUST show its open Domain Exceptions prominently, as something to act on, not in a log.

## 4. Automatic actions

These are taken at once, by the Node which finds a Domain Exception, without waiting for a person, so that a fault which
can repeat does no more harm while the Admins are told:

- **Quarantine:** the records concerned are kept, and served to nobody as what they claim to be. A lookup of a
  quarantined ID answers that it is disputed, naming the Exception, never with one of the records. Records which
  contend, those claiming one ID among them, are not quarantined, but served by the standard tie-break (Section 3.4).
- **Refusal:** a record which arrives and is at fault is not admitted, and the sender is told why.

Each case of Sections 5 and 6 says which it takes. Nothing is suspended for now: whether a Node or a Key at fault should
be, refused by every Trusted Node until an Admin acts, is an open decision (Section 7).

## 5. Duplicate IDs

### 5.1. How one is found

An ID names one record for ever (records.md Section 2.1). Two different records with one ID, neither declaring that it
re-encrypts the other (Section 2.3), mean that a Node issued that ID twice, which an honest Node never does: it is a
broken Node, such as one restored with an old counter, or a hostile one. Since a Perimeter admits an ID only from the
sub-Block of the Node which issued it, the records concerned are always that one Node's.

A duplicate is found by the Record Index (records.md Section 2.7), which every Node keeps, and for an Observation at the
place its ID gives:

- **by the issuing Node itself,** before it uses an ID, so that a Node whose counter went back finds its own fault
  before anything it wrote leaves it; with a new sub-Block for each new generation of its store, this leaves a Node
  nothing to issue twice;
- **at admission,** when a submission's ID is held with different content: the submission is refused, and since it is a
  duplicate, not a mistake, it is a Domain Exception too;
- **at Replication or Transfer,** when two Trusted Nodes each admitted one of the two within the time it takes their
  records to reach each other, and the second record reaches a store holding the first; every Node holding both then
  serves the one which wins the standard tie-break (records.md Section 6.1), so that all serve the same one. Prevention
  would need every ID to be checked in one place, which would make writing depend on that one place being reachable;
  detection here is certain, and the Domain Exception tells the Owners.

A duplicate found by anyone but the issuing Node is therefore a fault which got past the Node's own checks, or the work
of a hostile Node, and the Owners are told of it by a Domain Exception of the Root SC.

### 5.2. What is done automatically

Both records are kept, and the tie-break's winner is served as the ID's record until the Exception is resolved, as on
every Node, and a reader of the ID learns that it is disputed. The Node which finds the duplicate reports it (Section
3.2), naming both, and listing the records written meanwhile which refer to the ID. Nothing is suspended (Section 4).

### 5.3. What an Admin decides

The resolution records:

- which of the records keeps the ID, or none;
- whether the content of the others is admitted again, under a new ID, written by the Admin and citing the Exception, so
  that nothing is lost;
- what is done with the records which refer to the ID;
- whether the Node goes on, with a new sub-Block, its old sub-Block never issued from again, or is retired.

## 6. Other cases

### 6.1. A Version under an Observation Sequence's ID

An Indexed ID whose Base ID is an Observation Sequence's names one of that Sequence's Observations, and nothing else
(records.md Section 2.2). A Node which holds the Base ID can allocate under it without asking anyone, so a Version with
such an ID is admitted where the Node admitting it does not yet hold the Observation Sequence's Descriptor: more likely
an application's fault than a Node's. Where its Index is an Observation's, two records claim one ID; otherwise the
Version only stands in the Sequence's ID space. An Object which reuses the Sequence's own ID, a Type 0 ID, is not this
case but a duplicate of the Descriptor (Section 5).

**How one is found.** When the Descriptor reaches a Node, its store learns the Observation Sequence and says, with one
bounded read of the Record Index, whether it holds any Version with an ID under the Sequence's ID. If it does, the Node
reports it, as `VERSION_UNDER_OBSERVATION_SEQUENCE`, to the SC which handles the Sequence's SC's Exceptions (Section
3.1). The Exception's subject is the Observation Sequence, so that every Node which finds strays under it reports one
Exception. The report need name no stray, since there may be any number of them, and they are still held where any
Node finds them: they are found when the Exception is resolved, not when it is reported, and nothing ever gathers them
all at once.

**What is done automatically.**

- **Refusal:** once a Node holds the Descriptor, a Version with an Indexed ID under the Sequence's ID is refused at
  admission, by the Perimeter and by the store. One which comes by Replication is held, since another Node admitted it
  before it held the Descriptor, and every Node holds what its peers hold.
- **The strays are kept,** not quarantined, so that the application which wrote them goes on working until it is told:
  a read which expects an Object's Version finds them, and later Versions of their Objects, whose own IDs are allocated
  elsewhere, are admitted as any are.
- **The ID space is the Observations':** a read of unknown kind gives the Observation where there is one with the ID
  (records.md Section 2.7), and Observations are stored as always.

**What is decided.** The application, or an Admin for a record the database interprets (Section 3.4), reads the
strays a page at a time, in the order of their IDs, writes each stray Object again under an ID allocated properly, with
the records which refer to it, and writes resolutions naming the strays as moved, as many as there are pages, which
are one Exception's (Section 3.3). A Node drops each stray a resolution names. The Exception is open while a Node holds
a stray which no resolution names, which the same bounded read tells, so that a stray which reaches a Node after the
resolver looked keeps it open, and is never lost.

### 6.2. To be specified

To be specified in the same way, each with its automatic actions:

- a record signed by a Key which was revoked before the record's Notary's time;
- a Notarisation which does not verify, or a chain of Notarisations which is broken, found at admission or when a Node
  merges a record's metadata (records.md Section 3.1);
- a record which would break a Rule (domains.md Section 2.5), such as leaving the Root SC with no Admin;
- damage to a store, which the file backend already records (backends.md Section 4);
- a Key suspected to be stolen, reported by its holder or found by its use.

## 7. Open decisions

- [ ] **Suspension:** whether a Node or a Key at fault is suspended automatically, refused by every Trusted Node until
      an Admin lifts it, and whether a suspended Node stops writing and says so. A household which runs more than one
      capture device would lose no readings while one was suspended.
- [ ] **A Node out of control,** writing far more than it should, such as duplicates, contention or Exceptions without
      end: a threshold past which its peers refuse it and it is told to stop, as part of the systems management,
      monitoring and control of Nodes, which is to be designed.
- [ ] **Who may resolve:** any Admin of the handling SC, or as the Domain's Bindings require, e.g. two Owners to let a
      Node at fault go on.
- [ ] **Telling people:** how an application alerts its Admins, and whether it tells the Author concerned.
- [ ] **The records' form:** the Local Exception's and the Exception's record types in record-types.md, the Local
      Exception's codes being a first list, and the kinds of Domain Exception.
- [ ] **Changing an SC's exceptions parent,** or whether it handles its own Exceptions, after it is made.
