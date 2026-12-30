# Backends: how a store keeps its records

## 1. Introduction

### 1.1. Purpose and scope

This document specifies how a Node's store keeps records: the operations every backend gives, the keys under which
records are held, the file backend which every Node has, its Journal, compaction and Volumes, the DynamoDB backend
planned for cloud Replicas, how the store's own format is versioned, and how a store of the earlier design is brought
in. A store's layout is that Node's own and is never replicated: the hash key, the sort key and the record are the
contract, and everything else here can differ between two Nodes holding the same records.

It does not specify the records themselves, which are [records.md](records.md) and [record-types.md](record-types.md);
the feed, Cursors, Lanes and Full Copies a store serves, which are [replication.md](replication.md); or what a Node
checks before storing a record, which is [perimeters.md](perimeters.md). It supersedes Sections 10.1 and 10.2 and
Appendix A.2 of foundations.md, and design.md's sections on the layout on disk, DynamoDB, the
operations, the journal by the hour, Volumes, versions of formats and space used.

### 1.2. Conventions

MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119. Terms in capitals are defined in the [glossary](glossary.md).
"SC" means Security Context. IDs are written in the Canonical form wherever a store holds them (records.md Section 8).

## 2. Three ways to run bruce-db

There is one engine and one API, so that an application does not know which it has:

- **Embedded, alone**, on a capture device: one process, the firmware its only Client, one writer, a file store on an
  SD card.
- **A local service**, on a user's computer. Several applications on one computer share one store through a service
  process on a localhost socket, not through shared files: the first application to open the store takes its lock and
  serves it, the others connect as Clients, and when it exits the next opener takes over. A sandboxed application
  cannot read another's files but may open a socket, so this is also what the App Store allows. An application MAY
  equally keep a store of its own, since every store is a partial copy of the one database and replicates with the
  others.
- **A cloud store**: the same engine behind the same API on DynamoDB and S3, `bruce-db-aws` being the reference
  implementation, which a user deploys into a cloud account of their own or pays someone to run, given Replicate on a
  Domain's Root SC (replication.md Section 7.1). Finding such services and their prices is an application's matter,
  for later.

A Node's own store is always a file store, and a cloud store is a peer it replicates with, so that every Node works
offline.

## 3. Operations and keys

### 3.1. The operations

Every backend gives the same operations, behind one interface, so that the code using a store never names its backend:

| Operation | What it does |
| --- | --- |
| put | stores a record, given with the peer it came from, or merges its metadata into the same Version held |
| get | the record at a hash key and sort key |
| query | the records of a hash key in a range of sort keys, in order, one at a time |
| feed | the records stored after a Cursor, in Journal order, up to a limit, leaving out what the reader may not see |
| copy | a page of a Full Copy, from a token (replication.md Section 5) |
| compact | one step of folding the Journal into the Sequences' files (Section 4.3) |
| put blob, get blob | a Blob's bytes, by its ID |
| sync | makes what has been put durable, for a bulk load which does not sync each put |

Results are given a record at a time to a visitor the caller passes, never collected, so that a device holds no more
than a record and an application streams into its pages. The engine is standard Rust with no asynchronous runtime, so
that it builds for ESP-IDF as well as for macOS, Linux and Windows; an asynchronous application calls it from a thread
of its own. When to poll, when to fetch again and what counts as final stay with the application.

### 3.2. Hash keys

A hash key is `<Domain ID>/<Kind>/<Sequence ID>` (records.md Section 8): the record's owning Domain, whose SC it is in,
bruce-db's Kind, `data` for every Application Sequence, and the Sequence. A hash key names no application thing, so a
store, a backup or a cloud operator learns nothing from it of which applications are in use.

A backend spreads hash keys by a function of the whole key, never by the characters of the IDs within it. DynamoDB
places an item by an internal hash of its partition key; the file backend places a Sequence's directory by a CRC32 of
its hash key (Section 4.1). Neither assumes anything of how the IDs in a key were allocated, which is what makes the
spread even for every kind of ID: a Sequence's ID may be a Type 1 Version ID, whose leading characters are its Node's,
or the Compound ID of one of bruce-db's indexes (domains.md Section 6), whose trailing characters are the index's and
the same for every owner, and IDs allocated in order from a sub-Block step by however many IDs each thing made between
them uses.

### 3.3. Sort keys

A sort key orders a Sequence's records and ends with the record's ID, or for an Observation is its ID's Index, the rest
of the ID being its hash key's, and where several records share it, their signing Key's ID, so that each record has a
key of its own and storing a Version already held is a put of the same key, which changes the value in nothing and
merges the metadata, as below:

- a Descriptor is at `-`, first;
- an entry of an Application Sequence at `<sort key>/<Version ID>`, the sort key being the one its submission gives
  (records.md Section 3.2), so that a range of slots is a range of keys;
- an Observation, in its Observation Sequence, whose hash key is `<Domain ID>/data/<Base ID>` (records.md Section 2.2),
  at its ID's Index, one record for each Observation, the winner of the standard tie-break among those the store has
  been given (records.md Section 6.3);
- a Version in a Version Sequence, whose hash key is `<Domain ID>/<Kind>/<Object ID>` (records.md Section 5.1), at
  `v/<Version ID>`, and each of its Object's heads at `head/<Version ID>`, an entry naming the Version; a compound
  Object's first Versions, which share their ID, at `v/<Version ID>/<signing Key ID>` and `head/<Version ID>/<signing
  Key ID>`.

Because the key holds the Version ID, a store keeps every Version it is given. Which is an Object's current Version is
the standard tie-break's to say, at read, from the heads (records.md Section 6.1), never from the order of keys, since
Version IDs from different Nodes are in no order of time. A put of a Version into a Version Sequence writes its head
entry and deletes those of the Versions it names as Predecessors, in the same transaction as the record, and writes no
head entry for a Version which a Version already held names as a Predecessor; the current Version is then a query of
`head/`, a few entries, whatever the length of the Object's history. An Observation is one record, at one sort key. A
store MAY drop the records records.md Section 6 allows when it compacts (Section 4.3).

A put of a record already held, the same key with the same submission bytes, merges the metadata as records.md Section
3.1 says: it adds the Notarisations the store lacks and removes none. In the file backend the merged record is a new
line in the Journal, which compaction folds into the line it replaces, so that each Notarisation added costs one line.

A put of an Observation's record at a key which holds one replaces it if the new record wins the standard tie-break, and
is otherwise dropped, or kept in a Domain Exception's report where the SC's policy is Resolve, so that the order in
which records arrive does not matter. The store keeps the winner and gives the loser back to the Node, which signs the
report or drops the record as the SC's policy says: a store signs nothing, and knows no policy. A record with the same
Key and `signedAt` as the one held and different submission bytes is a duplicate, a Domain Exception whatever the policy
(records.md Sections 2.7 and 6.4).

### 3.4. The Record Index

The Record Index (records.md Section 2.7) is a Kind of its own, at hash key `<Domain ID>/id/<Base ID>` and sort key the
ID, where the Base ID is the ID's own, or the ID itself for a Simple ID (bruce-id.md Section 4.2): every Version a Node
writes under one Base ID is in one hash key, in the order issued. An entry holds the record's hash key and sort key,
about 340 bytes as a line of the file backend. An Observation's entry would name only what its ID gives, its Observation
Sequence and its Index, and a Node MAY leave it out, as every Node does for now (records.md Section 2.7). A capture
device, whose roughly 9,400 records a day are all Observations (example-smart-home.md Section 2), then writes almost no
entries, and a 32 GB card holds 7.4 years of its records; an entry for each Observation would add about 3.2 MB a day to
their 11.8 MB, cutting that to about 5.8 years. An earlier version of this document kept a record's Content Hash in its
entry too, 456 bytes in all, and an entry for every Observation.

- **A put** writes the entry in the same transaction as the record, conditional on the entry not existing; where the
  entry exists, the store compares the new record's submission bytes with those of the record it names: the same bytes
  are a Version already held, and different ones a duplicate ID, or a re-encryption, which replaces the entry, where the
  record names the held record's signing time as the one it re-encrypts.
- **One read.** An ID's Type and Base ID say which kind of record it can be (records.md Section 2.7), so a put checks
  for a duplicate in one place, which it reads anyway: a Version's entry here, which it writes conditionally, or an
  Observation's or an Exception's own place, which it reads to apply the standard tie-break. Whether a Base ID is an
  Observation Sequence's ID is known from memory, from the Descriptors the Node holds.
- **In the file backend** the entry is a line in the Journal like any record's, so the check reads the hash key's
  files, as a put of a record does.
- **In DynamoDB** the condition is atomic within a table and a region. A table replicated between regions as a global
  table resolves concurrent writes to one item by keeping the last, which would replace one duplicate with the other
  unseen: the index MUST NOT rely on global tables, and a Domain served from several regions detects duplicates
  between them at Replication, as between any two Trusted Nodes (exceptions.md Section 5.1). DynamoDB charges a write by
  the started kilobyte, so an entry costs as much as a small record; a backend MAY copy a small record into its entry,
  to save the second read.

## 4. The file backend

### 4.1. Layout

A file store's root, the directory of Domains, is named `bruce-db` by convention, which the library gives as a constant,
so that a store sits beside whatever else is in the same place, such as the files of an older store on a capture
device's card, without touching it.

```
<root>/<Domain ID>/
  format.json                                  the layout's version
  state.json                                   the layout's settings, the store's generation, the Journal's state
  journal/2026-12-10T07.jsonl                  the records of an hour, in Journal order
  journal/kept/2026-12-07T07.jsonl             hours already compacted, kept for readers catching up
  <Kind>/<split>/<Sequence ID>/
    -.jsonl                                    the Descriptor and records whose sort keys have no date
    2026/12/10.jsonl                           records whose sort keys start with a date: a file a day
  blobs/<split>/<Blob ID>                      a Blob
  damaged.json                                 where damage was found, for repair (replication.md Section 7.3)
  cursors.json                                 the Cursor of each Node it pulls from (replication.md Section 3.2)
  held-aside.json                              records received and not yet verifiable (replication.md Section 3.4)
```

- **Names are Canonical IDs**, whose alphabet has digits and capitals only, so that a name survives a file system which
  keeps case but ignores it, as macOS's and FAT's do; a 53-character Type 1 ID is well within a name's limit.
- **Directories are split by a CRC32 of the hash key**, as DynamoDB places an item by a hash of its partition key:
  `<split>` is the low ten bits of the CRC32 (IEEE, the checksum of every line, Section 4.5) of the hash key's bytes, or
  of a Blob's Canonical ID, written as two characters of the Bruce ID alphabet, 1,024 directories. Which function and
  how many bits are settings of the store, recorded in `state.json` when the store is made as `{"function": "CRC32",
  "bits": 10}`, so that the default can change without breaking a store made before; a store whose function the code
  does not know is refused, never guessed, and moving a store to another is a rebuild by Full Copy from a Replica.
  Appendix A.1 gives the reasons and the limits on FAT32.
- **A file a day** holds a dated Sequence's records for that day, in sort key order, one line a record; the year and
  month directories are the Volumes' (Section 4.4).

### 4.2. The Journal by the hour

Every put goes first to the Journal, the only file written as records arrive: one file an hour, appended to, with a sync
after each line unless the caller has turned that off for a bulk load, so that a crash loses at most the line being
written. Each line carries the Journal's number, the time it was stored, the peer it came from and the record. An hour
is a file because a file can only be deleted whole, so its length sets how small a step compaction can take.

**Batches.** Records which must be stored together, a record and the IndexEntries which list it (perimeters.md Section
6.1, domains.md Section 6), are put as a **batch**: their lines are written in one hour, each carrying `batch`, the
Journal's number of the batch's first line, and are followed by a commit line, `{"commit": {"first": n}}`, after which
the hour is synced once. A store being opened indexes a batch's lines only when it reads their commit, so that a batch
which a crash cut short is as if it had never been put. If any record of a batch would not be stored, as a Version
which loses a contention or which a Version held names is not, or the store fails part way, the batch is undone: its
lines are cut from the hour and the index in memory is put back as it was.

Only the hours not yet compacted are indexed in memory, each record by its keys, its number and where its line is,
parsing only the head of each line, not the record: opening a store reads an hour or two, not the store. Compacted
hours are moved to `journal/kept/` and kept, read only and out of the index, for a retention period, _recommended_
three days, from which a reader catching up is served (replication.md Section 6.1); the Node knows each kept hour's
first and last number, so it can answer "too far behind" without reading them.

### 4.3. Compaction

An hour is compacted soon after it ends, a Sequence's file at a time, each a short step, so that puts wait for at most
one and a crash loses at most one. A step merges the hour's lines for one file with the file, a line at a time in sort
key order, and since a time series' new records nearly always sort after everything in its file, a step mostly appends,
rewriting a file only when a record falls inside it, which spares an SD card writes. A file is therefore always in sort
key order, which a read of a page relies on to stop once it has passed the page's end. There is no special time of night
and no grace period: a late record lands in a later hour and is merged when that hour is.

A Node notes the step it is taking before it takes it, and one which starts to find a step unfinished skips that file
and reports it rather than crash on it again. Replacing a file on FAT under ESP-IDF cannot rename over an existing file,
so the old file is moved aside to `.old`, the new one renamed into place and the old deleted; a crash between leaves
only the `.old`, which is put back when the file is next read, and the hour, deleted only once compacted, gives the same
file again.

### 4.4. Volumes

A Volume is a Sequence's records for one month of its sort key's date, and a Sequence's records with no date are a
Volume of their own (records.md Section 5.3). It is the unit in which a Full Copy walks and a device drops what a
Replica holds. It is not what retention deletes: a record is deleted at its expiry, in whichever Volume it is
(protection.md Section 6.6). A Node finds what has expired by a slow scan, a Volume at a time, at little cost, and a
store keeps for each Volume the earliest expiry in it, so that the scan passes over a Volume with nothing due. On
DynamoDB an item's TTL attribute is set from its expiry, and DynamoDB deletes it; since the current Version's expiry is
its Object's, a put of a Version with an expiry sets it on the Object's other Versions' items too. A store keeps, for
each Volume, the highest Journal number compaction has put into it, so that a Full Copy which outlasts the kept Journal
copies again only the Volumes which moved, and two stores can be compared a Volume at a time. A store records each
Volume it has dropped (replication.md Section 7.1).

### 4.5. Lines

Every file is JSON lines: one record a line, the hash key and the sort key with it (records.md Section 8). A SignedText
field MAY be detached, its line holding `{"bytes": n}` and the text following as the next n bytes and a newline, which
spares the escaping of JSON inside JSON; a SignedText holds no line break, so a file stays one of lines.

A line holds one of three things, each with its hash key and sort key: a record; a Record Index entry (Section 3.4),
`{"entry": {"hashKey", "sortKey", "recordHashKey", "recordSortKey"}}`, which is the Node's own and never exchanged; or
`{"gone": {"hashKey", "sortKey"}}`, the mark that what was at a key is gone, a record the standard tie-break replaced
with one at another place, a Version dropped for the Version which names it, or their entries, which compaction
removes with what it marks. The Journal also holds a batch's commit (Section 4.2), which is at no key and which
compaction does not copy.

A record's Notarisations are kept in its metadata on its own line, beside the value, so that a record read from a file
is whole. A Version's line also holds, beside the record's fields, `supersedes`: the IDs of the Versions of its Object
which it superseded and the store dropped, and those they had (records.md Section 6.2), about 30 bytes each, so that the
feed and a Full Copy read them with the record. A copy of a held Version which arrives with more Notarisations, after crossing another Perimeter, is stored
as a new line with the Notarisations of both, and compaction keeps the fuller one.

Each line ends with its checksum, a CRC32 of the line before it was added, so that a line damaged on disk, a bit flipped
by a failing card, is found when read even if it is still JSON. A line which cannot be read is skipped with a warning
and noted in `damaged.json`, and reading goes on from the next newline, so that the damage is that line's alone; the
record is then missing until a peer repairs it.

### 4.6. On a device

- **PSRAM.** The index of the uncompacted hours lives in memory, so a capture device needs PSRAM, an ESP32-S3 with 8 MB,
  with ESP-IDF's small allocations sent to it rather than to the internal RAM that TLS and DMA need. A board without
  PSRAM MUST NOT open a store; it fails cleanly instead.
- **Files.** A FAT mount allows few files open at once, four by default, so the engine keeps at most one open while
  compacting. Long file names MUST be enabled, with a maximum of 255.
- **The clock** MUST be set, by SNTP, before anything is put, since a record's signing time, its sort key where that is
  a slot, and the Journal's hours come from it.
- **Logging** is with the `log` macros, never `println!`, which a device with no computer on its USB port cannot take.
- **FAT32** is the format a device's card is given, so that the card can be read in a computer; the card's controller
  levels wear, and the Journal's appends suit it.

### 4.7. State

`state.json` holds the layout's settings, the store's generation, the Journal's next number and what compaction has
reached; `format.json` holds the layout's version (Section 7); `observation-sequences.json` the IDs of the Observation
Sequences the store knows from their Descriptors, which it holds in memory to tell which IDs are Observations' only
(records.md Section 2.7); `cursors.json` the Cursor of each Node the store's Node pulls from, and `held-aside.json` the
records it received and could not yet verify (replication.md Sections 3.2 and 3.4), both the Node's own, never
replicated. A Cursor is written after the page it covers is stored, so that a Node which stops between the two pulls
the page again, which changes nothing (replication.md Section 2, property 3). The high-water mark of the IDs a Node issues is not state of the store but a record, an
IdMark, in the Node's ID marks in its own SC (bruce-id.md Section 8; domains.md Section 6), so that it replicates and
survives a rebuild. The Node reserves 128 IDs at a time, `40` in the Canonical form, writing the new mark before it
issues any of them, and the mark's Version takes the last ID of its reservation, so that it needs no ID from elsewhere.
The Type 1 IDs it allocates under its own Base ID, for later Versions, have a mark of their own, at that Base ID;
neither is made from the Journal's numbers, since an ID is in a record before it is signed, before the store numbers it,
and a Node gives Clients IDs it never stores itself.

A store is never put back under the Node it was. One restored from a backup or rebuilt, whose marks may be behind what
the Node issued since, comes back as a new Node, with a Principal, Keys and a sub-Block of its own, and fills itself by
Replication (domains.md Section 2.2); the old Node's sub-Block is withdrawn. A Domain is meant to have several Nodes
replicating it, so that a lost one is replaced from the others; a Domain with a single Node is vulnerable to losing
data.

## 5. Blobs

A Blob, a bill's PDF say, is held beside the records, named by its ID, with a pointer in a Sequence (records.md
Section 5.2): a file in the file backend, an object in S3 beside DynamoDB. A Node with little room MAY decline Blobs
(replication.md Section 7.2). The file backend keeps a Blob at `blobs/<split>/<ID>`, split by a CRC32 of the ID as a
Sequence's directory is (Section 4.1), with `<ID>.json` beside it holding the SHA-256 and length of its bytes, written
last, so that a Blob is held only once both are, and checked on every read. A Blob is never changed: other bytes under
an ID already held are refused.

## 6. The DynamoDB backend

Planned. A Domain's cloud store is one DynamoDB table, with S3 for Blobs, and every lookup is a Get or a Query on a hash
key the Node can work out; nothing depends on listing or scanning.

| Item | Partition key | Sort key | Holds |
| --- | --- | --- | --- |
| A record | the hash key | the sort key | the record, as the file backend's line holds it, a SignedText as a String |
| A Lane entry | `<Domain ID>/lane/<SC ID>/<NodeID>` | the number, a Number | the record's keys, its expiry |
| An SC's summary | `<Domain ID>/summary/<SC ID>` | the NodeID | the writer's latest number |

- **A put** is a transaction of the record, conditional on its key not existing, and its Lane entry, as replication.md
  Section 4.3 requires; a put of a Version already held fails the condition and is not an error.
- **The summary** is written by each writer outside the transaction, at most about once a second.
- **A Lane entry's expiry** is a TTL attribute, and a reader treats an entry as gone at its expiry whatever DynamoDB has
  deleted (replication.md Section 4.3).
- **Not DynamoDB Streams for the feed**, which keep 24 hours, too short for a Node away longer; Streams MAY wake Clients
  (replication.md Section 8).
- **An item is at most 400 KB**, so a Blob is never inline and a record which could exceed it is a Blob.

Every change to the design is checked against this backend before it is accepted: each lookup a Get or a Query on a key
the Node can work out; no partition taking a Domain's heavy traffic, a series being a Sequence of its own and the feed a
Lane for each writer; the same hash keys on every backend, so that a record is copied between them unchanged; and items
and Sequences small.

**What any cloud store must provide.** A cloud backend MUST provide five things, and the design MUST NOT come to depend
on anything beyond them, so that a second cloud is a backend of its own rather than a redesign (Appendix A.2):

1. items addressed by a hash key, with a Query over a range of sort keys within one hash key, paged, in either order;
2. an atomic write of a few items in different partitions: a record and its Lane entry, about three items;
3. a conditional write, for a put and for a writer's summary entry;
4. an object store for Blobs, with lifecycle deletion;
5. nothing more: no reliance on streams or triggers, which MAY wake Clients but never carry the feed; no listing by key
   prefix; no reliance on server-side expiry, since expiry is logical; and no particular consistency, since Lane numbers
   are dense.

The shape of the summary and the encoding of hash keys, which contain `/`, are each backend's own.

## 7. Versions of formats

What a store keeps changes in two ways, versioned separately, so that neither needs a store rewritten at once, which on
a shared table could not be done and on a device would leave it without its data while it was:

- **The store's layout** has a version in `format.json` at the root of each Domain's directory. A Node opening a store
  of an older layout converts it before using it, or reads it as it is where it can; one of a newer layout is refused
  rather than misread. On DynamoDB the layout is the table's, since items are only ever written through the engine.
- **An application's records** change by schema: a minor change is additive, and a major one is a new schema and new
  Sequences written beside the old, which are never rewritten in place (records.md Section 9). Readers move once the
  new Sequences are complete, and the old are deleted later.

Old data is left as it was until the new is complete, so that a conversion cancelled, failed or cut short by a crash is
done again from the start: what it had put is put again, which changes nothing.

## 8. Bringing in a store of the earlier design

An application which kept its data before it moved to bruce-db, as Bruce's Smart Home did in bruce-db 0.4.0, brings it
in as new records, admitted like any other. The application's Node writes each old record as its own Author, now, signed
with its current Key, as it writes a new reading: its signing time is today's, and the time of the thing observed is in
its ID, the Index of a Timestamped ID, which is its sort key, as for any reading (records.md Sections 2.2 and 3.2).
Nothing is dated before the Key which signs it, so an import needs nothing dated in the past, and the import makes no
Notarisation and no Principal of its own. What captured the data first, a device's name and firmware, stays in the
payload, as it was. The import writes into new Sequences and leaves the old store as it was until the import is complete
(Section 7).

## 9. Space used

A Node SHOULD say how much space each part of its store takes, as a tree which follows the hash keys: the Domain, each
Kind, each Sequence, each Volume, each level the total of those under it, so that what to clear can be chosen.
Compaction knows the size of each file it writes and records each Sequence's total as state of the store, which does
not replicate; a breakdown is then a read of those totals, and a full scan of the files is needed only to check them.

## 10. Changes from foundations.md and design.md

For checking against the masters, this document departs from them as follows:

- Paths are Canonical IDs, not hex, and directories are split by a CRC32 of the hash key, not by an ID's first two
  characters, since no characters of an ID spread evenly for every kind of ID (Appendix A.1).
- A record's sort key ends with its Version ID, so a store keeps every Version and the standard tie-break chooses the
  head at read; design.md's version string and "newest version wins" at put are gone.
- Volumes are a Sequence's month, not a store's year.
- Notarisations are kept in the record's metadata on its line (records.md Section 11's open decision, settled here).
- The store's ID in `state.json` is replaced by the generation in the Node's record.
- A board without PSRAM fails cleanly rather than open a store.
- The DynamoDB table holds Lane entries and summaries as items of their own, not a secondary index.
- A store of the earlier design is brought in by writing its records as the Node's own, signed now, with their slots as
  sort keys (Section 8). An earlier version of this document founded the Domain with a start date before the oldest
  record, which the signing time made unnecessary and which is now gone (domains.md Section 2.4).
- A Version Sequence keeps its Object's heads beside its Versions, so that the current Version is found from the graph
  of Predecessors, not from the order of keys; a put of a Version already held merges its metadata (Section 3.3).
- foundations.md Appendix A.2, directories on FAT, is Appendix A.1 here, updated for the new names.
- foundations.md Appendix A.4, portability to Google Cloud Platform, is Appendix A.2 here, with its five requirements
  in Section 6; a Blob is no longer kept by Content Hash.

## 11. Open decisions

- [ ] **The retention of kept hours**, three days recommended, and whether a Domain sets it.
- [ ] **Packing small Sequences** into shared files, if a Domain on a card ever has more than about 100,000 Sequences
      (Appendix A.1).
- [ ] **The local service**: its socket, its lock and how an application hands over to the next opener (Section 2).
- [ ] **The local API's version**, as applications built against different versions of bruce-db share one service: the
      store's format version (Section 7) and a wire version, an older library refusing a newer service.
- [ ] **A binary line format** in place of JSON lines, which was rejected on 13 November 2026 on the measurements, and
      should be reconsidered only with new ones.

## Appendix A. Background

### A.1. Directories on FAT

**The question.** A file store splits a Kind's Sequences into directories by two characters of their IDs. Is that
enough to keep directories small on an SD card, should the split be configurable, and does FAT have hard limits to
respect? Analysed 2 December 2026 as foundations.md Appendix A.2; revised 10 December 2026 for Canonical names, and
12 December 2026 for the split by a CRC32 of the hash key.

**The file system.** The capture devices mount their cards with ESP-IDF's FatFs, with long file names on and a maximum
name of 255. Bruce's Smart Home reformats a large card as FAT32 before a device uses it, so FAT32 is the only variant to
design for.

**The hard limits.** A FAT32 directory is at most 2 MiB, 65,536 entries of 32 bytes. A 53-character Canonical Type 1
name costs 6 entries, one short name and five long-name entries of 13 characters each, so a directory holds about
10,900 such names, and with 1,024 directories a Domain holds about 11 million Sequences. FAT32's 4 GiB file limit does
not bind.

**The practical limit is far lower.** FatFs keeps no directory cache and searches a directory a 512-byte sector at a
time, from the start, on every open and every create. A directory of 1,000 names is about 190 KB to scan, which at the
3.7 ms a line measured on an ESP32-S3's card puts an open at tenths of a second, and one in a 10,000-entry directory at
seconds. Hundreds of names in a directory is comfortable, a few thousand tolerable. With 1,024 directories a store on a
card is comfortable to several hundred thousand Sequences. Smart Home has a few hundred a Domain.

**Not characters of the ID, but a function of the key.** The split was first by two characters of the Sequence's ID:
by its leading characters, which are its Node's and the same for every Sequence the Node makes; then, from 10 December
2026, by its trailing ones, the low bits of a Type 1 ID's Journal number, which do spread. Both assumed one kind of ID
and one way of allocating it. The indexes' Sequence IDs (domains.md Section 6), Compound IDs of an owner and an index,
broke the second the day they were made: their trailing characters are the index's, so every SC's Memberships fell in
one directory. Choosing other characters, the owner's, would have fixed that case and left the assumption: IDs
allocated in order from a sub-Block step by however many IDs each thing made between them uses, and a step of 4 would
have used a quarter of the directories. Bruce chose on 12 December 2026 to split, as DynamoDB places an item, by a
function of the whole hash key, which fixes the problem with no assumption about IDs and no side effect on them.

**Why CRC32.** The split needs an even spread, nothing more: not resistance to collisions, since ten bits are found by
trial whatever the function, and not secrecy. CRC32 is already in the store, as the checksum of every line, costs a
table lookup a byte, and on the shapes of key bruce-db makes spread better than SHA-256, being linear, so that keys
counting up are spread more evenly than at random. Measured on 10,000 keys over 1,024 directories, where a random spread
would put at most about 20 in one: Memberships indexes of owners stepping by 1, 4, 32 and 1,024, every directory used
and at most 16 to 18 in one; three indexes each of 3,333 owners, at most 17; Type 1 Sequence IDs whose Indexes step by
1 and by 1,024, at most 14 and 15. SHA-256 gave at most 19 to 23. The split by trailing characters put all 10,000
Memberships indexes in one directory, and IDs stepping by 4 in 256. The cases are a test of the store, so that a change
of function cannot spread worse unnoticed.

**Clusters bite before entries do.** Every file and directory costs at least a cluster, 32 KB on a 32 GB FAT32 card. A
Sequence is a directory, a year, a month and a file, about four clusters. A family tree of 100,000 people would fill
13 GB of that card with nearly empty clusters before any directory was large; the remedy, if it comes, is packing
several Sequences into one file, as git packs loose objects, not a deeper split.

**Constraint.** The file store's layout is a per-store setting recorded in `state.json` when the store is made,
splitting by the low ten bits of a CRC32 of the hash key by default, never a property of a Sequence or of the database;
changing it is a rebuild from a Replica. Directories are designed to hold hundreds of names, never more than a few
thousand, on FAT32. A Domain with more than a few hundred thousand Sequences on a card needs packing, a further layout
setting.

### A.2. Portability to a second cloud: Google Cloud Platform

**The question.** The cloud design is written against DynamoDB and S3. Would any of it be a problem on Google Cloud
Platform (GCP), and what, exactly, does the design require of a cloud store? Analysed 2 December 2026, against Google's
documentation as it stood that day, as foundations.md Appendix A.4; moved here 18 December 2026.

**What the design requires of a cloud store.** Working through Lanes, Full Copies and tiering (replication.md Sections
4, 5 and 7), the design uses five things and nothing else:

1. Items addressed by a hash key, with a Query over a range of sort keys within one hash key, paged, in either order.
2. An atomic write of a few items in different partitions: the record and its Lane entry, about three items.
3. A conditional write, for a writer's summary entry and for the fencing number of a leased Lane.
4. An object store for Blobs, with lifecycle deletion.
5. No more than that: no reliance on streams or triggers, since Replication is pulled, though a backend MAY use them
   to wake Clients (replication.md Section 8); no listing by key prefix; no reliance on server-side expiry, since expiry
   is logical; no particular consistency, since Lane numbers are dense.

**The GCP stores against that list.**

| Store | Range Query | Multi-item transaction | Verdict |
| --- | --- | --- | --- |
| Firestore, Native mode | Yes, by composite index or a subcollection per hash key | Yes | The DynamoDB equivalent |
| Cloud Spanner | Yes | Yes | Fits, at a fixed monthly cost |
| Cloud Bigtable | Yes, by row-key range | Single row only | Ruled out by requirement 2 |
| Cloud Storage | n/a | n/a | S3's equivalent for Blobs; lifecycle rules delete |

Firestore in Datastore mode is to be avoided: its limit of one write a second per entity group would throttle a whole
Sequence if the hash key were the parent entity. Native mode has no such limit on subcollections.

**Firestore's limits, from its documentation.** Since 29 March 2023 a transaction or batched write has no limit on the
number of documents; what binds is the request size of 10 MiB and the transaction time limit of 270 seconds, with 60
seconds idle. A document is at most 1 MiB, against DynamoDB's 400 KB. Firestore no longer states a write rate limit on
a single document, saying that the sustainable rate depends on the workload, but it warns against monotonically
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
reader accepts a summary up to a second stale, which replication.md Section 4.3 requires; and the summary's shape is the
backend's choice, one item per writer on DynamoDB and one document per SC with a field per writer on Firestore. Second,
hash keys contain `/`, which a Firestore document ID cannot, so a backend encodes the hash key or uses the document
hierarchy; this is the backend's contract, not the design's.

**What transfers unchanged.** IDs spread over the key space, as every hash key but a Lane's counter does, are exactly
what Firestore, Spanner and DynamoDB all want, since each warns against sequential keys. A Lane's key begins with an SC
ID and a writer, so distinct Lanes spread across the key space, and only one Lane's own rate is sequential. Blobs in
Cloud Storage, lifecycle deletion, and the Full Copy over paged Queries need no change.

**Constraint.** A cloud backend MUST provide the five things listed above and the design MUST NOT come to depend on
anything beyond them, so that a second cloud remains a backend of its own rather than a redesign; a backend's stream
may wake application code but following the Lanes must always suffice. A writer's summary entry is updated at most
about once a second, outside the record's transaction, and a reader tolerates that lag. The shape of the summary, and
the encoding of hash keys, are the backend's. On GCP the reference backend would be Firestore in Native mode with Cloud
Storage; Spanner is an operator's choice; Bigtable is unsuitable.
