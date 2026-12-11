# Peering between Domains

## 1. Introduction

### 1.1. Purpose and scope

This document specifies how two Domains come to trust each other and exchange records: the Peering, the bilateral
agreement each Domain records for itself; how it is established, from Cards or an invitation; how the Domains
authenticate each other, by signatures against Dossiers, and the Shared Secret protection a Peering may add on its hops,
a pool of pre-shared key material; what a Peering covers and in which direction; the routes records take, a direct pull
or relays holding Shards; the
Peering Security Context and the messages it carries; Foreign Members; what a Domain owns of the copies it receives; and
how a Peering is suspended and ended.

It does not specify the checks a Trusted Node makes when a record arrives under a Peering, which are
[perimeters.md](perimeters.md) Section 4.2; the Wegman-Carter authentication, the Sharding and the keys of a shared
Security Context, which are for the Protection document; or the feed, Lanes and Cursors by which records are pulled,
which are [replication.md](replication.md)'s. It supersedes Sections 2.6, 11.7 and 12 of
[foundations.md](foundations.md). The worked example is [example-chat.md](example-chat.md), whose Peering between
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
and current Keys, its self-issued display name, and its Domain's record with the Domain's ID, its Blocks and its public
endpoints. All of it is public in the cryptographic sense, and all of it is self-certifying by its signatures. What no
signature can certify is that the Card belongs to the human it names, which is settled as every
end-to-end system settles it: by the channel it came through, or by comparing a fingerprint of the Principal's ID, shown
as a picture drawn from it on both screens. Cards are exchanged by any means: a file by email, or phone to phone, one
showing a QR code the other scans. A QR code carries the endpoint, the ID and a one-time token, and the phone fetches
the rest, the whole Card being too large to scan comfortably.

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
   Principal's ID and its Domain's ID (domains.md Section 3.5), and the **Edge** by which its oversight SC reads them,
   where its Peering record requires one;
3. its **pool record** (Section 4.2), where the Peering adds Shared Secret. Nothing further is written: the first
   Membership naming a Principal of the other Domain tells the Trusted Nodes to fetch and follow that Principal's
   Dossier (Section 4.1), and the Domain's Nodes index gains the peer's Trusted Nodes' Principals to follow likewise.

Each Domain's Trusted Nodes then pull the other's Peering Security Context over the routes, and the Peering is in force.
Nothing in one Domain is written by the other at any step.

## 4. Authentication across a Peering

Every submission is signed by its Author and every Notarisation by its Notary, in every Domain and whatever Peering the
record crosses (records.md Sections 3.1 and 4.3): a Peering adds nothing to that and takes nothing from it, and each
Domain verifies what reaches it from the other, the Foreign Members' submissions at Ingestion and the records and
Notarisations of the other Domain at Transfer (perimeters.md Sections 4.1 and 4.2), by those signatures. What a Peering
decides is whether the hops between the two Domains carry Shared Secret protection as well, which it does by naming a
pool: Wegman-Carter tags from that pool of pre-shared key material, and Sharding across the routes, for two Domains who
want the hop to hold against
unlimited computation or to outlast the signature scheme. The choice is the Peering's and not the SC's: an SC under one
CipherSuite MAY be shared under a Peering with Shared Secret or without.

### 4.1. Signatures and Dossiers

The other Domain's Principals are verified by their signatures, against Keys which the Domain keeps
current from the source. A **Dossier** is everything another Domain needs to verify a Principal over time: its record,
its Keys as they are rolled and retired, and the Delegations it has granted, since its installations sign as Actor for
it. It is the public part of the Principal's SC (domains.md Section 3.3). Without a Dossier a Domain could check a
signature only against the Keys in the Card, which go stale the first time a Key is rolled.

A Principal's own Domain serves its Dossier by ID to whoever already holds the ID, at the endpoints its Domain record
lists, with no further authentication, since all of it is public and an ID is unguessable within its Block. The endpoint
MUST NOT list Principals, MUST answer an unknown ID exactly as it answers one it may not serve, and SHOULD throttle a
source which asks for many. A Dossier is a handful of records, so it follows no Lane: a Domain's Trusted Nodes re-fetch
the Dossiers of the Foreign Principals they follow (domains.md Section 6) periodically, and at once when a signature
names a Key they do not hold or fails against those they do.

The other Domain's Notarisations are verified the same way, against the Keys of the Principals of its Trusted Nodes,
whose Dossiers are followed from the copy of the peer's Nodes index in the Peering Security Context. The guarantee rests
on the signature scheme's computational assumptions, and the chain of Notarisations can be checked by anyone holding the
Notaries' public Keys, in any Domain and at any later time.

### 4.2. Shared Secret on the hops

Where the Peering adds Shared Secret, the two Domains hold a **pool** of pre-shared key material, exchanged when the
people met or by
Shards over several channels, which their Trusted Nodes consume and never reuse. Each record crossing a hop between the
Domains carries a Wegman-Carter tag which names the pool it was made from, by ID, and the offset of the material used,
so that a tag can be verified after the Peering has moved to a new pool, and the receiver verifies the tag against the
same material; the mechanism and its parameters are the Protection document's. The
guarantee holds against unlimited computation, because it rests on no computational assumption, and it is pairwise: only
the two parties to the hop can verify a tag, so the tag is verified at the Perimeter and not kept, and the Notary's
signature remains what anyone else checks (records.md Section 4.3).

Each Domain's pool record, in its Root SC and copied into its Peering Security Context, names the pool by ID and states
its size, the offset consumed so far and the material's provenance, never the material itself, which is kept by the
Trusted Nodes as the Protection document specifies. A sender MUST persist the offset it is about to use before it sends
a tag, so that a crash cannot reuse material. When the material is half consumed the Domain SHOULD announce it in the
Peering Security Context, so that a top-up is arranged before the pool is exhausted; a Peering whose pool is exhausted
is suspended until it is.

A Foreign Member's submission at Ingestion is authenticated by its own signature in every case. Where the Peering adds
Shared Secret and the submission travels as a record of the Foreign Member's own Domain, the hop's tag authenticates
the carriage as well, and the Foreign Member's Domain vouches in its Notarisation for which Principal wrote it, as it
vouches for everything it sends.

## 5. Routes

The records of the covered SCs travel from the sending Domain's Trusted Nodes to the receiving Domain's as the feed of
the Peering's Lane: each sending Node writes the records it admits into the covered SCs to a feed for the Peering, and
the receiving Node pulls from a Cursor, as it pulls from any peer (replication.md). What travels is the record
as stored, value and metadata together, so that the receiver holds exactly what the sender held and the Notarisations
are complete. The routes say where the receiver pulls from:

- **A direct pull** from an endpoint of the sending Domain, which the Domain record lists. Two individuals sharing a
  chat would prefer it: one route, a Sharding of 1, 1 and 1, and a tag on each record only if a pool is named. It needs
  the sending Domain to be reachable, which a Domain behind a home router is not without a port opened, a tunnel, or a
  rendezvous; how two such Domains find and reach each other is an open decision (Section 12), and until it is settled
  they use relays.
- **Relays**: Replicas, with Replicate on the Peering's feed and nothing else, run by anyone, a cloud provider or one of
  the two Domains. With one relay it holds the records as stored, protected by the SC's encryption if any; with several,
  the sending Node splits each record into Shards with fresh randomness, writes one Shard to each relay, and the
  receiver reconstructs from any k of them, so that a relay holding fewer than t Shards learns nothing, whatever the
  cipher's fate. Each relay serves its Shards by Cursor to whoever authenticates under the Peering, and nothing else.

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
| Nodes         | an Owner       | the Trusted Nodes' Principals, whose Dossiers the peer follows                    |
| Memberships   | the Perimeter  | copies of each shared SC's Memberships as they change, for the peer's Write check |
| Seeking       | an Owner       | the Domain is obtaining a Block or Private Prefix, named (domains.md Section 2.2) |
| Held          | an Owner       | the Domain now holds it; nothing was issued from it before this                   |
| Answer        | a Trusted Node | the peer accepts an announced Block, or refuses a Private Prefix which clashes    |
| Refused       | a Trusted Node | a Transfer this Domain refused, by Absolute ID, with the check which failed       |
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
like any other, and is in force only while a Peering with that Domain covering the SC is in force. The Foreign Member
is authenticated by its signature against its Dossier (Section 4.1), and by the hop's tag as well where the Peering adds
Shared Secret.

A Foreign Member with Read pulls the SC from the holding Domain's Perimeter, or from a Replica of it, as the member it
is, and its Domain receives the SC's records by Transfer where the Peering sends them. A Foreign Member with Write
submits to the holding Domain's Trusted Node, and its write is an Ingestion at that Domain's Perimeter, notarised by
that Domain's Node and taking its place in that Domain's feed (perimeters.md Section 4.1); where the Peering adds Shared
Secret the submission travels as a record of its own Domain, carried by the hop, and the holding Domain admits it from
there. The
Foreign Member never has a Principal in the holding Domain, and the holding Domain never holds anything of it but a
Membership and copies of its public records.

## 8. Copies across Domains

A record Bruce shares with Jeff is held in both Domains. Jeff's Domain keeps its copy as its Author wrote it, under the
hash key of its Domain of origin (records.md Section 8), encrypted under Bruce's SC's keys if that SC is encrypted, with
the Author's signature and every Notarisation it gathered, so that Jeff can prove who wrote it and cannot change it. The
copy is Jeff's Domain's own, as every record it has admitted is: Jeff's retention rules apply to Jeff's copy as Bruce's
apply to his, and Jeff's oversight reads it. A recall, or a request to delete, is a Proposal to the other Domain
(records.md Section 7), which it may honour or not; the system never enforces one Domain's wishes on another's store.
What a Foreign Member fetched before it was removed remains fetched (domains.md Section 4.7).

The keys by which a Foreign Member reads an encrypted SC reach it as they reach any member, through a
SecurityContextMemberKey; how that record reaches it across the Peering, and how a removal is followed by a new key,
are the Protection document's.

## 9. Suspension and ending

An Owner suspends a Peering by writing Suspended in its Peering Security Context and a new Version of its Peering record
with that status. Its Trusted Nodes stop sending and refuse Transfers under it; the peer's do the same on reading the
message, and a Peering is suspended if either side has suspended it. A pool exhausted (Section 4.2), a route lost or a
dispute are reasons. Resumption is a new Version with status active, from both sides. Nothing held by either Domain
changes.

Ending is Ended in the Peering Security Context and a final Version of the record. From the Notary's time of that
Version, every Membership under the Peering ceases to be in force in the ending Domain, and the peer's follow on reading
it; copies already held remain the holding Domain's own, as Section 8 says, and the Peering Security Contexts remain as
the audit trail.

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
- Signatures against Dossiers authenticate everything, always; a Peering says whether Shared Secret, a pool with tags
  and Sharding, is added on its hops. Foundations' two alternative methods are gone.
- Routes are specified: a direct pull or relays, relays being Replicate-only Replicas holding records or Shards; the
  example's two relays with n = 2, k = 2, t = 1.
- The Peering Security Context is specified with its messages, Block announcements and answers, Membership copies,
  refused Transfers, pool and route changes, suspension and ending.
- Suspension and ending are specified; a Foreign Membership is in force only while its Peering is.
- Foundations' 12.7, Jeff as a Principal of Bruce's Domain for Smart Home 0.6.0, is not carried over: Jeff is a Foreign
  Member under a Peering from the start.

## 12. Open decisions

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
