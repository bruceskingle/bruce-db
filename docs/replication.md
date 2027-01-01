# Replication: the feed, Cursors, Lanes and Full Copies

## 1. Introduction

### 1.1. Purpose and scope

This document specifies how records move between the Nodes of one Domain once they have been admitted: the Journal a
Node keeps of what it stores, the feed it serves from it, the Cursor by which a reader asks for what follows, the Lanes
by which a store with several writers keeps that feed exact, the Full Copy by which a reader with no Cursor starts, and
how a Node which cannot keep everything relies on one which can. It is written from the smallest case to the largest,
because Replication is the part of the system which is hardest to see and easiest to get wrong.

It does not specify what a Node checks before it stores a replicated record, which is [perimeters.md](perimeters.md)
Section 4.3; how a record crosses to another Domain, which is [peering.md](peering.md), whose routes and relays use the
feed specified here; or how a store keeps its records on disk or in DynamoDB, which is [backends.md](backends.md). It
supersedes Sections 10.3 and 11 and Appendix A.3 of foundations.md, and the sections of
[design.md](design.md) on Replication and on the journal's change feed.

### 1.2. Conventions

MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119. Terms in capitals are defined in the [glossary](glossary.md).
"SC" means Security Context. A Node is named by its Principal's ID, which is also the ID of its Lane in a store with
several writers; "NodeID" below means that ID.

## 2. Principles

Seven properties hold throughout, each for a reason given where it bites:

1. **Pull, never push.** A Node receives records by asking a peer for what follows its Cursor. Nothing is sent to a Node
   which did not ask, so a Node which is asleep, offline or behind a home router loses nothing and holds up nobody. A
   reader MAY ask a Node to hold its pull until there is something new (Section 3.6), which is still a pull: the Node
   answers a request, and sends nothing unasked. A notification that something has changed MAY be pushed, as a hint to
   pull sooner, never as the data. The one exception is a cloud store, which cannot ask: the Domain's Nodes write to it
   through its API, each as a writer of its own Lanes (Section 7.1).
2. **The server keeps no state about its readers.** Every request carries all that is needed to answer it, its Cursor;
   a Node never remembers who pulls from it, how far they have got, nor waits for them, for example to compact only
   what every reader has read. That works for a handful of Nodes and ties them together; this does not.
3. **Storing is idempotent.** A Version has one Version ID, and a Node which is given a Version it holds changes
   nothing and journals nothing, unless the copy carries Notarisations the Node lacks, which it adds (records.md Section
   3.1); a merge is a union, so it too is idempotent. Order and repetition therefore do not matter, every Node which
   receives the same Versions holds the same Versions, and an Object's heads, and which of them is current, are
   decided from the graph of Predecessors alike on every Node (records.md Section 6).
4. **Nothing reads in proportion to the size of the store**, except a Full Copy, which reads it once, a page at a time.
   Catching up reads what is new; a reader too far behind is told so, never served by a scan.
5. **One feed for peers and Clients.** A Client following changes, a decider or a display (perimeters.md Section 8),
   reads the same feed a peer Node replicates from, with the same Cursor.
6. **The same contract on every backend.** A file store and a store in DynamoDB serve the same feed by the same rules,
   so that a Node replicates with either without knowing which it is.
7. **Nodes reach each other directly, on a protected network.** This is a prerequisite of replication, which bruce-db
   assumes and does not provide (Bruce, 31 Dec 2026): two Nodes replicate only where each can open a connection to the
   other at its real address, with no address translation between them, and where the network between them is protected,
   a household's own network or a VPN joining two sites' networks, such as an IPsec tunnel. bruce-db does not traverse
   NAT, relay through a third party, or encrypt the transport: its requests are signed, which proves who asks (Section
   3.5), and that is all. A Node is reached at the address in its Node record, and an application adding a Node gives
   the address at which the Node joining reaches it. Replicating over the open internet, through NAT and with the
   transport protected by bruce-db, is a separate topic (Section 10).

## 3. One writer: the Journal and its feed

### 3.1. The Journal

A Node with a store of its own, a capture device, an application's store on a computer, is the only writer of that
store. It gives every record it stores, whether admitted there or received from a peer, the next number in its
**Journal**: 1, 2, 3, with no gap, in the order in which the records become visible to a reader. Because there is one
writer, no number is given twice or out of order, and no clock is involved. A record already held is not given a number
again (Section 2, property 3), which is also why a record cannot loop: one which comes back to a Node stops there.

The numbers belong to a **generation** of the store, recorded in the Node's record in the Domain's Nodes index
(domains.md Section 6) and changed when the store is restored from a backup or rebuilt, since a restored store's
numbers would otherwise be given again to different records. Version IDs are not made from them: a Node counts its
Indexes under a mark of their own (backends.md Section 4.7).

### 3.2. The feed and the Cursor

A Node serves its Journal as its **feed**: asked for the changes after a number, it answers with the records it stored
after that number, in Journal order, up to a page's limit, each with its number. A **Cursor** is what a reader keeps
for each Node it pulls from: the Node, the generation and the last number received. A reader asks with its Cursor and
advances it to the last number of the answer; nothing can be missed, since the number after the Cursor cannot appear
after a later one has been seen.

```mermaid
sequenceDiagram
    participant D as Device (writer)
    participant A as App (reader)
    A->>D: changes after generation 1, number 1042?
    D-->>A: 1043, 1044, 1045 (in order)
    Note over A: Cursor = (device, 1, 1045)
    A->>D: changes after 1045?
    D-->>A: nothing yet
```

A Node MUST answer every page with its generation. A reader whose Cursor names another generation starts again from 0,
or makes a Full Copy (Section 5) when the Node no longer holds its Journal from the start; it never waits for the
numbers to pass its old Cursor.

### 3.3. What a reader is served

The feed carries every SC the Node holds, but a Node MUST serve a reader only the records of SCs on which the reader's
Principal holds Read, Replicate or Serve, checked against the Memberships the Node holds at the time of the request. A
record left out still advances the reader's Cursor, so that a reader which may see little is still served in order with
one Cursor. Leaving out is per page and needs no state.

A Node SHOULD also leave out what came from the reader, or was admitted by it: each Journal entry records the peer it
was received from and the Node through which it entered the Domain, and a record is not sent back along either, as
routing protocols' split horizon does, so that it does not make the one wasted trip back.

### 3.4. Order, and records which arrive before what they depend on

The feed's order is the Journal's, not the order of admission across the Domain, and a record can arrive before a
record it depends on: a data record before the Membership which let its Author write, or a record bearing an ID from a
sub-Block whose grant has not yet arrived (domains.md Section 2.2). A receiving Node which cannot yet verify a record
because a record it depends on is missing MUST NOT store it as valid and MUST NOT refuse it as invalid: it holds it
aside, advances its Cursor, and checks it again when its next pulls bring what was missing. A record held aside for
longer than a Node's limit, _recommended_ a day, is reported, not dropped, so that the gap is visible. A record signed
with Keys the Node holds which does not verify against them is not waiting for anything: it is reported, as
`NOTARISATION_INVALID`, and neither stored nor held aside. Security records
travel in the same feed as data from a single-writer Node, so in a household the wait is short; across Lanes it is the
case Section 4 makes common.

### 3.5. Over HTTP

A Node serves its feed at `GET /bruce-db/v1/<Domain ID>/changes?generation=<g>&after=<n>&limit=<l>&wait=<s>`, answering
a page as JSON, or that the Cursor is too far behind, or `503` with `Retry-After` to come back later (Section 3.6),
`wait` being how many seconds the reader asks the Node to hold the request when it has nothing new, none if it is left
out; and a reader proves which Principal it is by signing each request: the header `Authorization: BruceDB key="<Key
ID>", time="<signing time>", signature="<Base64>"` carries its Key's signature over the method, the target as sent and
the time. The Node verifies it against the Keys it holds, a current signing Key of a Principal the Domain knows, and
refuses one signed further from its own time, before or after, than the margin its Notary allows a signing time, 60
seconds (perimeters.md Section 4.1, check 5), so that it keeps nothing about its readers (Section 2, principle 2) and a
request copied off the network is soon worthless; within the margin a copy is answered with what its copier has already
seen. The signature authenticates and does not hide: an encrypted SC's payloads stay encrypted, an unencrypted SC's
travel as they are, which on a household's own network is the case today. A page is at most 1,024 records, 256 unless
the reader asks otherwise, and is never cut within a batch. The Node holds to that largest page itself, however it is
asked, over HTTP or by a host's own transport, so that it protects itself whatever its readers do (Section 10, a Node's
load).

A request which changes something, such as joining's (domains.md Section 2.7), is a POST with a body, and its
signature covers the SHA-256 of its body too, on a line of its own after the time, so that the body cannot be changed on
the way either; a GET has no body, and its signature is as it was.

bruce-db gives the request, its signing and checking, and the answer independent of any HTTP library
(`bruce_db::transport`, `Node::handle`), so that a device's firmware serves them with its own HTTP server; on a computer
the `http` feature serves and fetches them.

### 3.6. Holding a request until there is something new

How soon a record reaches a reader is the reader's choice, made by its application, which knows what its people are
doing; bruce-db does not guess it from the traffic. A reader's **pace** is two durations:

- **`wait`**: how long it asks the Node to hold a pull when it has nothing new, a long poll, at most 30 seconds. A chat,
  whose people watch both windows, waits 25 seconds; a store of readings, which nobody watches arrive, waits none, and
  polls.
- **`interval`**: the shortest time between the starts of two pulls, so that records which arrive one at a time are
  taken together. The chat's is none; a store of readings might take 30 or 60 seconds.

A pull which brings a page cut at its limit is followed at once, whatever the pace, so that a stream of many records a
second crosses in full pages, at no cost for each record; when records flow, a held pull finds them at once and is
answered at once, so holding costs nothing then, and when nothing flows the pull waits, and is answered within a round
trip of the next record being stored. A held pull is woken by the Node's store when its Journal grows, and goes on
waiting if what arrived is nothing it may be served (Section 3.3), whose numbers still move it on as they move a Cursor.

A Node decides, within its own limits, whether to hold a pull at all, as a server decides how many connections it
keeps open. It holds at most so many at once, sixteen on a computer by default, and none on a device whose HTTP server
answers one request at a time, where one held would hold up every other; a pull it does not hold it answers at once,
as a poll. To make room for another, it answers the pull it has held longest "come back later", with when: over HTTP
`503` with `Retry-After`, in seconds, _recommended_ five. Answering it, rather than closing its connection, keeps the
answer honest, nothing new yet, with the reader's Cursor where it was; and saying when stops the reader coming straight
back and pushing out another, so that the Node does not cycle through its readers. A Node with more requests under way
than it takes, 32 on a computer, answers a new one the same way before it starts, and a Node which is closing answers
every pull it holds so. A reader MUST stay away as long as `Retry-After` says, ahead of its own pace, and SHOULD go to
another Node which holds the same data meanwhile (Section 10, a Node's load). A Node counts only the requests it is
holding or answering now, which it knows anyway, and nothing about who sent them (Section 2, principle 2).

A reader which asked to wait and was answered at once with nothing was not held, as by a device which holds none, and
waits at least a couple of seconds before it asks again, so that it does not poll as fast as the network allows; after
a failure it waits at least five. In the code, `Pace` gives these rules, `Node::changes_held` holds a pull,
`Node::hold_at_most` sets how many, and `Node::close` answers them all when the host stops.

### 3.7. A household

Bruce's two capture devices and his application each pull from the others. A record from device 1 reaches the
application and, from the application, device 2; it does not come back. Each Node keeps one Cursor for each Node it
pulls from, and each serves its feed without knowing who reads it.

```mermaid
flowchart LR
    d1[Device 1] <-->|changes after Cursor| d2[Device 2]
    d1 <-->|changes after Cursor| app[Bruce's app]
    d2 <-->|changes after Cursor| app
```

Who pulls from whom, and who fetches each outside source, are the application's choice, not bruce-db's. A household
SHOULD let every Node sample a local source, so that any one keeps going alone, and SHOULD let one Node fetch each
internet source, to spare its rate limits, the others receiving its records by Replication. A Node which acts for its
Domain while its user's computer sleeps, polling the internet sources, is a capture device, not the application.

## 4. Several writers: Lanes

### 4.1. Why one number is not enough

A store in DynamoDB has no single writer. Bruce's Mac and an organisation's edge servers put records into one table,
and no counter orders them all without a conditional write on every record, which costs and fails under load, or a
sequencer, which is a process with state and breaks Section 2's second property. Nor will a time do: clocks differ, and
a write can become visible just after a reader has read past its time.

### 4.2. A Lane for each SC and writer

A **Lane** is the Journal of one writer's records in one SC: each writer keeps, for each SC it writes to, a counter of
its own, and the feed of a store with several writers is one Lane for each pair of SC and NodeID, partitioned by that
pair and sorted by the counter. A reader keeps a Cursor for each Lane it follows and follows only the Lanes of SCs it
may read, so that its cost follows what it may see, not the size of the store.

**A writer is a Node, never a person.** Every record enters a store through a Trusted Node, which checked it and, unless
it is itself the Author, notarised it (perimeters.md Section 4), and the Lane is that Node's. A chat room with a
thousand members whose messages enter through three edge servers has three Lanes, not a thousand; each record still
names its Author, which is what the standard tie-break and the audit trail use, and its metadata names the Node through
which it came, which is its Lane (records.md Section 3.1).

```mermaid
flowchart TD
    subgraph lanes[Lanes in a cloud store: one per SC and writer]
        l1["(data, Bruce's Mac): 1 2 3 4 5 ..."]
        l2["(data, Jeff's Mac): 1 2 3 ..."]
        l3["(root, Bruce's Mac): 1 2 ..."]
    end
    j([Jeff: Read in data]) -->|Cursors: data/Bruce's Mac 5, data/Jeff's Mac 3| l1
    j --> l2
    n([A new device: Replicate on root]) -->|also follows root| l3
```

### 4.3. Four requirements

Four requirements make a Lane safe on a store whose writes become visible a moment after they land, with no promise
how long, as DynamoDB's do:

1. **Numbers in a Lane MUST be dense**: 1, 2, 3, with no gaps. A reader could be shown 90 before 89; with dense numbers
   it sees the gap, stops at 88 and tries again later, where without them it would advance to 90 and lose 89 for ever.
2. **A Lane entry MUST be written in the same transaction as its record**, as an entry of its own beside the record,
   not as an index over it, so that an entry can have a lifetime of its own and no update leaves a hole. On DynamoDB
   the transaction costs about four times a plain put, under a dollar for all of Smart Home's records, and spares the
   reader any reconciliation.
3. **Each SC MUST have a summary**, holding each writer's latest number, so that a reader asks one question to learn
   which Lanes have moved and reads only those. Each writer updates only its own entry, at most about once a second,
   outside the record's transaction, coalescing the writes between; a reader MUST tolerate an entry which lags by that
   much. A writer which restarts does not trust its summary entry: it reads each of its Lanes' highest number, one
   small read each. The summary's shape is the backend's: on DynamoDB a partition with one item per writer, on
   Firestore one document per SC with a field per writer, since Firestore charges for each document read
   (backends.md Appendix A.2).
4. **Lane entries expire, and the expiry is logical.** An entry expires after a period, _recommended_ ninety days, so
   that the feed does not grow without limit. A reader MUST treat an entry as gone at its expiry, whatever the backend
   has yet deleted, and a writer MUST give each entry an expiry no earlier than the one before, so that the live part of
   a Lane is always a gapless suffix. A reader whose Cursor is below the oldest live number makes a Full Copy; a gap
   above its Cursor is a write in flight, and it waits.

How a backend keeps Lanes and summaries is backends.md Section 6. A single-writer Node's Journal is the degenerate case,
one writer and every SC in one numbering, and needs none of the four.

### 4.4. The cost of writers

A reader carries a Cursor for each Lane of each SC it follows, the number of SCs it may read multiplied by the number
of Nodes writing to each, and each pull reads each followed SC's summary and then the Lanes which moved. The number of
Nodes writing to an SC is therefore a cost of a Domain's server layout, which its operator SHOULD keep small, by writing
through few Nodes or by giving each a share of the SCs. An SC written to by thousands of Nodes is outside this design;
Appendix A.1 gives the sums and the direction it would take.

## 5. A Full Copy

### 5.1. When

A reader with no Cursor, a new Node, or one told that it is too far behind (Section 6.2), does not replay the feed
from the beginning, which would be every Version ever written and more than a Node keeps. It makes a **Full Copy**: a
walk of the current state of what it may see, followed by catching up from where the walk began.

### 5.2. How

1. **Watermarks.** The copy starts at the copying Node's **watermark**, the number up to which its feed has been
   given: for a single-writer Node, the last number its Journal has given when the copy begins, since its store's
   reads cover the Journal not yet compacted as well as the Sequences' files (backends.md Section 4); for a store with
   Lanes, each Lane's number from the summaries of the SCs the reader may read.
2. **What to walk.** The copying Node walks on the reader's behalf: as a Trusted Node it reads every index, so it finds
   the SCs from the Domain's SCs and keeps those on which the reader holds Read, Replicate or Serve (Section 3.3), and
   each SC's Sequences from the indexes which live in it and its index of Sequences (domains.md Section 6), never by
   listing a store. The Public SC is walked first, as it holds the Keys which verify the rest; in it, each Principal's
   public records, by the Domain's Principals and Foreign Principals. A Principal's own SC names the Principal, so
   that its reverse entries and ID marks are found from the SC (domains.md Section 3.3). Each index is read a page at
   a time from where the walk has got to, never from its start, so that a page costs about what it serves. A page also
   reads at most 4,096 index entries and records, served or not, and so many queries, and ends where it is when it
   has, perhaps with no records, so that a reader served little, one with few SCs or a stranger, cannot make the Node
   read its whole store in one request; the token takes the next page on from there.
3. **The walk.** The reader is given each Sequence's records a page at a time in sort key order, and stores them as it
   would replicated records, checking each (perimeters.md Section 4.3), holding aside what it cannot yet verify (Section
   3.4). Each Version comes with the IDs of the Versions of its Object which the copying Node dropped as superseded by
   it (records.md Section 6.2), so that a reader which holds one of them, and never saw the Versions between, knows it
   is superseded and not a second head; the feed gives them with each Version too. A Sequence is to be walked a Volume
   at a time, newest Volume first, so that a Node which keeps only recent Volumes stops after them; the walk does not do
   that yet.
4. **Catching up.** The reader then sets its Cursor to the watermark and follows the feed from it, which brings what
   changed during the walk, including a record moved into a part of a file the walk had passed.

The copy's progress is a **token** the copying Node gives with each page and the reader passes back unread: the store's
generation, the watermark and where the walk has got to: the SC, the part of its walk, the index entry which led to
the Sequence, if one did, and the hash key and sort key of the last record read,
so that the copying Node keeps no state about the copy, and a walk resumed after an SC or Sequence was added goes on
from where it was. If the copying Node's generation has changed, or it no longer holds its Journal back to the
watermark, because the copy outlasted what it keeps, it answers that the copy has expired. The reader keeps what it has,
which storing again changes nothing, and starts again from a new watermark, giving up after three tries; a store kept in
Volumes (backends.md Section 4.4) is to restart only the Volumes which changed.

Over HTTP a page of a copy is `GET /bruce-db/v1/<Domain ID>/copy?limit=<l>&token=<token>`, signed as a request for the
feed is (Section 3.5), the token, Base64 of its JSON, absent for the first page; `Node::copy_page` answers it, and
`Node::copy` and `Node::replicate`, which copies when a Node has no Cursor of a peer or is told it is too far behind and
then pulls, take it. A Node joining a Domain is first given the Founding's records, the trust from which the rest is
checked, and begins its copy once the Owner's approval is done (domains.md Section 2.7).

```mermaid
sequenceDiagram
    participant N as New Node
    participant C as Copying Node
    N->>C: first page of a copy
    Note over C: watermark: generation 3, number 18,204
    C-->>N: records, each with what it superseded, and a token
    loop each SC the reader may read, each of its Sequences
        N->>C: next page (token)
        C-->>N: records, next token
    end
    C-->>N: last page: no token
    Note over N: Cursor = (copying Node, 3, 18,204)
    N->>C: changes after 18,204?
    C-->>N: what changed during the copy
```

From a Shard Group (protection.md Section 8.4) the same walk reads k of its Replicas and reconstructs each record.

## 6. Catching up, and too far behind

### 6.1. Catching up

A Node keeps the part of its Journal which peers are still likely to ask for, as backends.md Section 4.2 specifies: the
recent part as written and an older part kept, read only, for a retention period, _recommended_ three days, after its
records have been compacted into their Sequences' files. A request whose Cursor falls within what is kept is answered
by reading forward from it, which costs what is new and nothing else. It may give a Version which has since been
superseded, which is harmless.

### 6.2. Too far behind

A request whose Cursor is older than the oldest number kept, or which the Journal kept does not reach without a gap, as
after a part of it was lost from a failing card, MUST be answered "too far behind", not served by a scan of the store;
the reader then makes a Full Copy. A Node knows the first and last number of each part of the Journal it keeps, so it
answers this from what it has in memory. The retention MUST comfortably outlast a Full Copy by the slowest reader
expected, or a slow reader is sent round for ever.

## 7. Nodes which cannot keep everything

### 7.1. Volumes and tiering

A Replica is storage without trust: a Node which keeps copies the Domain cannot keep on hardware it trusts, run by an
operator trusted with availability and nothing else. Besides durability, availability and reach, it gives a capture
device room: a device whose card is filling drops its oldest Volume of a Sequence once a Replica has acknowledged
holding it, or, for a Shard Group, once all n have. A query into a dropped Volume fetches that range from a Replica, a
page at a time; offline, the range is absent and shown as such. The unit is the Volume throughout, so that a Node tells
"dropped" from "never had" without a round trip for each miss, and a Node MUST record which Volumes it has dropped.

A cloud Replica is written to, not pulled from by it (Section 2): a Node with Serve writes the Domain to it through
its API as a Client of it, as one Shard to each member of a Shard Group (protection.md Section 8.4), and a put which
succeeds is the Replica's acknowledgement, which the device counts before it drops a Volume.

A Replica cannot admit: a write always needs a Trusted Node awake (perimeters.md Section 4.3). Nor can it enforce access
control, since it cannot be trusted to; what it hands out is protected by the SC's encryption or by Sharding.

### 7.2. Blobs

A Node MAY decline to hold Blobs, and a capture device SHOULD, holding the pointer and not the bytes, so that its card
is not filled by documents every Node would otherwise copy. A Node which declines a Blob fetches it from a peer which
holds it when it is wanted, or shows it as not held.

### 7.3. Repair

A line damaged on a Node's disk is missing there (backends.md Section 4.5), but its peers hold the record, and the feed
will not send it again, as the Node's Cursors are past it. A Node therefore notes each place where it found damage, in
state of its own which does not replicate, and asks a peer for that place again: for a Sequence's file, the peer's
copy of that range of that Sequence; for a part of the Journal, the peer's feed again from the Cursor it had when that
part began, without leaving out what the asking Node made, since that is what it may have lost. What comes back is the
same Version as the damaged line, which storing puts in its place.

## 8. Clients following changes

A Node MUST let a Client follow a Sequence, or an SC, from a Cursor, receiving each change once and in the Node's
order, with the same Cursor and the same pages as a peer, and SHOULD wake a waiting Client when a change arrives rather
than make it poll: a held pull (Section 3.6) on a computer or a local service, within the few a device can hold, and the
Lanes of the SCs the Client may read in the cloud. A
backend MAY also use its own change stream to wake Clients, as DynamoDB Streams feeding a function does, every item
of one hash key reaching one stream partition in commit order, one invocation at a time, or as Firestore's triggers
do; that is an optimisation of the same contract, and following by Cursor MUST remain sufficient on every backend.

A Client on the Node's own machine, an application the Node's host runs, follows the Node's store directly
(`Node::follow`, 31 Dec 2026): a Sequence or an SC, from a Cursor of the Node's own Journal, each call held until
something it follows arrives, the Node closes, or its wait is up, and woken by the same signal as a held pull. It reads
only what is new, never the whole Sequence again, and it is not counted among the readers whose requests the Node
holds, so that none of theirs makes it come back later. A Client starting takes its Cursor from the end of the Journal
first, then reads what the store holds already, so that nothing which arrives between is missed; one whose Cursor the
Journal no longer reaches reads the store again in the same way.

Where several instances of one Client follow the same Sequence, for resilience, and the writes they make in response
must be the only ones, the Owned Sequence's rule that a write names the head as its Predecessor (records.md Section 7)
serialises them, so that no lease or leader is needed and the loss of any instance loses nothing.

A Client Node (perimeters.md Section 3) follows the SCs it may read as any reader does, holding the Volumes it chooses
(Section 7), such as a phone holding recent months and fetching older ones when asked. Its pending records (records.md
Section 4.5) are not replicated, since no Node of the Domain holds them as valid: they go to a Trusted Node by
Ingestion, after the Client Node has replicated, so that it holds the Domain's changes before it submits. The Trusted
Node answers with its Notarisation, which the Client Node adds to its copy; the record then reaches every Node by
Replication like anyone else's, and reaches the Client Node as a Version it already holds, whose metadata it merges
(records.md Section 3.1). What a Trusted Node refuses stays with the Client Node as a Local Exception, in the Kind
`local`, which is never replicated (exceptions.md Section 2).

## 9. Changes from foundations.md and design.md

For checking against the masters, this document departs from them as follows:

- A Cursor names the Node by its Principal's ID and carries the store's generation from the Node record, in place of
  design.md's store ID in `state.json`; the generation is also what a Version ID's Index carries.
- A Node serves a reader only the SCs it may read, and a record it leaves out still advances the reader's Cursor.
- A record which arrives before what it depends on is held aside, neither stored as valid nor refused (Section 3.4).
- The Journal is kept by the hour and compacted hours are kept for catching up, as design.md's "The journal by the
  hour" planned; the file layout itself is backends.md's.
- The Full Copy is walked by the copying Node, through the Domain's SCs and the SCs' indexes, never by listing a store,
  and is to walk a Volume at a time.
- Repair is specified for the new layout: a Sequence's range, not a DataSet's file.
- The analysis of Lanes and Serve Node topology, foundations.md Appendix A.3, is Appendix A.1 here.

## 10. Open decisions

- [ ] **Pages**: the default and largest page, in records or in bytes, and whether a page is cut at a Volume's end.
- [ ] **How long a record is held aside** before it is reported, and to whom (Section 3.4). The code holds one aside
      for a day, as recommended, then warns in the Node's log, once.
- [x] **An Object's Versions out of order**: decided (23 Dec 2026): a Node keeps, with each Version, the IDs of the
      Versions it superseded and dropped (records.md Section 6.2), and a Full Copy serves them with it, so that a store
      holding an earlier Version settles the later one as superseding it, not as a second head, and an earlier one
      sent again is stale. The IDs are kept on the Version's line and the feed gives them too, for Lanes (Section 4).
      Still open: whether they are ever trimmed, since an Object changed often, such as a Node's ID marks, keeps one
      for each of its Versions.
- [ ] **The walk's cost**: a page reads its indexes from where the walk has got to, and each Version's superseded IDs
      with it (23 Dec 2026), but each SC still costs a query for each Sequence which may be in it, most of them empty;
      a Sequence is not yet walked a Volume at a time, newest first. Each request's own cost is bounded (Section 5.2);
      how many a Node serves at once is a Node's load (below).
- [ ] **Leased Lanes** for an SC written to by thousands of Nodes: designed only when such an SC exists (Appendix A.1).
- [x] **Notification on the local network**: decided (Bruce, 31 Dec 2026): a reader asks a Node to hold its pull
      until there is something new, as its application's pace says, and the Node holds as many as it has room for,
      answering the oldest "come back later" to make room (Section 3.6). A pushed hint, such as a UDP multicast for
      each change, was set aside: it costs something for each record, where a held pull costs nothing when records
      flow. Still open: how a reader learns of a cloud store's new changes, where a pull cannot be held for long.
- [ ] **Device schedules**: a way for the Nodes of a household not to do heavy work, compaction and Full Copies, at
      once.
- [ ] **A Node's load**, to be designed with device schedules (Bruce, 30 Dec 2026). A Node protects itself from too
      much load whatever its clients do. Done: each request's cost is bounded, a page at most 1,024 records and a
      copy's page at most 4,096 entries and records read (Sections 3.5 and 5.2). To be designed:
      - **Priorities.** Each Node has a clear order of what it does first. A capture Node's capture, polling its
        sources, comes before everything, and serving others after.
      - **A limit of clients.** A Node talks to at most so many readers at once, and answers the rest "come back later",
        with when. Built for the feed on a computer (31 Dec 2026, Section 3.6): at most 32 requests under way and 16
        held, the rest answered `503` with `Retry-After`, counted from what is under way now, so that nothing is kept
        about readers. Not yet for a Full Copy's pages, whose `503` a reader takes as a failure and retries after five
        seconds, nor on a device, whose firmware's server has its own limits.
      - **Asking first.** A reader asks before it begins a large operation of many requests, such as a Full Copy, in
        an opening exchange to which the Node may answer "come back later". The Node may also answer it to any request,
        part way through a copy or the feed, but a reader asks politely before it starts. Answered "come back later",
        the reader looks for another Node which holds the same data and goes there, and comes back only if there is
        none.
      - **After an outage of the whole network**, every Node starts at once, and little can be done but to do one
        thing at a time, in the order of the priorities.
      - Still to settle: whether a Full Copy, a conversation of many requests, needs an admission the reader carries
        in its token, which lapses on its own, beyond counting the requests under way; and how long a copy may pause,
        told to come back later, before it outlasts the Journal and expires.
- [ ] **A Node holding several Domains**: a Node is named by its Principal's ID, and has a Principal in each Domain it
      holds a store for (perimeters.md Section 2.1); whether it keeps one Journal for each Domain, each named by that
      Domain's Principal, or one Journal named by one of them.
- [ ] **The transport**: the feed's and the Full Copy's HTTP shapes and signed requests are decided (Sections 3.5 and
      5.2); repair's is to be fixed with the Clients' requests in the Perimeter's API document.
- [ ] **Replicating over the open internet**, a separate topic (Bruce, 31 Dec 2026), not needed while Nodes reach each
      other directly on a protected network (Section 2, principle 7): reaching a Node behind NAT, whether by a forwarded
      port, a relay or a Node in the cloud which both reach; how a Node's record says where it is reached from outside;
      and protecting the transport, so that an unencrypted SC's records are not readable on the wire. How the transport
      will be protected, when this is taken up, nothing being built towards it yet: by HTTPS, between Nodes able to
      afford it, a device's TLS costing it about 30 KB of RAM for each connection, which is why the feed is plain HTTP
      today. Nothing above the connection changes: a request's signature covers its method, target and time, not its
      scheme, so a signed request means the same over TLS, and a Domain may mix the two, each Node record's address
      saying `http://` or `https://`. Since a Node has no certificate a public authority vouches for, each Node's
      certificate is bound to its identity in the Domain, named in its Node record or signed with its Node Key, and a
      peer accepts only the certificate the Domain's records vouch for; without that check TLS would stop someone
      listening, but not someone in the middle. A device's own certificate, which its HTTPS API already has, could be
      bound the same way.

## Appendix A. Background

### A.1. Lanes and the Serve Node topology

**The question.** In a store with several writers the feed is one Lane for each pair of SC and writer (Section 4.2).
What is a writer, how many Lanes does a reader follow, what does that cost, and when does the scheme stop working?
Analysed 28 November to 1 December 2026, as foundations.md Appendix A.3.

**What a writer is.** Every record enters a store through a Trusted Node, which checks it; the Lane is that Node's, and
a member Principal is never a writer of a Lane. A chat room with a thousand members whose messages enter through three
edge servers has three Lanes, not a thousand. In a household the devices' records reach the cloud through the owner's
Mac, which is then the single writer of the cloud's Lanes; a device with Serve could push directly and would then add a
Lane.

**What a reader carries and does.** A reader keeps a Cursor for each Lane of each SC it follows: the number of SCs it
may read multiplied by the number of Nodes writing to each. A Cursor is an SC ID, a NodeID and a number, about 70 bytes
as full IDs and about 20 when SCs and Nodes are indexed locally. On each pull the reader reads each followed SC's
summary, then only the Lanes whose number has moved; on DynamoDB the summary is a fraction of a read unit and a Lane
read reads only the new entries.

| Reader | SCs followed | Nodes writing to each | Cursors | Each pull |
| --- | --- | --- | --- | --- |
| A household's Node | 3 | 1 to 3 | under 10 | 3 summary reads, then the Lanes which moved |
| A member of a small team, hosted | 20 | 2 or 3 edge servers | about 50 | 20 summary reads |
| An employee of a large organisation | 200 | 20 edge servers | 4,000, about 80 KB | 200 summary reads |

**What a writer carries.** A Node keeps one counter for each SC it writes to, three for Bruce's Mac and some hundreds
for an edge server, a few kilobytes in all, each recoverable after a restart by one small read of its Lane.

**The cost of many writers.** Every Node which writes to an SC is a Lane in it, carried by every reader of the SC. With
two hundred edge servers in place of twenty, the employee above follows 40,000 Lanes rather than 4,000, while the
summary reads stay at 200. The alternatives are to write through fewer Nodes, the others serving reads and forwarding
writes, or to give each server a share of the SCs; which is the operator's decision.

**Thousands of writers.** An SC written to by thousands of Nodes, such as a public archive every household's Node pushes
to, is where a Lane for each writer stops working. The direction, to be designed only when such an SC exists, is a
fixed number of leased Lanes for the SC, each held by one writer at a time under a conditional write with a fencing
number, the lease kept as a row in the store so that no server holds state.

**Why not one Lane per SC.** A single counter per SC would need the writers to agree a number: a conditional write per
record with retries under contention, or a sequencer which is a process with state. The first costs and fails under
load; the second breaks the stateless server. Dense numbering per writer gives each writer a counter only it touches,
and Section 4.3's requirements make it safe against DynamoDB's eventual visibility and the order of its expiry, neither
of which can be depended on.

**Constraint.** A Lane is identified by an SC and a NodeID, and a reader's cost is the number of SCs it follows
multiplied by the number of Nodes writing to each. The number of Nodes writing to an SC is therefore a design cost of a
Domain's server layout, which an operator SHOULD keep small. An SC with thousands of writers is outside the design and
requires leased Lanes, not yet designed. A record carries both its Author and the Node through which it came, since the
two serve different purposes.
