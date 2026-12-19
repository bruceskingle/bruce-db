# Peering between Domains

## 1. Introduction

### 1.1. Purpose and scope

This document specifies how two Domains come to trust each other and exchange records: the Peering, the bilateral
agreement each Domain records for itself; how it is established, from Cards or an invitation; how the Domains
authenticate each other, by signatures against the Keys of each other's exported Principals, which replicate under the
Peering, and the Shared Secret protection a Peering may add on its hops, a pool of pre-shared key material; what a
Peering covers and in which direction; the routes records take, a direct pull or relays holding Shards; the Peering
Security Context and the messages it carries; Foreign Members, and which of its Principals a Domain lets be members
elsewhere; how records are shared across Domains, each Domain sovereign and owning its copy; and how a Peering is
suspended and ended.

It does not specify the checks a Trusted Node makes when a record arrives under a Peering, which are
[perimeters.md](perimeters.md) Section 4.2; the Wegman-Carter authentication, the Sharding and the keys of a shared
Security Context, which are for the Protection document; or the feed, Lanes and Cursors by which records are pulled,
which are [replication.md](replication.md)'s. It supersedes Sections 2.6, 11.7 and 12 of
foundations.md. The worked example is [example-chat.md](example-chat.md), whose Peering between
Alice's Domain AA and Bob's Domain BB is referred to throughout.

### 1.2. Conventions

MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119. Terms in capitals are defined in the [glossary](glossary.md).
Every identifier is a Bruce ID, as [bruce-id.md] specifies, held in one fixed-width form wherever it is stored
(bruce-id.md Section 3.3); Type 0 IDs in examples are written in the Short form. "SC" means Security Context.

## 2. What a Peering is

### 2.1. Two records, one agreement

A Peering is an agreement between two Domains to exchange a set of Security Contexts. It exists as two records, one in
each Domain's Root SC, each written by an Owner of that Domain and administered by it alone: the sender's says what it
sends and under what terms, the receiver's what it accepts and what it requires. Neither Domain writes into the other's
record, as neither has authority there. A record flows only where both agree: the sending Domain's record covers its SC
and sends in that direction, and the receiving Domain's record covers the SC and receives. Where the two records differ,
the narrower governs.

A Peering record holds:

- **the peer**: the other Domain's ID;
- **the Security Contexts covered**: the roots of what is exchanged. Every SC reachable from a named SC along Edges is
  covered too, as the graph stands from time to time, so that a Peering need not be rewritten when an SC gains a child;
- **the direction**: send, receive or both;
- **the oversight required**, on the receiving side: the SC which must hold Read, through an Edge, in every SC the
  Peering shares, so that the Domain's compliance or audit function sees what arrives (domains.md Section 4.6). A record
  arriving in an SC where that Edge is absent is refused at the Perimeter;
- **the pool**, where the hops are to carry Shared Secret protection as well as the signatures every record has (Section
  4): the pool record. A Peering which names no pool tags nothing;
- **the Sharding** across routes, n, k and t (Section 5): always present, n = k = t = 1 meaning one route and no split;
- **the routes**: where this Domain's Trusted Nodes pull from, a peer's endpoint or relays, one per Shard;
- **the status**: proposed, active, suspended or ended (Section 9), each change a new Version.

The example's two records are in example-chat.md Section 5: AA's names the chat SC and two relays; BB's names the same
SC, the same relays, and the oversight SC whose Read in the chat BB required before it would peer.

### 2.2. In force

A Peering is in force between two Domains when each holds a record naming the other with status active, and each
Domain's Trusted Nodes have pulled the other's Peering Security Context (Section 6) at least once, so that each holds
the other's Domain record with its Blocks and endpoints. Until then a Membership which names a Principal of the other
Domain is valid as a record but grants nothing: a Foreign Member's Membership is in force only while a Peering covering
the SC is (Section 7).

Several Peerings MAY exist between the same two Domains, where the terms differ: one set of SCs with Shared Secret
through relays and another by direct pull, different oversight for different SCs, or agreements made by different people
with different lifetimes, so that ending one is no judgement on the others. Each has its own records, Peering Security
Context, pool or none, routes and status. Their coverage MUST be disjoint: no SC is covered by two Peerings
with the same peer, so that every record flows under one agreement and one pool, one oversight requirement and one audit
trail apply to it. Each Foreign Membership then rests on exactly one Peering, the one covering its SC; a Principal may
hold Memberships under several, and when one Peering ends only the Memberships under it cease to be in force. Because
coverage follows Edges as the graph stands, the Perimeter enforces the rule at admission: a Peering record, or an Edge,
which would bring an SC under two Peerings with the same peer is refused (perimeters.md Section 4.1). A Domain MAY peer
with any number of Domains.

A Peering is never transitive: a record BB received from AA reaches CC only if BB has a Peering with CC which covers the
SC and BB's record sends it, and then with a third Notarisation (records.md Section 4.2).

## 3. Establishing a Peering

### 3.1. Cards

Two Domains start with Cards. A Card is what one person gives another in order to be known to them: a Principal's record
and current Keys, its DirectoryInfo for its Domain (domains.md Section 3.6), and its Domain's record with the Domain's
ID, its Blocks and its public endpoints. All of it is public in the cryptographic sense, and all of it is
self-certifying by its signatures. What no signature can certify is that the Card belongs to the human it names, which
is settled as every end-to-end system settles it: by the channel it came through, or by comparing a fingerprint of the
Principal's ID, shown as a picture drawn from it on both screens. Cards are exchanged by any means: a file by email, or
phone to phone, one showing a QR code the other scans. A QR code carries the endpoint, the ID and a one-time token, and
the phone fetches the rest, the whole Card being too large to scan comfortably.

A Card MAY be protected by a passphrase, passed independently, which also encrypts it as a Key Store's passphrase does.
Public does not mean desirable for everyone to know: the passphrase keeps the Card from uninterested third parties in
transit, a layer of its own, while the fingerprint remains the check of authenticity. Where the Peering is to add Shared
Secret, the Card is accompanied by the pool (Section 4.2), which is never public and travels only by a channel the two
trust, or as Shards over several channels.

### 3.2. Either party may start

Jeff sends his Card and Bruce adds a Membership naming Jeff's Principal; or Bruce sends an invitation, his Domain's
record and the SC on offer with a one-time token, Jeff's application answers with his Card and the token, and Bruce's
application admits on sight of a valid token. Both are the join flow a Domain already has for its own Principals, with
"make a Principal in Bruce's Domain" replaced by "send the Principal you already have". A Peering between two
organisations starts the same way, with role Principals and a written agreement outside bruce-db about terms.

### 3.3. The records which make it

Each Domain then writes, through its own Trusted Node:

1. its **Peering record** in its Root SC (Section 2.1), with Admin there, which creates its **Peering Security Context**
   (Section 6) and writes the Domain's own record into it;
2. the **Memberships** of the Foreign Members in the SCs it shares, each written with Admin in that SC, naming the
   Principal's ID and its Domain's ID (domains.md Section 3.5), each a Principal the other Domain exports to it (Section
   7.1), and the **Edge** by which its oversight SC reads them, where its Peering record requires one;
3. its **pool record** (Section 4.2), where the Peering adds Shared Secret. Nothing further is written: the public
   records of the Principals each Domain exports to the other, and of its Trusted Nodes' Principals, replicate under the
   Peering (Section 4.1).

Each Domain's Trusted Nodes then pull the other's Peering Security Context over the routes, and the Peering is in force.
Nothing in one Domain is written by the other at any step.

## 4. Authentication across a Peering

Every submission is signed by its Author and every Notarisation by its Notary, in every Domain and whatever Peering the
record crosses (records.md Sections 3.1 and 4.3): a Peering adds nothing to that and takes nothing from it, and each
Domain verifies what reaches it from the other, the records and Notarisations of the other Domain, its Principals'
writes into this Domain's SCs among them, at Transfer (perimeters.md Sections 4.1 and 4.2), by those signatures. What a
Peering decides is whether the hops between the two Domains carry Shared Secret protection as well, which it does by
naming a pool: Wegman-Carter tags from that pool of pre-shared key material, and Sharding across the routes, for two
Domains who want the hop to hold against unlimited computation or to outlast the signature scheme. The choice is the
Peering's and not the SC's: an SC under one CipherSuite MAY be shared under a Peering with Shared Secret or without.

### 4.1. Signatures and exported Principals

The other Domain's Principals are verified by their signatures, against Keys which replicate from the source. A Domain
sends each peer the **public records** of every Principal it exports to that peer (Section 7.1), and of its Trusted
Nodes' Principals, which it always exports: the Principal's record; its Keys, signing and wrapping, as they are written,
rolled and retired; its Devices; the Delegations it has granted, since its installations sign as Actor for it; and its
DirectoryInfo for its Domain, such as its name and how to reach it (domains.md Section 3.6). They are kept in the
Domain's Public SC (domains.md Section 4.9), which a peer follows as one SC, with a Lane for each of the sending
Domain's Trusted Nodes whatever the number of Principals, and of which the sending Nodes serve it only the records of
Principals exported to it, and of their own Principals. Its Memberships are not among them, since they would show where
a Chinese Wall runs. Nothing private travels, and no wrapped SC Key: a wrap for a Foreign Member is a record of the SC
it opens, written by that SC's Admins, and goes where that SC goes (protection.md Section 6.4).

The receiving Domain admits the public records at Transfer, as it does the Peering Security Context's, and keeps them
under the hash key of the Domain they belong to (records.md Section 8). A Key rolled reaches the peer by Replication as
soon as it is written, so a signature is checked against current Keys with no fetching, and no endpoint serves them to
anyone who asks. When a Principal stops being exported nothing more of it is sent, and the peer keeps what it holds. An
earlier version of this document had a Domain fetch these records, as a peer Principal's **Dossier**, by ID from an
unauthenticated endpoint, and fetch them again from time to time.

The other Domain's Notarisations are verified the same way, against the Keys of its Trusted Nodes' Principals, whose
public records always cross, and which the copy of the peer's Nodes index in the Peering Security Context names. The
guarantee rests on the signature scheme's computational assumptions, and the chain of Notarisations can be checked by
anyone holding the Notaries' public Keys, in any Domain and at any later time.

A relay is a Replica in the sense of perimeters.md Section 3: it decides nothing, verifies a Shard's signature, by the
sending Node, and its tag where there is a pool, and is trusted with durability and reach alone. The example uses two
relays run by different providers, with n = 2, k = 2 and t = 1, so that either alone holds noise; the Shard envelope is
in example-chat.md Section 6.

## 6. The Peering Security Context

Every Peering has a Security Context of its own in each Domain, created with the Peering record: the Peering's
management channel. A Domain writes into its own and the peer pulls it, and the reply goes in the peer's own, mirroring
how each Domain holds its own Peering record. It is an ordinary SC, in the Peering's coverage from the start, so its
messages are notarised, overseen by Edge, carried over the Peering's routes and under its Shared Secret where it has
one, like everything else, and its history is the Peering's audit trail. It holds:

| Message       | Written by     | Meaning                                                                           |
| ------------- | -------------- | --------------------------------------------------------------------------------- |
| Domain record | an Owner       | the Domain's record: its Blocks and endpoints, without sharing the Root SC        |
| Nodes         | an Owner       | the Trusted Nodes' Principals, whose public records the peer receives             |
| Memberships   | the Perimeter  | copies of each shared SC's Memberships as they change, for the peer's Write check |
| Seeking       | an Owner       | the Domain is obtaining a Block or Private Prefix, named (domains.md Section 2.2) |
| Held          | an Owner       | the Domain now holds it; nothing was issued from it before this                   |
| Answer        | a Trusted Node | the peer accepts an announced Block, or refuses a Private Prefix which clashes    |
| Refused       | a Trusted Node | a Transfer this Domain refused, by Version ID, with the check which failed       |
| Export        | an Owner, or the Perimeter | a Principal of this Domain allowed or forbidden to the peer (Section 7.1) |
| Pool          | an Owner       | the pool record and its consumption; a top-up arranged, or a new pool named       |
| Routes        | an Owner       | a change of routes or Sharding, effective from a named sequence number            |
| Suspended     | an Owner       | the Domain stops sending and accepting, with a reason                             |
| Ended         | an Owner       | the Peering is over; Foreign Memberships under it cease to be in force            |

Each message is a record of the Peering Security Context's own Sequences, with the payload shapes the Protection and
Replication documents fix where they concern them; this document fixes their meaning. Because the Peering Security
Context travels on a Lane of its own, a data record can overtake a Held message, and a peer meeting an ID in a range it
does not know holds the record and refreshes rather than refusing it (bruce-id.md Section 9.2).

The Block lifecycle as the two Domains see it:

```mermaid
sequenceDiagram
    participant A as AA's Owner and Trusted Node
    participant P as Peering SCs
    participant B as BB's Trusted Node
    A->>P: Seeking: Prefix Z-MXZ…
    B->>B: check against every Prefix held
    B-->>P: Answer: accepted
    A->>A: obtain it; new Version of the Domain record
    A->>P: Held: Prefix Z-MXZ…
    Note over B: records under the new Prefix admitted from here
```

## 7. Foreign Members

A member of an SC which is a Principal of another Domain is a Foreign Member (domains.md Section 3.5). Any SC MAY hold
one where the Foreign Members Policy allows it, which it does unless a Binding on the SC or one above it forbids
(domains.md Section 5). The Membership names the Principal's ID and its Domain's ID, is written with Admin in the SC
like any other, and is in force only while a Peering with that Domain covering the SC is in force, and while that Domain
exports the Principal to this one (Section 7.1). The Foreign Member is authenticated by its signature against the Keys
its public records give (Section 4.1), and by the hop's tag as well where the Peering adds Shared Secret.

### 7.1. Exporting a Principal

Whether a Principal may be a member of another Domain's SCs is its own Domain's decision, since it is that Domain's
Principal, as which of its SCs a Principal of another Domain joins is the holding Domain's. A Principal is **exported**
to a peer as the most specific of three statements of its Domain says:

1. **The Domain's default**, a Binding of the External Principals Policy (domains.md Section 5) on the Root SC: allowed
   or forbidden. With no Binding Principals are exported, so a household binds nothing; an enterprise which wants each
   export granted binds forbidden.
2. **For one peer**, a Binding of the same Policy naming the Peering: allowed, forbidden, or only those listed.
3. **For one Principal and one peer**, an **Export** record in the Peering Security Context (Section 6): an Object whose
   ID is the Compound ID of the Principal and the peer Domain, saying allowed or forbidden, written by an Owner, each
   change a new Version, so that granting and withdrawing keep their history. A Domain which exports only those listed
   writes one for each.

Deciding is therefore at most three lookups, each of records every Trusted Node holds, whatever the number of Principals
or peers.

A Domain enforces its own decision. A Client talks only to its own Domain's Trusted Nodes (domains.md Rule 6), so a
Principal's writes leave its Domain only through its Domain's Perimeter, and a peer's records reach it only from there
(Section 7.2); a Trusted Node neither sends a Principal's writes to a peer, nor serves it the peer's records, unless the
Principal is exported to that peer. The peer learns the decision from what crosses: an exported Principal's public
records (Section 4.1), and, when one stops being exported, an Export record forbidding it, which the Perimeter writes
whichever of the three statements changed. A Perimeter refuses a Membership naming a Principal of another Domain whose
public records it does not hold under a Peering, or whom an Export record forbids, and a Foreign Membership of a
Principal no longer exported ceases to be in force. Each Domain decides only what is its own: the Principal's Domain
whether it may be a member elsewhere, and the holding Domain of which of its SCs.

### 7.2. Reading and writing

A Foreign Member's Client talks only to its own Domain's Trusted Nodes, for the holding Domain's SCs as for its own
Domain's, so a Peering which gives a Foreign Member Write carries the SC both ways:

- **Reading.** The member's Domain receives the shared SC's records by Transfer under the Peering, and serves them to
  the member as the member's Memberships in the holding Domain allow, which its Trusted Nodes know from the copies the
  holding Domain's Peering Security Context carries (Section 6).
- **Writing.** The member submits to its own Domain's Trusted Node, as Jeff, a Principal of BB, writes into Bruce's SC
  in AA. BB's Node checks the submission at Ingestion as far as BB can: its form, the Author's signature, that Jeff is
  exported to AA and holds Write in the SC by the copy of its Memberships, and that its IDs lie in BB's Blocks
  (perimeters.md Section 4.1). It notarises it, answers Jeff's Client with its Notarisation, and sends the record to AA
  by Transfer, where AA's Trusted Node admits it, notarises it, and puts it in AA's feed like any Transfer
  (perimeters.md Section 4.2). The record is AA's, in AA's SC, and its hash key names AA (records.md Section 8).
- **Pending until accepted.** BB holds its copy as pending, and Jeff's Client shows the record as not yet accepted,
  until AA's Notarisation returns with the record under the Peering and the copy's metadata gains it (records.md
  Sections 3.1 and 4.4). A refusal returns as a Refused message in AA's Peering Security Context (Section 6): BB drops
  its copy and tells Jeff's Client, where the pending record becomes a Local Exception (exceptions.md Section 2),
  resolved there, by re-encrypting under AA's new SC Key for instance.

The Foreign Member never has a Principal in the holding Domain, and the holding Domain holds nothing of it but a
Membership, its public records, and what it wrote into the holding Domain's SCs. A write is accepted only when both
Domains have a Trusted Node awake: the member's own to send it, and the holding Domain's to admit it.

## 8. Sharing across Domains

### 8.1. Each Domain is sovereign

No Domain has any control over another. Two Domains may be in different legal jurisdictions, under different laws on
keeping and deleting data, or may belong to enterprises in different industries with different regimes of regulatory
compliance, and each answers to its own. A Peering is an agreement to exchange records, not a grant of authority over
the other's store.

### 8.2. A Domain owns its copy

A Domain owns the copy of every record it holds. It may not own the copyright in what the record says, but it owns the
electronic copy. The legal entity which owns a Domain may be under a legal or moral duty to keep, or to delete, what it
holds, and bruce-db carries out its Owner's wishes as fully as it can.

This acknowledges what has physically happened when records are shared: a copy has been exchanged, and nothing in one
Domain can make another act on its copy. Software written to try would not change that, since a Domain's Owner may run
whatever software it chooses, and bruce-db is open source. bruce-db therefore never pretends otherwise.

### 8.3. What sharing grants

When a Principal A of Domain AA shares records with a Principal B of Domain BB, by making B a member of an SC (Section
7), the default is that AA grants BB a perpetual licence to use the records, and permits B to read them. BB keeps its
copy as the Author wrote it, encrypted under the SC's keys if the SC is encrypted, with the Author's signature and every
Notarisation it gathered, so that B can prove who wrote it and cannot change it.

In general an Object's earlier Versions are all kept, and an application which uses them may show them. Deleting an
Object is, in the usual case, adding a Version which marks it deleted, a **tombstone**, to its Versions; it reaches BB
as any other Version does, as part of the Object's history, not as an instruction to delete.

### 8.4. Removing a member

When a Principal is removed from an SC, its Membership is given a new Version with no Permissions, which is a
Membership's tombstone (domains.md Section 4.7). That Version crosses into the member's Domain as the SC's other
security records do, and the member loses access to everything in the SC: every Trusted Node, in either Domain, checks
access against the Memberships it holds. What the member fetched before remains fetched, and BB's copy of the SC remains
BB's, under BB's own Policies; in an encrypted SC nothing written after the removal is under a key the member had
(protection.md Section 6.5).

### 8.5. Retention and deletion stay within a Domain

A Retention Policy, or any deletion, is internal to its Domain. AA and BB each delete the data they hold by their own
Policies, independently of each other, and no message about deletion crosses a Domain's boundary: not a Retention
Binding, not a request to delete, not the destruction of a key. A Domain which destroys a key reaches its own copies
with it, its backups and Replicas among them, but not another Domain's, which holds the keys it was given through its
members' wraps and keeps or destroys them by its own Policies (protection.md Section 6.6).

A record's expiry (protection.md Section 6.6) travels with it, as part of the record and not as a message, and a
receiving Domain honours it by default, deleting its copy once the expiry has passed, unless its own Policies say
otherwise, as a hold does for a duty to keep (domains.md Section 5). Deleting an SC deletes the deleting Domain's copies
only, and its deletion record stays in that Domain.

## 9. Suspension and ending

An Owner suspends a Peering by writing Suspended in its Peering Security Context and a new Version of its Peering record
with that status. Its Trusted Nodes stop sending and refuse Transfers under it; the peer's do the same on reading the
message, and a Peering is suspended if either side has suspended it. A pool exhausted (Section 4.2), a route lost or a
dispute are reasons. Resumption is a new Version with status active, from both sides. Nothing held by either Domain
changes.

Ending is Ended in the Peering Security Context and a final Version of the record. From the Notary's time of that
Version, every Membership under the Peering ceases to be in force in the ending Domain, and the peer's follow on reading
it; copies already held remain the holding Domain's own, as Section 8.2 says, and the Peering Security Contexts remain
as the audit trail.

A Peering once ended is never resumed: a new one is made, with new records. Suspension already stops everything, so
ending is kept for what is irreversible, and that is what distinguishes the two. Once a Peering is ended a Domain MAY
destroy its pool material, drop its Cursors, close its Peering Security Context to new writes, so that it stands as a
finished record, and compact the Foreign Memberships under it away. Were an ended Peering to come back, every Membership
under it would come back with it, since a Foreign Membership is in force while a Peering covering its SC is, and an
Owner who ended a Peering to cut access, then peered again with the same Domain for one SC, would find the old members
restored by accident. A new Peering with new Memberships has no such trap, and costs a few records; with Shared Secret
it needs a new pool, which resumption would need too once the old material was destroyed.

## 10. Discovery

Discovery without an exchange of Cards is a later layer, of two standard shapes: a handle under a DNS name the person
controls, such as `jeff@skingle.org`, resolved to the Domain record at a well-known path, as WebFinger does; or a
directory run by a cloud storage service. Neither removes the fingerprint check for anyone who cares, and neither is
built now.

## 11. Changes from foundations.md

- A Peering is two records, each Domain's own, and a record flows only where both agree; the record's fields are listed,
  status among them.
- Signatures against the Keys of each Domain's exported Principals, which replicate under the Peering, authenticate
  everything, always; an earlier version fetched them as Dossiers by ID from an endpoint; a Peering says whether Shared
  Secret, a pool with tags and Sharding, is added on its hops. Foundations' two alternative methods are gone.
- Routes are specified: a direct pull or relays, relays being Replicate-only Replicas holding records or Shards; the
  example's two relays with n = 2, k = 2, t = 1.
- The Peering Security Context is specified with its messages, Block announcements and answers, Membership copies,
  refused Transfers, pool and route changes, suspension and ending.
- Suspension and ending are specified; a Foreign Membership is in force only while its Peering is.
- A Foreign Member reads and writes the holding Domain's SCs through its own Domain's Trusted Nodes, never the holding
  Domain's: its Domain ingests and notarises its writes and sends them by Transfer, holding them pending until the
  holding Domain's Notarisation returns, and its Domain decides, by default and per peer by Binding and per Principal by
  Export record, whether it may be a Foreign Member at all.
- Sharing across Domains is set out as a general model: each Domain is sovereign and owns its copy; sharing grants a
  perpetual licence; a removal is a Membership's tombstone which crosses the boundary; retention and deletion never do.
- Foundations' 12.7, Jeff as a Principal of Bruce's Domain for Smart Home 0.6.0, is not carried over: Jeff is a Foreign
  Member under a Peering from the start.

## 12. Open decisions

- [ ] **Retention as a term of a Peering**, for later: Domains negotiating retention and destruction, such as a Domain
      of origin making "delete means you will physically delete" a condition of sharing, which the receiving Domain
      accepts or refuses.
- [ ] **Direct pull between Domains behind home routers**: a rendezvous service, a tunnel, or relays only.
- [ ] **The pool's top-up**: by meeting again, by Shards over several channels, or by a key agreement under the
  signature scheme while it stands; the Protection document's.
- [ ] **Whether a Domain Replica holds the Domain's copies of other Domains' records**, which the holding Domain owns
  but did not write.
- [ ] **Field names and envelopes** of the Peering record, the pool record and the Peering Security Context's messages,
  drafted in example-chat.md.
- [ ] **Whether a Peering may cover a Security Context under a Policy of Review**, with the receiving Domain's own
  compliance function reviewing each Transfer, or whether review belongs to the Domain of origin only.

[bruce-id.md]: https://github.com/bruceskingle/bruce-id/blob/main/docs/bruce-id.md
