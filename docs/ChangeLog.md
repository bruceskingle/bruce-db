# ChangeLog

# Release 0.5.0

bruce-db's design, in `docs/`, built: Domains of Principals and Security Contexts, records signed by their Authors and
notarised by Trusted Nodes, Bruce IDs, and Nodes which replicate with one another.

## New

- **The record types,** `records`, generated from the schema in docs/record-types.md: the record and its signed
  texts, the System Entities, the Registry's records and the messages of Replication, each read and written as the JSON
  that document shows, with the types of its scalars in `scalars`, each read strictly in one form.
- **Records signed and notarised,** `record`: a submission, a Version of an Object, an Observation or an Exception, is
  a signed text, signed by its Author through a `Signer` and verified as its bytes are, never serialised again; its IDs
  are allocated by the writer's Node, and a Trusted Node's Notary checks the signature and the signing time and
  countersigns it. A stored record is checked from its bytes and the Keys alone: its Author's signature and its chain
  of Notarisations.
- **The Perimeter,** `perimeter`: what a Trusted Node checks when a record is submitted, in the design's order, against
  the records it holds: the record's form and place, its signature and signing time, its Author's Permissions in its SC,
  the rules of Attestations, Revocations, Delegations, Keys and Memberships, that its IDs lie in the Domain's Blocks,
  and its encryption and expiry. A record which passes is notarised and stored in one batch with the entries which list
  it in bruce-db's indexes; a contention found on the way is reported as a Domain Exception.
- **Founding,** `founding`: a Domain and its first Owner made in one operation on one Trusted Node, every record
  written by the founder and notarised by the founding Node: the founder's Keys, the Root, Public, Directory, Nodes and
  Exceptions SCs, the Domain's record, the founder's Principal and Membership, and the Node's own Principal, Key, SC
  and first sub-Block, each listed in its indexes. `Founding::private` founds one in a random private Block, for a
  trial or an application of one's own.
- **IDs,** `allocator` and `owned`: a Node issues the IDs of the sub-Blocks granted to it, reserving them in batches
  under a mark which is a record of its own, so that it survives a restart and a rebuilt store. The Domain's sub-Blocks
  are an Owned Sequence, which one Node, the sequencer, writes in order, granting a sub-Block to a Node which asks, so
  that no two Nodes are given the same IDs.
- **The directory, Delegations and Domain Exceptions,** `directory`, `delegation` and `exceptions`: what one Principal
  says of another, as Attestations with revocation lists and Blobs, verifiable by anyone holding them; an Actor's
  permission to write in its Subject's name; and the records of an Exception, whose state every Node works out alike.
- **A file backend,** `storage`: a Journal of an hour a file, compacted into each Sequence's files, one for records
  with no date and one a day, and kept for three days after for readers catching up; a Record Index from each Version
  ID to its record; a put which changes nothing for a record held, adds the Notarisations it lacks, and keeps the winner
  where records contend; batches put whole or not at all; and every line checksummed, a damaged one skipped and noted.
- **A Key Store,** `keystore`: a machine's private keys in one file protected by a passphrase, through Argon2id, the
  keys encrypted under AES-256-GCM in a COSE_Encrypt0 whose header cannot be altered, zeroised when it is locked;
  signing is done inside it, so an application never handles a signing key. A key made before its ID was known, as a
  machine joining a Domain makes one, can be kept under the ID it is given later.
- **Nodes,** `node`: a Trusted Node over its store, which issues IDs, tends itself, granting and asking for sub-Blocks
  and checking again records it could not yet verify, and replicates. It serves its feed, its Journal after a reader's
  Cursor, giving each reader only the records of SCs it may read and never what came from it, and pulls a peer's,
  holding aside what it cannot yet verify. A Node with no Cursor of a peer, or too far behind, makes a Full Copy, a
  page at a time, each Version with the IDs of those it superseded. Every request's cost is bounded, a page at most
  1,024 records and a Full Copy's page at most 4,096 reads, whatever is asked.
- **Held pulls,** `Node::changes_held` and `Pace`: a reader may ask a Node to hold its pull until there is something
  new, so that a record reaches it within a round trip of being stored, and nothing is read while nothing changes. How
  long to wait, and how often to ask, are the application's choice. A Node holds as many as it has room for, sixteen
  on a computer by default and none on a device, and answers the one held longest "come back later", with when, to
  make room; `Node::close` answers them all when the host stops.
- **Following changes,** `Node::follow`: an application on the Node's own machine follows a Sequence or an SC in its
  store, given each record as it arrives, reading only what is new.
- **The transport,** `transport`, and, with the `http` feature, a server and a client in `http`: each request signed
  by its asker's Key, over its method, its target, its time and, for a POST, its body; HTTP's `503` with `Retry-After`
  to come back later; a server answering requests side by side, at most 32 at once. A device's firmware serves the same
  requests with its own HTTP server.
- **Joining a Node,** `joining`, and, with the `mdns` feature, finding machines on the local network, `mdns`: a machine
  waiting to join advertises itself as `_bruce-db._tcp`; an Owner offers it the Domain, and one six-digit code, shown
  on both screens, made from the machine's key, a nonce it committed to and the offer, proves each to the other. The
  Owner's application then writes the Node's records and its sub-Block, the Owner confirms on the machine too, and the
  machine begins its store from the Founding's records, checked against a hash in the offer, and copies the Domain. A
  cancellation, which only the Owner may send, removes what was written.
- **A command line,** `bruce-db`, with the `cli` feature: founds a trial Registry Domain, a Key Store and a store in a
  new directory, and lists and checks a store's records.
- **The `chat` example,** a chat in the terminal between machines, each a Node of one Domain: founding, joining with
  `/scan` and `/add`, and messages carried by replication as they are written. How they travel, and what happens when
  machines go offline, is in docs/chat-app.md.
- **A browser,** in `browser/`, a desktop app, not published, for looking at a store: its Sequences, each record in
  full, its payload pretty-printed and as stored, and whether it checks.

## Changed

- **0.4.0's store and its Security Contexts are replaced** by the design above: `Store`, `Security`, their records and
  the `key` and `id` modules are gone, and a store written by 0.4.0 is not read: an application using 0.4.0 moves its
  data across itself.

# Release 0.4.0

## New

- **The full copy,** `Store::copy`, for a peer further behind than the journal kept, e.g. a new device: a page at a
  time of the DataSets' files, every record once, with a `CopyToken` the peer passes back for the next page, then
  `CopyPage::Done` with the cursor to catch up from with the change feed, which brings what changed while it copied.
  A copy which outlasts the journal kept, or is of a store since replaced, answers `CopyPage::Expired`, and is started
  again.
- **Security Contexts, the first parts,** `security`, see the design's "Security Contexts and Principals": a domain,
  `Founding`, the root SC, whose ID is made from its founder's first key, which is the store's domain; principals, users
  and systems, `NewPrincipal`, `PrincipalSecret` and `PrincipalRecord`, each a DataSet of its domain, admitted by an
  Admin of it, with its keys, `KeyRecord`, each an Ed25519 signing key and an X25519 key exchange key, committing to
  the next, and valid until its `until`, and what is said of it, `DirectoryRecord`, e.g. its name; SCs, `ScRecord`,
  joined into a graph by membership, `MemberRecord`, Admin, Write or Read, each change a record of its own, signed by
  an Admin; delegations, `DelegationRecord`, by which an actor acts for its subject while the subject is away, up to
  Write; `Security::load`, which works out each principal's role, the best of its paths through the graph, from the
  store's records, judged in the order they were signed, so that a removal is not undone and two memberships never
  make each other valid; `sign_request`, `sign_request_for` and `Security::check_request`, for requests signed by
  their subject and actor, and `Security::role_for`, what such a request may do; and `Security::sees_security_records`
  and `is_security_data_set`, for a node to give the security records only to those entitled to them. A security
  record's version is when it was signed. The DataSets of principals and of what is said of them are split on disk by
  their IDs' first two hex characters.
- **A gap in the journal kept is found,** e.g. an hour lost from a failing SD card: a peer whose catch-up would cross
  it is told it is too far behind, and copies instead, rather than missing the changes in it without knowing.

## Improved

- The change feed, `Store::changes`, answers `Feed::TooFarBehind` for a cursor older than the journal kept, rather
  than reading every DataSet's file to find the changes after it, which took minutes on a device for its first page.
  It returns `Feed::Next` with the cursor otherwise. This changes its signature: callers make a full copy when they are
  too far behind.
- "Site" is now "domain" throughout, as in the design: `Store::domain`, `Store::copy_domain` and `key::domain_of`
  replace `site`, `copy_site` and `site_of`. A store's files are unchanged.

## Fixed

- **A record whose line is damaged on the disk is missing,** not an error, even when the store had read the line
  before it was damaged, and compaction goes on without it, rather than failing until the hour is deleted. The same
  version of the record put again, e.g. sent by a peer, is stored in its place, so that a peer's copy repairs it.

# Release 0.3.0

## New

- The journal is written a file an hour, e.g. `journal/2026-11-04T07.jsonl`, rather than a day, and
  `compact_through(time)` compacts the hours which ended by then, so that a device can compact a little at a time.
  A store written by an earlier version is read as it is, its daily files before their days' hours, and marked as
  format 2, which earlier versions refuse.
- Compacted hours of the journal are kept, in `journal/kept/`, for three days, or as long as `set_retention` says, so
  that a peer up to that far behind catches up from them quickly, rather than from the DataSets' files.
- Each line written ends with a CRC32 of its text, `"c"`, so that a line damaged on the disk, e.g. by a failing SD
  card, is found even when it is still JSON. A damaged or unreadable line is skipped, and logged, rather than stopping
  the store from opening; lines written before have no checksum and are taken as they are.

## Improved

- Catching up from a sequence number behind compaction, beyond the kept hours, remembers which compacted files hold
  which sequence numbers, so that only the first page is slow, not every page.
- Compaction appends to a DataSet's file when the new records sort after its last, rather than rewriting it.
- A query for a range of sort keys seeks to the range's start in a DataSet's file, rather than reading it from the
  beginning.
- Lines are checked with a table-driven CRC32, so checking every line read costs little.

# Release 0.2.1

## Fixed

- Syncing the store, after puts which were not synced one by one, failed on Windows with "Access is denied", as each
  journal file was opened read-only to be synced.

# Release 0.2.0

## New

- How long opening a store and compacting it took is logged at info, with the lines, records and files involved, and
  so is any reading of the journal which takes over a second, so that an application can see where its time goes.

## Improved

- Compaction streams each file's records from the journal's index, a line at a time, rather than listing every record
  of the days it folds first, so that a device can compact several days of journal without running out of memory.
- Reading the journal's lines on a device keeps its buffer from one line to the next, rather than throwing it away,
  which made compaction several times slower there.
- The design, docs/design.md, describes the store for any application, with a new section on using the crate: opening,
  scheduling compaction, bulk loads, logging, and what a device needs.

## Fixed

- Compaction failed on ESP-IDF's FAT, where a file cannot be renamed onto one which exists: the old file is now moved
  aside first, and put back when the file is next read if a crash came between.
- Compaction failed with too many open files on a device whose FAT allows only a few at once.

# Release 0.1.0

## New

- The record model, hashed IDs, the file backend with its journal and compaction, the change feed for replication,
  the store's ID, and blobs, for computers and for ESP32-S3 devices with PSRAM.
