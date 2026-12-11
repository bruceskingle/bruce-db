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
Appendix A.2 of [foundations.md](foundations.md), and design.md's sections on the layout on disk, DynamoDB, the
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
- **A cloud store**: the same engine behind the same API on DynamoDB and S3, which a user deploys into a cloud account
  of their own or pays someone to run, given Replicate on a Domain's Root SC (replication.md Section 7.1).

A Node's own store is always a file store, and a cloud store is a peer it replicates with, so that every Node works
offline.

## 3. Operations and keys

### 3.1. The operations

Every backend gives the same operations, behind one interface, so that the code using a store never names its backend:

| Operation | What it does |
| --- | --- |
| put | stores a record, given with the peer it came from, unless the same Version is held; says whether it stored it |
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

A hash key is `<Domain ID>/<Kind>/<Sequence ID>` (records.md Section 8): the record's Domain of origin, bruce-db's Kind,
`data` for every Application Sequence, and the Sequence. A hash key names no application thing, so a store, a backup or
a cloud operator learns nothing from it of which applications are in use.

A Sequence's ID is its Descriptor's Absolute ID, a Type 1 ID made by the Node which made the Sequence: that Node's Base
ID followed by a Suffix of the store's generation and the Journal's number (bruce-id.md Section 8). Every Sequence one
Node makes therefore shares its leading characters, and only the trailing ones vary. A layout which splits by leading
characters would put them all in one directory; the file backend splits by trailing characters (Section 4.1). DynamoDB
places an item by a hash of its whole partition key, so it spreads them either way.

### 3.3. Sort keys

A sort key orders a Sequence's records and ends with the Version's Absolute ID, so that each Version has a key of its
own and storing a Version already held is a put of the same key with the same bytes, which changes nothing:

- a Descriptor is at `-`, first;
- an Observation held inline, and a Version in a Version Sequence, at `<Version Time>/<Absolute ID>`, so that a range of
  time is a range of keys;
- an entry of an Application Sequence whose DataSetType orders it otherwise, at `<the DataSetType's key>/<Absolute ID>`.

Because the key holds the Absolute ID, a store keeps every Version it is given, and which is an Object's head is the
Sequence's ConflictResolutionPolicy's to say, at read. Under the Ordered policy a store MAY drop Versions which are not
the head when it compacts (Section 4.3); under KeepAll it MUST NOT.

## 4. The file backend

### 4.1. Layout

```
<root>/<Domain ID>/
  format.json                                  the layout's version
  state.json                                   the layout's settings, the store's generation, the Journal's state
  journal/2026-12-10T07.jsonl                  the records of an hour, in Journal order
  journal/kept/2026-12-07T07.jsonl             hours already compacted, kept for readers catching up
  <Kind>/<last two characters>/<Sequence ID>/
    -.jsonl                                    the Descriptor and records whose sort keys have no date
    2026/12/10.jsonl                           records whose sort keys start with a date: a file a day
  blobs/<last two characters>/<Blob ID>        a Blob
  damaged.json                                 where damage was found, for repair (replication.md Section 7.3)
```

- **Names are Canonical IDs**, whose alphabet has digits and capitals only, so that a name survives a file system which
  keeps case but ignores it, as macOS's and FAT's do; a 53-character Type 1 ID is well within a name's limit.
- **Directories are split by the last two characters** of the Sequence's or Blob's ID, 1,024 directories, the low
  bits of the Journal's number, which spread evenly whichever Node made the Sequence. The number of characters is a
  setting of the store, two by default, recorded in `state.json` when the store is made; changing it is a rebuild by
  Full Copy from a Replica. Appendix A.1 gives the reasons and the limits on FAT32.
- **A file a day** holds a dated Sequence's records for that day, in sort key order, one line a record; the year and
  month directories are the Volumes' (Section 4.4).

### 4.2. The Journal by the hour

Every put goes first to the Journal, the only file written as records arrive: one file an hour, appended to, with a sync
after each line unless the caller has turned that off for a bulk load, so that a crash loses at most the line being
written. Each line carries the Journal's number, the time it was stored, the peer it came from and the record. An hour
is a file because a file can only be deleted whole, so its length sets how small a step compaction can take.

Only the hours not yet compacted are indexed in memory, each record by its keys, its number and where its line is,
parsing only the head of each line, not the record: opening a store reads an hour or two, not the store. Compacted
hours are moved to `journal/kept/` and kept, read only and out of the index, for a retention period, _recommended_
three days, from which a reader catching up is served (replication.md Section 6.1); the Node knows each kept hour's
first and last number, so it can answer "too far behind" without reading them.

### 4.3. Compaction

An hour is compacted soon after it ends, a Sequence's file at a time, each a short step, so that puts wait for at most
one and a crash loses at most one. A step merges the hour's lines for one file with the file, a line at a time in sort
key order, and since a time series' new records nearly always sort after everything in its file, a step mostly appends,
rewriting a file only when a record falls inside it, which spares an SD card writes. There is no special time of night
and no grace period: a late record lands in a later hour and is merged when that hour is.

A Node notes the step it is taking before it takes it, and one which starts to find a step unfinished skips that file
and reports it rather than crash on it again. Replacing a file on FAT under ESP-IDF cannot rename over an existing file,
so the old file is moved aside to `.old`, the new one renamed into place and the old deleted; a crash between leaves
only the `.old`, which is put back when the file is next read, and the hour, deleted only once compacted, gives the same
file again.

### 4.4. Volumes

A Volume is a Sequence's records for one month of its sort key's date, and a Sequence's records with no date are a
Volume of their own (records.md Section 5.3). It is the unit in which a Full Copy walks, a device drops what a Replica
holds, and a Retention Policy destroys. A store keeps, for each Volume, the highest Journal number compaction has put
into it, so that a Full Copy which outlasts the kept Journal copies again only the Volumes which moved, and two stores
can be compared a Volume at a time. A store records each Volume it has dropped (replication.md Section 7.1).

### 4.5. Lines

Every file is JSON lines: one record a line, the hash key and the sort key with it (records.md Section 8). A SignedText
field MAY be detached, its line holding `{"bytes": n}` and the text following as the next n bytes and a newline, which
spares the escaping of JSON inside JSON; a SignedText holds no line break, so a file stays one of lines.

A record's Notarisations are kept in its metadata on its own line, beside the value, so that a record read from a file
is whole. A copy of a held Version which arrives with more Notarisations, after crossing another Perimeter, is stored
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
- **The clock** MUST be set, by SNTP, before anything is put, since a record's Version Time and the Journal's hours come
  from it.
- **Logging** is with the `log` macros, never `println!`, which a device with no computer on its USB port cannot take.
- **FAT32** is the format a device's card is given, so that the card can be read in a computer; the card's controller
  levels wear, and the Journal's appends suit it.

### 4.7. State

`state.json` holds the layout's settings, the store's generation, the Journal's next number and what compaction has
reached; `format.json` holds the layout's version (Section 7). The high-water mark of the IDs a Node issues is not
state of the store but a record in the Node's own SC (bruce-id.md Section 8), so that it replicates and survives a
rebuild.

## 5. Blobs

A Blob, a bill's PDF say, is held beside the records, named by its ID, with a pointer in a Sequence (records.md
Section 5.2): a file in the file backend, an object in S3 beside DynamoDB. A Node with little room MAY decline Blobs
(replication.md Section 7.2).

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
in as new records, admitted like any other. The difficulty is the Key: a record is verified against a Key current at
its Version Time when a Node writes it as its own Author (protection.md Section 4.1), and a reading from 2024 has a
Version Time from before any Key existed.

The Domain is therefore founded with a **start date** no later than the oldest record to be brought in (domains.md
Section 2.4), so that the founding Node's Key, and its Serve on the Root SC, are in force from then. The application's
Node then writes each old record as its own Author, with the Version Time of the thing observed, signed with its own
Key, as it writes a new reading: no Notarisation, no Principal made for the import, and nothing which differs from a
record written today but its date. What captured the data first, a device's name and firmware, stays in the payload,
as it was. The import writes into new Sequences and leaves the old store as it was until the import is complete
(Section 7).

A start date gives a leaked Key of the founding Node a longer past in which it could sign a record and date it, back to
the start date rather than to the Founding. That is the exposure of any Key over its own life, no worse than a Notary's
Key, whose time is equally its own claim, and it is ended the same way, by rolling the Key.

## 9. Space used

A Node SHOULD say how much space each part of its store takes, as a tree which follows the hash keys: the Domain, each
Kind, each Sequence, each Volume, each level the total of those under it, so that what to clear can be chosen.
Compaction knows the size of each file it writes and records each Sequence's total as state of the store, which does
not replicate; a breakdown is then a read of those totals, and a full scan of the files is needed only to check them.

## 10. Changes from foundations.md and design.md

For checking against the masters, this document departs from them as follows:

- Paths are Canonical IDs, not hex, and directories are split by an ID's last two characters, not its first, since a
  Sequence's ID is a Type 1 ID whose leading characters are its Node's.
- A record's sort key ends with its Absolute ID, so a store keeps every Version and the ConflictResolutionPolicy
  chooses the head at read; design.md's version string and "newest version wins" at put are gone.
- Volumes are a Sequence's month, not a store's year.
- Notarisations are kept in the record's metadata on its line (records.md Section 11's open decision, settled here).
- The store's ID in `state.json` is replaced by the generation in the Node's record.
- A board without PSRAM fails cleanly rather than open a store.
- The DynamoDB table holds Lane entries and summaries as items of their own, not a secondary index.
- A store of the earlier design is brought in by founding the Domain with a start date before its oldest record and
  writing the records as the Node's own (Section 8).
- foundations.md Appendix A.2, directories on FAT, is Appendix A.1 here, updated for the new names.

## 11. Open decisions

- [ ] **The retention of kept hours**, three days recommended, and whether a Domain sets it.
- [ ] **Packing small Sequences** into shared files, if a Domain on a card ever has more than about 100,000 Sequences
      (Appendix A.1).
- [ ] **The local service**: its socket, its lock and how an application hands over to the next opener (Section 2).
- [ ] **A binary line format** in place of JSON lines, which was rejected on 13 November 2026 on the measurements, and
      should be reconsidered only with new ones.

## Appendix A. Background

### A.1. Directories on FAT

**The question.** A file store splits a Kind's Sequences into directories by two characters of their IDs. Is that
enough to keep directories small on an SD card, should the split be configurable, and does FAT have hard limits to
respect? Analysed 2 December 2026 as foundations.md Appendix A.2; revised 10 December 2026 for Canonical names and the
split by trailing characters.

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

**Which characters.** A Sequence's ID is a Type 1 ID: the Node's Base ID, then a Suffix of the generation and the
Journal's number. Its leading characters are the same for every Sequence one Node makes, so a split by them puts a
Node's Sequences in one directory. The last two characters are the low ten bits of the Journal's number when the
Descriptor was stored, which spread evenly.

**Clusters bite before entries do.** Every file and directory costs at least a cluster, 32 KB on a 32 GB FAT32 card. A
Sequence is a directory, a year, a month and a file, about four clusters. A family tree of 100,000 people would fill
13 GB of that card with nearly empty clusters before any directory was large; the remedy, if it comes, is packing
several Sequences into one file, as git packs loose objects, not a deeper split.

**Constraint.** The file store's layout is a per-store setting recorded in `state.json` when the store is made,
splitting by the last two characters of an ID by default, never a property of a Sequence or of the database; changing
it is a rebuild from a Replica. Directories are designed to hold hundreds of names, never more than a few thousand, on
FAT32. A Domain with more than a few hundred thousand Sequences on a card needs packing, a further layout setting.
