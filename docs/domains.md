# Domains, Principals and Security Contexts

## 1. Introduction

### 1.1. Purpose and scope

This document specifies the three things access control in bruce-db is made of: the Domain, the realm within which
validity is decided; the Principal, an actor the Domain knows; and the Security Context, the set of Principals which may
act on a set of records. It says how a Domain is identified and founded, the Rules which hold in every Domain and the
Policies a Domain adds for itself, what a Principal is and how one acts for another, what the Permissions are and how
they flow between Security Contexts, how oversight is given, and which indexes a Domain keeps of its own Entities.

It does not specify how a record enters a Domain, which is [perimeters.md](perimeters.md); how two Domains come to trust
one another, which is [peering.md](peering.md); or the keys a Security Context's members hold and how its records are
protected, which is for the Protection document. It supersedes Sections 2.3, 2.4, 5, 6, 9 and 12.5 of
foundations.md, and Section 2.6 of it in so far as that concerns Foreign Members.

### 1.2. Conventions

MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119. Terms in capitals are defined in the [glossary](glossary.md).
Every identifier is a Bruce ID, as [bruce-id.md] specifies, held in one fixed-width form wherever it is stored
(bruce-id.md Section 3.3); Type 0 IDs in examples are written in the Short form. Where this document says "SC" it means
Security Context.

## 2. Domains

### 2.1. What a Domain is

A Domain is one owner's realm: a person, a household or an organisation, and the data it holds for one or more
applications. It is the unit of ownership, of Policy, of backup, of export and deletion and, on DynamoDB, of
partitioning, its ID being the first part of every hash key ([records.md](records.md) Section 8). Validity is decided
within a Domain: a record is valid in a Domain because one of that Domain's Trusted Nodes admitted it, and a Node acts
only on records its own Domain has notarised.

A Domain is not an application. It MAY hold the data of one application or many, and an owner MAY keep a single Domain
for everything or a Domain for each application, or any combination, as it chooses. Nor is it a place: a house, its
test copy and its offline copies are all one owner's, so all can be in one Domain.

### 2.2. The Domain's identifier and its Blocks

A Domain holds a Block of the Bruce ID address space, and every identifier it issues lies in that Block. A Domain which
wants its identifiers to be traceable to it holds a Global Block, allocated through the Registry, whose Holder is the
Domain's Owners (bruce-id.md Section 7); a Domain which does not holds a Private range, which it assigns to itself by
choosing a random Prefix (bruce-id.md Section 6.2). The two differ only in what can be proved: a Global ID can be traced
to its Holder by anyone with the Registry, a Private ID cannot, and a Domain under a Private range is known to another
Domain only through a Peering.

The Domain's own ID is a Type 0 ID in its Block, allocated at Founding before anything else. By convention it is the
Block's first ID, the Prefix followed by zeros, so that the Domain is found from its Block and the Block from the
Domain; the Block's second ID, the Prefix followed by zeros and a final `1`, is the founding Owner's Principal; its
third, ending in `2`, is the Root SC (Sections 2.3 and 2.4); its fourth, ending in `3`, the Public SC (Section 4.9); its
fifth, ending in `4`, the Root SC's Domain Exceptions Sequence (exceptions.md Section 3.1); its sixth, ending in `5`,
the founding Owner's own SC (Section 3.3); its seventh to tenth, ending in `6` to `9`, the Directory SC, the Nodes SC,
the Exceptions SC and the Exceptions SC's Domain Exceptions Sequence (Section 6); and its eleventh and twelfth, ending
in `A` and `B`, the Domain's sub-Blocks and their Proposals (below). The Registry Domain shows the convention:
`1-000-000-000` to `1-000-000-00B`. These lie in the Block's first sub-Block, its Prefix followed by zeros, which is
kept for them and never granted to a Node.

A Domain sub-allocates its Block to the Nodes which write, its Trusted Nodes and its Client Nodes (perimeters.md Section
3), each of which issues IDs from sub-Blocks of its own, so that no two Nodes of the Domain can issue the same ID
without any coordination between them, and a Client Node can write offline (records.md Section 4.5). Which Node holds
which sub-Block is recorded in the **Domain's sub-Blocks**, an Owned Sequence in the Nodes SC (records.md Section 7),
whose Versions, the **grants**, each grant a Prefix to a Node or withdraw one, in one order which every Trusted Node
reads: a Perimeter admits a record from its own Domain only if the Base ID of its Absolute ID lies in a sub-Block
granted to a Node and not withdrawn. Its Owning Principal and its sequencer, the one Trusted Node which admits its
Versions, are the founding Node, so that a sub-Block is never granted twice. A Node spends its sub-Blocks on the
Entities it makes; its Versions take Type 1 Version IDs, a Base ID of its own with an Index it allocates (records.md
Section 2.1), so that a sub-Block of a few thousand IDs lasts most Nodes their lives. A Domain with one Trusted Node MAY
give it the whole Block, less its first sub-Block. Sub-allocation within a Domain is the Domain's own affair and is
never recorded in the Registry, which records Holders and nothing below them.

A Domain is meant to have several Nodes replicating it, its Trusted Nodes and its capture devices, say, so that a Node
which is lost is replaced by a new one filled from the others. A Domain with a single Node is vulnerable to losing data:
if its store is lost, so is whatever it held that no Replica or Client holds. Such a Domain can, though, simply be
restored from a backup under the Node it was, since the IDs it would issue again named only records lost with the store,
provided no copy of them went elsewhere: to a peer Domain through a Peering, or to a Client which holds IDs it was given
and has not used.

Running out is rare but real, so the lifecycle of a Block is complete, and every step of it is a record:

- **Granting a sub-Block** is a Version in the Domain's sub-Blocks, at the next position after its head, which only its
  sequencer admits; the Perimeter refuses a grant of a Prefix outside the Domain's Blocks, within a Block's first
  sub-Block, or overlapping one held. A Node MUST NOT issue from a sub-Block before its grant is admitted. A Client Node
  is granted one when it is enrolled, which is the one time it must reach a Trusted Node before it can write.
- - **A lost Node is replaced, never restored.** A store restored from a backup or rebuilt lacks whatever its Node
  issued after the copy it came from, and its ID marks may be behind (bruce-id.md Section 8), so it comes back as a new
  Node, with a Principal, Keys and a sub-Block of its own, granted as any is, and fills itself by Replication. The old
  Node's sub-Block is withdrawn by a new Version of its record, after which the Perimeter admits nothing new under it
  (perimeters.md Section 4.1).
- **A Node that needs more** asks when half of what its sub-Blocks hold is spent, and issues from the new one only once
  the old are used up, so that the grant has the other half's time to reach every Node. A Node which is the sequencer
  grants itself the next free sub-Block, as long as its first; any other writes a sub-Block request, a Proposal to the
  Domain's sub-Blocks (records.md Section 7), which the sequencer answers with a grant citing it. A request is the
  Node's own, for itself, or an Owner's, an Admin of the Root SC, for a Node being added (Section 2.7); the sequencer
  grants only to a Node which holds Write in the Nodes SC, so that a request left by a Node removed is never granted. The decider is
  bruce-db's own code on the sequencer, so nobody is asked; an enterprise MAY put a person in its place. The sequencer
  must be running for a sub-Block to be granted (Section 8). Each Node does this in its upkeep, which its host runs on a
  timer: the sequencer answers the requests waiting, and a Node asks only while it has no request of its own waiting. A
  Node whose sub-Blocks are all used up still starts, issuing nothing until its grant arrives.
- **A Domain that needs more** asks the Registry to widen its Block within its Reservation (bruce-id.md Section 7.2)
  when half is used, which an Owner does, since the Registry's process requires a person; or, under a Private range,
  chooses a further Prefix. Either way the Domain first announces to its peers that it is seeking the range, and
  announces it again as held once it has it; the new Block is a new Version of the Domain record, and nothing is issued
  from it before that Version is admitted and announced.
- **Peers check and answer.** A peer Domain holds the Blocks of its own Domain and of every Domain it peers with. It
  answers an announced Global Block by checking it against its copy of the Registry, and an announced Private Prefix
  against every Prefix it holds, refusing one which lies within or contains another's, since admitting records from two
  Domains under one Prefix would put them under one hash key. A refusal of a Private Prefix means the Domain chooses
  again; only a peer of both Domains can see such a clash, which is why the announcement comes before any ID is issued.
- **Announcements and answers** are records in the Peering Security Context (Section 4.8), so that they are notarised,
  overseen and replicated like everything else. Because they travel on their own Lane, a data record can overtake them,
  and a peer meeting an ID in a range it does not know holds the record and refreshes, as bruce-id.md Section 9.2 says,
  rather than refusing it.

### 2.3. The Domain record and the Root SC

A Domain has a Root SC: the SC of which every other SC in the Domain is in effect a member, by Rule 1. The Root SC is an
ordinary SC with a record of its own (Section 4.1), listed in the Domain's SCs index like any other, and it names the
CipherSuite which the Domain's own records follow, the Domain record among them. The Domain's record is a record in the
Root SC, and it states:

- the Domain's ID and the Block or Blocks it holds;
- the Root SC, by ID;
- the Domain's public endpoints, such as the Replicas through which other Domains reach it under a Peering;
- the Bindings in force (Section 5), or references to them.

The Domain record names the Root SC and the Root SC's record names its Domain, each by an ID allocated before either is
written, so neither has to come first. A Domain has no Keys of its own. Its authority is its Admins', and its record is
signed, as every record is, by the Principal who wrote it: the founder at Founding, and thereafter an Owner, since
changing a record in the Root SC is Admin on the Root SC.

### 2.4. Founding

Founding makes a Domain and its first Owner in one operation, on one Trusted Node: the founder's Keys first, then the
Domain's ID, the Block's first, and the Root SC's, its third, then the Root SC's record, then the Domain's record naming
it, then the founder's Principal, the Block's second ID, in the Domain with its Membership as Admin of the Root SC and
its own SC, the Block's sixth ID (Section 3.3), and the Node's own Principal, SC and record. The founding Node notarises
all of it. Every Domain is founded; a copy, a demonstration or a test is founded too, by a throwaway founder whose Key
is kept with it. There is no unfounded state. The Founding also makes the Domain's Public SC (Section 4.9), which the
Domain's record names, and the founder's and the founding Node's public records are in it, among them the founder's
DirectoryInfo, with the name the founder gave, and the founder's statement naming the Node (Section 3.6). It makes the
Directory, Nodes and Exceptions SCs, which keep what is Domain-wide out of the Root SC (Section 6), with the Node a
member of the Nodes SC, and in the Nodes SC the Domain's sub-Blocks and their Proposals, whose first Version, written by
the Node, grants it its sub-Block (Section 2.2). Beside each record which an index lists by an IndexEntry (Section 6),
the founding Node writes the entry straight after it, as its Author, as the Perimeter does later: the seven SCs in the
Domain's SCs, the founder and the Node in the Domain's Principals, the two sub-Block Sequences in the Nodes SC's
Sequences, and the reverse entries of the founder's and the Node's Memberships, sixteen in all, with the sub-Block's
ninth to 24th IDs. The Node issues every ID it gives out from its sub-Block in order, under a high-water mark
(bruce-id.md Section 8): the Founding's IDs are fixed by design, and the Node claims each in turn from its counter, so
that its first ID mark, its reservation of the sub-Block's first 128 IDs, written at the end of the Founding, covers
them. With it is the mark of the first 128 Type 1 IDs it allocates under its own Base ID, for later Versions (records.md
Section 2.6), so that a running Node finds both. The Node stores the Founding as one batch (backends.md Section 4.2),
whole or not at all.

Every record written in the Founding is in force from the time it was admitted, as every later record is (perimeters.md
Section 4.1), so that no Key is ever current before it was made. Data kept before the Domain existed is brought in as
new records, signed now, with the time of what they record in their IDs and sort keys (backends.md Section 8).

### 2.5. The Rules

The Rules are the properties bruce-db makes true in every Domain, which no Policy can change:

1. A Permission held on the Root SC is held on every SC in the Domain. Admin on the Root SC is what Owner means; Read on
   the Root SC is permission to read everything; Replicate on the Root SC makes a Domain Replica; Serve on the Root SC
   makes a Trusted Node.
2. The Root SC MUST always have at least one Admin. A Membership record which would leave it without one is invalid,
   and a Perimeter MUST refuse it.
3. Every Principal is contained in exactly one Domain, named in its record.
4. Every Object is in exactly one SC, through its Sequence, and a Sequence's SC is permanent (records.md Section 5.5).
5. Every Node keeps a Record Index of the records it holds, which MAY leave out Observations, MUST NOT issue an ID it
   holds, and MUST NOT admit a record whose ID it holds with different content, unless the record declares under its
   Author's signature that it re-encrypts the one held; a duplicate ID found at any time is a Domain Exception, never
   resolved by dropping a record (records.md Section 2.7, exceptions.md Sections 2.3 and 5).
6. A Client talks only to its own Domain's Trusted Nodes: its reads of another Domain's SCs, and its writes into them,
   pass through its own Domain's Perimeter (peering.md Section 7.2).
7. Every Principal of a Domain holds Read in the Domain's Public SC, and Write to its own public records there, without
   a Membership record (Section 4.9).

Nothing else is a Rule. In particular, the Owners' sight of their Domain is a choice: a household gives its Owner Read
on the Root SC; an enterprise whose Owners should have power but not visibility does not; and a function which must see
everything is an SC with Read on the Root SC (Section 4.6). Owners are subject to the Domain's Bindings like anyone
else: under a Binding of "unanimous to delete" with one Owner dead, nobody can delete, which is the Owners' own choice.

### 2.6. Several Domains or several top-level Security Contexts

Whether an organisation uses several Domains or several top-level SCs within one Domain is a governance choice. A
top-level SC shares its Domain's Owners, Bindings, Trusted Nodes and Replicas, and its Admins can be overruled by the
Owners. A separate Domain has its own of each and nobody above it, and shares only by Peering and Foreign Membership. A
group might use both: a Domain for each legal entity, and SCs for its divisions, with Chinese Walls between them.

### 2.7. Joining a Node

A machine becomes a Node of a Domain when an Owner adds it, from the Owner's own application, never by the machine
asking (decided with Bruce, 30 Dec 2026). The Owner sees the machines on the local network which are waiting to join a
Domain, so that two bruce-db systems on one network, two households' say, never meet: each machine joins the Domain of
whoever picks it, and the code below confirms it is the one meant. A machine somewhere else, a server in the cloud, is
added the same way from its address. To the Owner it is one operation in a modal dialog, which ends only when
everything the Owner's approval must do is done, leaving only time for the new Node to catch up:

1. **The machine waits.** A machine with no Domain, a capture device just flashed or a second computer running the
   application, makes its system Principal's Keys in its own Key Store, as a Device does (protection.md Section 4.5),
   advertises itself by mDNS as a bruce-db Node waiting to join (below), and waits. It shows no code yet: the code
   covers the offer too.
2. **The Owner picks it and offers it the Domain.** The Owner picks it from those waiting, or gives its address, and
   chooses what it is to be: a full Node of the Domain, a Trusted Node and Replica as every Smart Home machine is now,
   which is the default; a capture device; or a reader of some SCs only. Who may approve depends on that: an Owner, or
   an Admin of the Root SC, for a full Node; an Admin of each SC for a reader of it. The Owner's application asks the
   machine for its public key and a commitment to a fresh nonce, gives the Node its IDs, and sends it the **offer**: the
   Domain's ID and name, the Owner and the Key the Owner signs with, the Node's Principal and Key IDs, the addresses of
   the Trusted Nodes it is to fetch from and a hash of the Founding's records. The machine answers with the nonce, and
   both show a **code** of six digits, a hash of the machine's public key, the nonce and the offer as it was sent: the
   machine on its screen, or in its log or command line if it has none, and as a QR code where it can. The Owner checks
   that the two match, by eye by default or by scanning the QR code. One comparison proves both ways (decided with
   Bruce, 31 Dec 2026): the machine to the Owner, since a machine with another key shows another code, and the offer to
   the machine, since an offer changed on the way, or sent by someone other than the Owner, gives another code. The
   commitment, made before any offer, is what makes the code hard to forge: whoever sends an offer has fixed it before
   learning the nonce, so cannot try offer after offer until six digits match. A nonce is revealed once; after a refusal
   or a cancellation the machine makes a new one. Nothing is written before the codes match.
3. **The Owner's application writes the Node** and a Trusted Node admits it, signed by the Owner's Device Keys, since
   adding a Node is the Owner's act: the Node's system Principal, its Keys, its own SC naming it (Section 3.3), its
   record in the Domain's Nodes index, its Memberships, of the Nodes SC and of what was chosen, and a sub-Block request
   for it (Section 2.2), which goes in the joining records because giving the Node room to write is part of the Owner's
   approval, and because the Node, holding no IDs yet, could write it only by asking a Trusted Node for one (decided
   with Bruce, 30 Dec 2026). Once running, a Node asks for more itself, as any does. The Node is named by the Owner's
   statement of its name in the Public SC's directory, as the founding Node is, and its record in the Domain's Nodes
   gives the address it was reached at. The records are admitted one at a time, since the Perimeter admits one
   submission at a time; one which is refused part way leaves what was admitted, which the Owner's application removes
   as cancelling does, so that the Owner never sees a Node half added. The Owner's Device wraps for the Node the keys of
   the encrypted SCs it may read (protection.md Section 4), never another Node.
4. **The machine joins.** The Owner confirms on the machine too, as Bluetooth pairing does: a tap on its touch screen, a
   press of a button on a board without one, or `y` at a server's command line (decided with Bruce, 30 Dec 2026). The
   machine accepts only the offer whose code it showed: one withdrawn while its user read it, and another sent
   meanwhile, is never confirmed by an answer meant for the first. Once confirmed it asks a Trusted Node for its first
   records, again until the Owner's application has written them, since the user may confirm on the machine before the
   Owner does on their own screen. It checks the Founding against the hash in the offer, which is its root of trust,
   from which it checks the rest, beginning with its own records. What it is given is the Founding's Objects at their
   current Versions, but for the founding Node's ID marks, which change as it issues IDs and which no other Node needs;
   the hash is SHA-256 of their submissions, each framed by its length, in the order of their IDs, so that the Owner's
   Node and the machine work it out alike, and the Notarisations on them are checked by their signatures. The machine
   then writes its own first ID mark, of the Indexes it allocates, so that its store opens as any Node's does.
5. **The sequencer grants the sub-Block** (Section 2.2), and the machine sees the grant, after which it may write.
6. **The dialog closes** once the machine has begun its Full Copy (replication.md Section 5): it is a Node of the
   Domain and the rest is catching up, which the application shows with the Domain's other Nodes, its progress and
   then how far behind it is.

The dialog shows each step as it happens and, while it waits, what it waits for, the machine, a Trusted Node or the
sequencer, by name, since the sub-Block is granted only while the sequencer is running. It has a **Cancel** button
throughout. Before the records of step 3 are admitted, cancelling writes nothing: the Owner's application tells the
machine to forget the offer, a request only the Owner the offer named may make, signed with the Key the offer gave, and
the machine makes a new nonce and waits again. After it, the records cannot be taken back, so cancelling removes the
Node as any Node is removed: a new Version of its record withdrawing its sub-Block, granted or not, and the end of its
Memberships, after which the Perimeter admits nothing it signs (perimeters.md Section 4.1). The Owner is warned before
it is done, not told after: the dialog says that part of the work is complete, lists what was done, and says that
cancelling now deletes it, with a choice to go on deleting or to carry on joining; while it deletes it shows each step,
as joining did. The Node stays in the Domain's history as one which never served. A machine which cannot be reached to
be told is shut out all the same.

A Node advertises itself by DNS-SD over mDNS as the service `_bruce-db._tcp`, whatever machine it is on, a device's
board or a computer, beside any service its platform advertises, such as Smart Home's boards' `_bruce-device._tcp`, at
the port its HTTP server serves bruce-db on (replication.md Section 3.5). Its TXT record says `state=waiting` while it
waits to join, with the name it would be known by, and `state=joined` with `domain=<Domain ID>` once it has, so that an
application lists the machines waiting to join, and those of its own Domain, as they appear. Nothing in it is trusted:
the code the Owner checks is worked out from the public key, the nonce and the offer exchanged over the connection,
never from the TXT record. A Node MAY advertise the same facts under `_http._tcp` too, as Smart Home's boards do, which is cheap
and helps only where routers between networks pass the common types alone; the household's router has passed all mDNS
between its networks since December 2026, so nothing depends on it.

The requests are HTTP, as replication's are (replication.md Section 3.5), on the server and port the machine serves
bruce-db on once it has joined. A request which changes something is a POST with a body, and where it is signed, the
signature covers the body too. The waiting machine answers, unsigned, since it has no Domain yet, `GET
/bruce-db/v1/join` with its name, public key and the commitment to its nonce; `POST /join/offer`, the offer's JSON,
which it takes only while waiting, or after a refusal, and answers with its nonce; `GET /join/progress`, where it has
got to, which the dialog polls: confirming, refused, asking for its first records, copying with or without its
sub-Block, or failed; and `POST /join/forget`, signed by the Key the offer named the Owner's, after which it makes a new
nonce and waits again. Once it has joined it answers the same requests beside its Node's, so that the dialog sees it
copy. A Trusted Node answers the new Node's `GET /bruce-db/v1/<Domain ID>/joining`, signed by the Key the Owner's
application admitted for it, with the Founding's records and its own. A machine joins as a full Node or as a reader of
the SCs chosen; a capture device joins as a full Node until what sets it apart is decided. bruce-db gives both sides,
`bruce_db::joining`, with `joining::handle` answering a machine's requests as it waits and once it has joined, and the
`mdns` feature advertises and browses on a computer; its `chat` example, a chat in the terminal between machines, is the
first application to use them, with `/scan` to list the machines waiting and `/add` to add one by its number or by its
address.

A machine whose store is wiped, by reflashing with its storage erased or by restoring a backup, comes back as a new
Node and is added again: a lost Node is replaced, never restored (Section 2.2). The application says so where it
matters, when a machine the Domain knew asks to join again, rather than leaving the Owner to wonder why.

## 3. Principals

### 3.1. What a Principal is

A Principal is an actor, contained in exactly one Domain. Its PrincipalType is **user**, a person; **system**, a
program: a device, an installation of an application, or a service; or **authority**, a body in whose name others act,
such as a corporation, its treasury or a professional body's register; and nothing else. What sort of system or
authority a Principal is, a device or an application, a treasury or a register, is said of it in its records, not part
of its type.

An authority holds no Keys and signs nothing: a Perimeter refuses a Key for one. It acts only through Actors, the people
and machines holding its Delegations (Section 3.4), so that what is written in its name is always signed by someone in
particular, and survives them: a mandate a treasurer signed for the treasury is the treasury's after the treasurer has
gone. Its Delegations are written by those who govern it, the Admins of its own SC (Section 3.3), or an Owner.

A Principal is not an application. A user Principal is a person acting within one Domain, and may be used by every
application which keeps data in that Domain: one Principal in a household's Domain serves every application its owner
runs there, from each of the person's computers and phones, its Devices, each holding Keys of the Principal's own
(Section 3.2). Each Node, a machine which keeps a store, and each device has a system Principal in the Domain which
owns it: a device in its household's, an installation in its user's. A person's computer therefore has two identities:
the user Principal's Device Keys sign what the person does on it, and the Node's system Principal signs what the
machine does on its own account, polling, replicating and notarising, so that nothing the machine does unattended is
put in the person's name. A phone which only acts for its user keeps no store and has no system Principal. An
installation reading another Domain's data has no Principal there; it is a Client, acting for its user, who is a
Foreign Member (Section 3.5).

A person is therefore represented by as many Principals as there are Domains in which they act, by Rule 3. A person who
keeps several Domains has a Principal in each. An employee of an enterprise is a Principal in the enterprise's Domain,
distinct from the Principal they are in their own, with Keys of its own. An enterprise MUST use a Principal of its own
Domain for what a person does as its agent, since that is the Principal its Policies, its Delegations and its audit
trail govern; it MAY nevertheless refer to the person's personal Principal where the subject is the enterprise's
relationship with the person rather than the person's acts for it, as a human resources record naming an employee's own
Principal does. Whether anything links a person's Principals is the person's and the enterprises' choice, not
bruce-db's: it links nothing of its own accord.

### 3.2. Keys

A Key is a key pair belonging to a Principal, recorded in the Domain's Public SC with its own ID, for one CipherSuite,
whose scheme it is: a Principal holds Keys for each suite it acts under, since a record in an SC is signed by a Key of
that SC's suite, and a wrap for a member of an encrypted SC is under a Key of that SC's suite (protection.md Section 4).
A user Principal has a current signing Key and a current wrapping Key for each suite on each of its **Devices**, the
person's computers and phones, each recorded by a Device record, and MAY have a Recovery Key, derived from a seed kept
on paper, which survives the loss of every Device (protection.md Sections 4.4 and 4.5). A system Principal has one
current Key for each suite and use. A private key is made on its machine and never leaves it. A Key is rolled when it is
replaced by a new one, and the record of the roll is signed by the old Key, so that a chain of Keys leads from a
Device's first Key to its current one; a lost Device is revoked, with its Keys, by the user's other Devices. A signature
names the Key which made it by ID, never by its bytes. A Key chooses no algorithm: the suite it names does, and its
public key is a list of the suite's components (protection.md Section 4.3). A Principal's Keys are how it is
authenticated everywhere, in its own Domain and in another's under a Peering (peering.md Section 4.1); Shared Secret,
where a Peering adds it, protects the hop and replaces no signature.

### 3.3. The Principal's SC

Every Principal has an SC of its own, an ordinary SC with an ID of its own, made with the Principal and named in its
record, holding the Principal's Memberships as the reverse of the SCs' Memberships, and whatever the Principal keeps for
itself. The SC's record names the Principal too, fixed when it is made, and the Perimeter admits it only if the
Principal's record names the SC, so that what is kept there for the Principal, its reverse entries and a Node's ID
marks, is found from the SC, as a Full Copy finds it (replication.md Section 5.2). The Principal holds Admin, Read and
Write in it by an ordinary Membership, written when the SC is made, so that
the SCs it makes under it are its own (Section 4.1); an authority's governors hold Admin there (Section 3.1), and a Node
keeps in its own the high-water mark of the IDs it issues (backends.md Section 4). Being ordinary, it is configured as
any SC is: it MAY be encrypted, though the Memberships' reverse entries, which the Perimeter writes, are System Entities
in the clear. The Domain's Serve and Replicate Nodes hold it by Rule 1. Its Memberships are not served outside the
Domain, since they would show which SCs the Principal is in and so where a Chinese Wall runs. An earlier version of this
document made it a Rule that every Principal had an SC identified by the Principal's own ID, in which it held Read and
Write without a Membership, which gave the Principal's record and the SC's record one ID once the public records had
moved to the Public SC.

A Principal's **public records**, its record, its Devices, its Keys, signing and wrapping, the Delegations it has
granted and its DirectoryInfo for the Domain (Section 3.6), are in the Domain's Public SC (Section 4.9), where every
Principal of the Domain reads them (Rule 7), so that any Client can verify a colleague's signature, and from which they
cross to each peer Domain to which the Principal is exported (peering.md Sections 4.1 and 7.1). The Principal writes its
own; an Owner changes its record, to revoke it say, by Admin on the Root SC. An earlier version of this document kept
them in the Principal's own SC, whose record was the Principal's record.

### 3.4. Actor, Subject and Delegation

An operation is performed by its Actor, the Principal executing it, on behalf of its Subject, the Principal whose
authority is used. A request names both. When a person acts, on any of their Devices, the application signs with the
Key of that Device, which is the person's own, and no Delegation is involved: the Device is named as Actor beside the
Author for the audit trail, since it is what the Perimeter talked to, and nothing rests on it. What a machine does
on its own account, polling, replicating, notarising, its Node does as itself, both Actor and Subject, as a device
does. A Delegation is needed where the Actor is not the Subject: for a machine acting in a person's name while the
person is away or did not approve the action, as when an application carries out later a change its user scheduled;
and for a person or a machine acting for an authority (Section 3.1), which never signs. Then the Actor alone signs, and
names itself as Actor; the Author is the Subject. The `actor` field therefore says one of two things, told apart by
whose Key signed: the Device the Author wrote from, recorded and not checked, where the Author signed; or the Principal
which signed in the Author's name, checked against its Delegation, where it did.

A Delegation is one of the Subject's public records (Section 3.3), which permits a named Actor to act for it with a
named set of Permissions, which MUST NOT include Admin, in the SCs it names, or in every SC the Subject is in where it
names none. A person's or a system's Delegation is written by the Subject, or by an Owner; an authority's, by an Admin
of the authority's SC or an Owner. It ends when it is revoked or when the Subject's Membership in the SC concerned ends,
whichever is first. Its Object ID is the Compound ID of the Subject and the Actor (records.md Section 2.2), so a Subject
has one Delegation to each Actor, changed and revoked by new Versions. The Perimeter admits a write signed by an Actor
only under a Delegation from its Author in force for the SC, and its Notarisation names the Actor and the Delegation's
Version (perimeters.md Section 4.1), so that a reader in any Domain takes the Actor's signature as the Author's on the
Notary's word, without holding the Delegation. A write admitted under a Delegation stays valid when the Delegation
ends, as a contract does when its signatory leaves; the Subject withdraws or revokes what it no longer stands by.

### 3.5. Foreign Members

A member of an SC which is a Principal of another Domain is a Foreign Member. Any SC MAY hold one; what is special is
the member, not the SC, and whether an SC may hold one is said by a Binding of the Foreign Members Policy (Section 5),
inherited down the SC tree and allowed where nothing is bound. The Membership record names the Principal's ID and its
Domain's ID, which the ID itself does not reveal, and is valid only while a Peering with that Domain is in force which
covers the SC. The Foreign Member is authenticated by its signature, against the Keys its public records give, which
replicate under the Peering (peering.md Section 4.1), and its own Domain decides whether it may be a member of another
Domain's SCs at all (peering.md Section 7.1). A record a Foreign Member writes into an SC of the holding Domain is the
holding Domain's, under its ID in the hash key (peering.md Section 7.2); the Foreign Member's other records, its public
records among them, are its own Domain's, and the holding Domain keeps the copies the Peering brings it under that
Domain's ID, so that a Node tells its own records from copies by the first part of the key.

### 3.6. The directory: DirectoryInfo and attestations

What is said about a Principal is an **Attestation**: a record by its Author, the **issuer**, about a Principal, its
**subject**, kept in an SC's **directory**, an index of the Kind `directory` (Section 6), at the sort key of its
subject, its issuer and the issuer's **label** for it, such as `friends`. The subject of an Attestation is the Principal
it is about, as the Subject of an action is the Principal in whose name it is taken (Section 3.4): the two are of
different things and do not meet. The SC is the Attestation's audience: who reads it is who may read the SC, and since a
record's SC is fixed by its signature (Rule 4), an Attestation for another audience is another record in another SC. It
is dated by its signing time, which is when the issuer made it, and only the issuer writes its Versions, withdrawing it,
where it still can, by a Version saying so.

An Attestation says what it says as **claims**, each a claim name, an ID (bruce-id.md Section 6.5), and a value, written
as the document it was read from writes it, or as the issuer writes it where none did; a code names the system it is in,
such as ICAO 9303's `GBR` or ISO 3166-2's `US-CA`. It cites the Policy which says what the issuer did to make it
(Section 5.1), and lists the **documents checked**: each a document Policy, which says what kind of document it is and
what it holds, the jurisdiction which issued it as a code in the system the document uses, the issuing authority as
printed, such as `Woking Borough Council`, and the dates from and until which the document is valid, where it has them.
An issuer MAY add a date after which the Attestation is not to be relied on, as an employer reissuing its staff's passes
yearly might, which is the issuer's own assertion, separate from the documents' dates and from the record's expiry,
which deletes it. An Attestation MAY carry images, as Blobs bound by the digests of their bytes, and the issuer's
standing whole, with its Notarisations, as its **basis**, such as a professional body's attestation of the issuer. It
carries no Keys: a Key which came with the record would be the issuer's Domain's word for itself, and would show only
that whoever made the record held it, not who they are.

There are four uses:

- **DirectoryInfo** is an Attestation by a Principal about itself: what it tells one audience about itself. A Principal
  makes as many as it has audiences, with different claims in each: a name and an email address in the Public SC, which
  every Principal of the Domain reads and which crosses to peers with its other public records (Section 3.3, peering.md
  Section 4.1); a nickname and a phone number in a family's SC; a job title in a team's. The Perimeter admits a
  DirectoryInfo from its subject into any SC in which it holds Write, and into the Public SC only from it, an Admin of
  the Public SC or an Owner (Section 4.9).
- **An attestation its subject holds** is one by another Principal, kept in an SC its subject controls, to help its
  subject, who decides who reads it. A solicitor checks Alice's identity in person against her passport and her driving
  licence, and makes a statement for each claim she may want to show on its own, since a statement is shown whole: her
  legal name, her date of birth, that she is over 18, her address, and that a photograph is of her, each citing the
  identity check's Policy and listing both documents; and, for each document, a statement carrying its image, citing
  the Policy for a copy of a document seen, with its number and what else it shows as claims. Checks made otherwise are
  statements of their own under their own Policies: a phone number which the solicitor rang and Alice answered, an
  email address to which the solicitor sent a code which Alice gave back. Alice makes an SC for each statement, or for
  the few she will always show together, since an SC is what is shared, encrypted, since they hold personal data
  (protection.md Section 6), and of which she is Admin; gives the solicitor Write in it, as a Foreign Member under a
  Peering where the solicitor is of another Domain (Section 3.5); and ends that Write once the statement is written. To
  prove her age to a shop she gives it Read in the SC holding the statement that she is over 18, and nothing else, and
  ends it when she chooses; she removes a statement by deleting its SC. The solicitor controls what it says, and keeps
  in their own Domain whatever record of it their profession requires. Sharing has the limit all sharing has: the shop
  keeps the copy it read (peering.md Section 8.2).
- **A statement in the issuer's own SC** is about a subject who need not be its member and has no part in it: a
  corporation's directory of its workers, issued by an authority (Section 3.1) and signed in its name by whoever keeps
  it, a professional body's register of those it has admitted, a list of those
  authorised for a purpose. It is the issuer's, entirely; what its subject may require of the issuer, to correct or
  remove it, is a matter of law between them, not of bruce-db, which makes such a statement accountable, signed by its
  issuer and citing what kind of claim it is, and does nothing to make it true. A corporation's directory says that a
  worker's legal name is `Skingle, Bruce James`, and the worker's DirectoryInfo that their preferred name is `James`;
  the two stand side by side, and an application chooses by purpose, the first for a disciplinary letter and the second
  for an email's greeting.
- **A list shared with a peer** is a directory SC which a Peering covers: those of a corporation's workers it authorises
  to execute foreign exchange trades with a bank, and another of those authorised for the trades' middle office, each
  an Attestation whose claim is the purpose and which cites the corporation's mandate. The bank receives each list by
  Replication, its additions and withdrawals as they are made, and MAY bind a Policy under which its Perimeter refuses a
  trade whose Author the corporation's list does not, at the time, authorise for that purpose. Those listed are exported
  to the bank (peering.md Section 7.1), so that their signatures can be checked.

**Status.** Whether an Attestation is still good, as a passport gate asks the passport's authority, is the issuer's to
say, if it offers to. An issuer which does keeps a **revocation list**, a Sequence of the Kind `directory` in one of its
SCs, whose ID is a Type 0 ID. An Attestation it may revoke has a Type 0 Object ID, and names the list and the list's
Policy, which says what a verifier may conclude from it: **best effort**, under which the issuer may revoke it and will
then list it, and an Attestation not listed may nonetheless no longer be good; or **maintained**, under which the issuer
keeps the list current, and an Attestation not listed is to be taken as good (Section 5.1). To revoke one, the issuer
adds a Revocation naming the list and the Attestation's Object ID, at that Object ID in the list, whose ID is the
Compound ID of the two (bruce-id.md Section 4.2, Type 8), so that a verifier holding the Attestation finds its
Revocation by the two IDs alone, and the Revocation says nothing of its subject. An Attestation which names no list
offers none: it is good as signed, until any date it gives, and its issuer promises nothing more. Who may read a
revocation list is open (Section 8).

A verifier checks an Attestation as it checks any record: the issuer's signature and its Notarisations, against Keys the
verifier already holds, from its own Domain or under a Peering, and its status where it has one. One signed by a Key the
verifier does not hold cannot be checked, and nothing follows from it, good or bad, until the verifier has the Key from
a source it trusts; how a verifier with no Peering with the issuer's Domain comes to trust its Keys, by a chain of
Attestations each binding the Keys below it, is open (Section 8). Whether the issuer is who it claims to be and is
competent to check what it checked, the verifier judges from its basis and from what the issuer's authority says, such
as its register; which issuers, Policies and bases it accepts is its own choice. An Attestation in an encrypted SC
cannot be read by the Nodes which hold it, so they check nothing of its claims or documents against their Policies: the
issuer's application does when it writes, and the verifier's when it reads.

## 4. Security Contexts

### 4.1. Definition

An SC is a set of members, each with Permissions, and the keys by which its records are protected, and nothing else.
Every Object is in exactly one SC, through its Sequence (Rule 4), and an SC names exactly one CipherSuite which
everything within it follows, and one ConflictResolutionPolicy, which says whether Observations from different Keys are
settled by the standard tie-break or put to a person (records.md Section 6.4). Its record also says whether it handles
its own Exceptions, in a Domain Exceptions Sequence it names, or names an exceptions parent, fixed when it is made,
whose handler handles its Exceptions too, which gives it no Permission on the SC; the Root SC always handles its own
([exceptions.md](exceptions.md) Section 3.1). It is not an application: bruce-db neither knows nor checks which
application uses which SC. An application MAY keep SCs of its own, as a convention it uses to find them, not a
requirement of bruce-db.

Every SC but the Root SC is made under a **parent**, an SC its record names, fixed when it is made. Anyone may make an
SC, but MUST hold Admin in its parent, and the Perimeter refuses an SC's first record from anyone else. The parent is
an Edge (Section 4.4) which grants every Permission and needs no Membership record: what a Principal holds in the
parent it holds in the SC, so that whoever made it administers it, as do the parent's other Admins, and an SC made in a
Principal's own SC is that Principal's (Section 3.3). The parents make a tree with the Root SC at its root, since every
SC's parent existed before it; Edges written as Memberships add more parents, with the Permissions they state, and
loops. A Domain's own SCs, the Public SC and each Principal's own SC among them, are made under the Root SC.

### 4.2. Permissions

There are five Permissions, independent of one another and not a ladder:

- **Read**: be served the SC's records.
- **Write**: put records into the SC.
- **Admin**: manage the SC's members, and change its record, including its Bindings.
- **Replicate**: hold every record of the SC and of the SCs under it (Section 4.4), as stored or as one Shard of each,
  and serve them to whoever can authenticate as a Principal the Domain knows. On the Root SC this makes a Domain
  Replica; lower down, a partial one. A Replica is a copy with a known address, and the Domain's security does not
  depend on its behaving: it provides durability, capacity, availability and reach, never authority.
- **Serve**: decide requests about the SC and the SCs under it, enforcing the access control list, and notarise records
  into them. On the Root SC this makes a Trusted Node of the Domain.

The independence has consequences. Admin is not Read: an Owner who needs to see an SC is given Read, which is a signed
event in the SC's history. Write is not Read: a Client which only submits need not see. Replicate is not Read: the
cloud holds what it cannot open. Holding a key is not Read either: a Trusted Node MUST refuse to serve a non-member
whatever keys that party has kept. Within a Domain the access control list is checked first and the key second; on a
Replicate-only store the key is the only control.

### 4.3. Memberships

A Membership is a record in the SC stating that a Principal, or another SC, is a member of the SC with a set of
Permissions. It is written by a Principal with Admin in the SC, or by the Perimeter at Founding, and the Perimeter
writes its reverse entry into the member's own SC in the same transaction, so that neither index is ever behind the
other. A Membership's Object ID is the Compound ID of the SC and the member (records.md Section 2.2), so there is one
Membership for each member of an SC, and each change of it is a new Version, the history kept: a removal is a new
Version, and the old ones go only when compacted. The history is the audit trail, and it is what a Chinese Wall reads
when "never" means ever.

### 4.4. Edges

An SC MAY be a member of another SC. Such a Membership is an Edge, and it is a Membership like any other, with the
Permissions the Admin of the SC being joined states when adding it. The member SC is the **parent** and the SC it joins
is the **child**: Permissions flow from parent to child, and a Principal with Permissions in the parent holds, in the
child, the intersection of its Permissions in the parent and the Edge's Permissions, and so on down any chain of Edges.

Every chain of Edges starts at the Root SC. By Rule 1 a Permission on the Root SC is effective on every SC in the
Domain, and every SC's chain of parents, which its record names (Section 4.1), ends there, so the SCs are a tree with
the Root SC at its root. The tree has loops, from the Edges written as Memberships: an SC MAY join an SC above it, or
two SCs each other, and the graph is drawn as a tree with loops rather than as an arbitrary graph. Loops are safe
because of the intersection: going round a loop can only remove Permissions, never add them; without it, two Edges in a
loop could lift a member of one SC to the Permissions the other grants. The intersection is also what makes groups safe
to use: a team SC whose leads hold Admin in it can be given Read in a project SC without its leads holding Admin there.

A household's Domain, for example, with an application installed and an auditor given sight of everything:

```mermaid
flowchart TD
    root[Root SC: Alice and Bob hold Admin]
    oversight[Oversight SC: the auditor holds Read]
    family[Family SC: Alice, Bob and Carol hold Read]
    home[Smart Home SC: the installation holds Write]
    control[control SC]
    data[data SC]
    root -.->|Rule 1, every Permission| family
    root -.->|Rule 1| home
    root -.->|Rule 1| oversight
    home -->|Read, Write| control
    home -->|Read, Write| data
    family -->|Read| data
    oversight -->|Read| root
    alice([Alice]) -->|Admin| root
    carol([Carol]) -->|Read| family
    app([The installation]) -->|Write| home
    auditor([The auditor]) -->|Read| oversight
```

Solid arrows are Edges, written as Memberships, labelled with the Permissions they carry; dashed arrows are the
parenthood the Root SC has over every SC by Rule 1, with no record. Carol reads `data` through the Family SC's Edge
and holds nothing in `control`. The installation holds Write in the Smart Home SC and so, through its two Edges,
Write in `control` and `data`, where its records go. The Oversight SC is a member of the Root SC with Read, so the
auditor holds Read, by Rule 1, in every SC of the Domain; the Root SC is at the same time the Oversight SC's parent by
Rule 1, so that Alice and Bob decide who audits, and the two together are a loop at the top of the tree. Going round it
adds nothing: the auditor's Admin on the Oversight SC, had they any, would be intersected with the Edge's Read before it
reached the Root SC.

"The SCs under an SC" are its children, directly or through further Edges, as they stand from time to time: what a
Principal with Replicate or Serve in an SC also holds, through the Edges, and what a Peering which shares an SC also
shares. They are found from the parent's own Memberships (Section 3.3 and Section 6), not by a scan.

An Edge is refused at the Perimeter for what it would do beyond the two SCs it joins, as a Membership is: one which
would breach a Chinese Wall (Section 5), or which would bring an SC under two Peerings with the same peer, since a
Peering covers the SCs under those it names ([peering.md](peering.md) Section 2.2). The Owner who wants the Edge changes
the Wall or the Peering's coverage first.

### 4.5. Evaluating Permissions

Permissions are read, not derived. What a Principal may do in an SC is its own Membership there, plus whatever it holds
on the Root SC, plus whatever it holds in the SC's parent (Section 4.1), plus what flows along Edges from the SCs it is
in: a few reads, bounded by the graph's depth, never a walk over the Domain. The validity of each record was decided
when the record was admitted, so that an access decision is a read of the current records and never a replay of history.

### 4.6. Oversight

A Domain which needs a function to see everything, or to see one part of the Domain whoever else is excluded, gives it
an SC of its own and makes that SC a member, with Read, of the Root SC or of the SCs concerned. The oversight SC's own
members are then whoever the Domain appoints, changed without touching the SCs overseen, and the grant is a signed
Membership in each SC's history. A compliance function which must approve what is written (records.md Section 4.1) is
such an SC, with Read in every SC whose writes it reviews, since it must read the payload to decide. A Domain receiving
records under a Peering requires that its oversight SC hold Read, through an Edge, in every SC the Peering shares,
and its Perimeter enforces that record by record; how that Edge is agreed between the Domains is peering.md
Section 2.1.

### 4.7. Removing a member

Removing a member takes three protections, in this order:

1. The access control list, enforced by every Trusted Node as soon as the Membership record reaches it.
2. No further SecurityContextMemberKey Version for the member, so that no later key is ever wrapped for it.
3. For an encrypted SC, a new key under which everything after the removal is written, which the member never had
   ([protection.md](protection.md) Section 6.5).

What remains exposed is what the member fetched before.

### 4.8. The Peering Security Context

Every Peering has a Security Context of its own in each of the two Domains, its management channel. A Domain writes into
its own and the peer pulls it, and the reply goes in the peer's own, mirroring how each Domain holds its own Peering
record. It is an ordinary Security Context, so it has Notarisation, oversight by Edge, Replication over the Peering's
routes and the Shared Secret layer like any other, and its history is the Peering's audit trail. It holds the Domain's
record, so that the peer has its Blocks and endpoints without the Root SC being shared; the announcements of Section 2.2
and the peer's answers; the copies a Peering sends about the shared Security Contexts, such as their Memberships; and
the Peering's other management traffic, such as rotation of key material, a change of routes, suspension and notice of
ending. Its contents and messages are specified in [peering.md](peering.md) Section 6.

### 4.9. The Public SC

Every Domain has a **Public SC**, made at its Founding and named in the Domain's record, in which every Principal of the
Domain holds Read, and Write to its own public records, without a Membership record (Rule 7). It holds every Principal's
public records (Section 3.3), each naming the Principal it concerns, which the Perimeter admits only from that
Principal, an Admin of the Public SC or an Owner, and an authority's Delegations from an Admin of its SC too
(Section 3.4). It is the Domain's directory of its people: what each of them may see
of the others, in their DirectoryInfo (Section 3.6), and the Keys by which any of them verifies another's signature.

It is never covered by a Peering as a whole, and a Perimeter refuses a Peering record which would cover it. A peer
follows it as one SC, with a Lane for each of the sending Domain's Trusted Nodes whatever the number of Principals, and
the sending Nodes serve the peer only the records of Principals exported to it, and of their own Principals, which are
always exported (peering.md Sections 4.1 and 7.1), skipping the rest as a Client is served only what it may read. Which
of its people another Domain can see is therefore one decision.

## 5. Policies and Bindings

A **Policy** is a named meaning with an ID, published as a record: the ID, a name, a description for people and, where
bruce-db implements it, the form the code knows and the parameters a Binding supplies. bruce-db publishes the Policies
every Domain may use in the Registry Domain, with IDs `1-000-001-000` to `1-000-001-ZZZ` (bruce-id.md Section 6.3);
anyone MAY publish a Policy of their own in their own Domain, understood by their own code. A Policy's form is one of
a small fixed set, implemented in code and given parameters by a Binding, never an expression in a language, since a
capture device evaluates Bindings at admission too. A Policy is used in one of two ways:

- **Bound:** a Binding, below, applies it to the Domain or to an SC, as a test the Perimeter applies when a record is
  admitted, or as an action a Node takes at some later time. Only a Policy with a form can be bound.
- **Cited:** a record names it, in a `policy` field of the record's own type, as the basis on which its Author made
  the record: what the Author did, or claims, in making it. The Perimeter checks that the Policy exists and that the
  record's type may cite it, and nothing of the claim itself, which is the Author's, under the Author's signature. A
  Policy with no form is a label, which can only be cited: what it means is in its description, and is done by people.

Who made a record, and so who decided what it records, is its Author, who signed it, with the Actor where a Delegation
was used (Section 3.4). No record names them again, and a Binding never records a decision: it is a standing limit,
not an event.

A cited Policy says what kind of claim a record makes, so that one Principal's word is read for exactly what it is.
Identity is the example: "I met the bearer in person, they showed me their passport, I checked that they look like its
photograph, and these are its details" is a different claim from "I certify that the bearer is Bruce Skingle", and a
reader who accepts the first from someone they trust need not accept the second. Each is a Policy, a record making the
claim cites one, and which claims a reader accepts, from whom, is the reader's choice. Identity's records are
Attestations (Section 3.6).

A **Binding** is a Domain's application of a Policy: a signed record in the Directory SC, or in an SC for what concerns
only it, naming the Policy's ID and giving its parameters, which SCs, which Principals, how many, which period. Bindings
are the users' own limits on their Domain and bind everyone, Owners included. A Binding which is a test is applied when
a record is admitted, against the Bindings in force at that time, never afterwards. A Binding is marked **critical** or
not: a Trusted Node which does not know a critical Binding's Policy MUST refuse to serve the Domain rather than admit
records under a Policy it cannot apply, and an uncritical Binding of a Policy a Node does not know is a label to that
Node. Every Binding, whatever its Policy, carries the fields every Binding has, its ID, its Policy and whether it is
critical (record-types.md Section 4.5), so that a Node can read those of a Binding whose Policy it does not know. A
Binding which lacks them, or which cannot be read at all, is refused at admission like any malformed record; one which
nevertheless reaches a Node, by Replication or under a Peering, fails closed: the Node MUST treat it as critical, refuse
to serve the Domain, and report it, since a Binding it cannot read may be one it was meant to enforce.

A Binding states what is needed to change it, chosen by whoever makes it, so that "unanimous to delete" means something.
The defaults are a household's: any Owner acting alone, no Walls, nothing destroyed. The system limits what it grants,
not what people do: a member can always pass on what they have read.

The Policies bruce-db publishes, the first cited and the rest bound:

- **Owner's Decision, `1-000-001-000`.** A label, cited only: the record's Author, an Owner of the Domain or a Node
  under a Delegation from one, decided what it records, and nothing computed it. The Registry's Allocations cite it
  ([registry.md](registry.md) Section 2).
- **Threshold, `1-000-001-001`.** A Binding names a sort of action, a set, the Owners or the members of an SC with a
  Permission, and how many of the set must approve: all Owners to delete the Domain, all the others to eject an Owner,
  two security officers to grant Read in a human resources SC. The Perimeter admits the action's record only when it
  carries that many signatures from the set. An action collects signatures until it meets its threshold, and a record
  with several signatures is one record.
- **Chinese Wall, `1-000-001-002`.** A Binding names two sets of SCs. The Perimeter refuses any Membership or Edge which
  would give a Principal Read or Write in both, counting what flows through Edges and, as the Membership history is
  kept, counting ever: someone once in one may not join the other, as knowledge cannot be taken back. Adding an Edge is
  checked for every Principal it moves, since one Edge is the way to breach a Wall at scale.
- **Foreign Members, `1-000-001-003`.** A Binding names an SC and says whether Principals of other Domains may be
  members of it: allowed or forbidden. It applies to the SC and to the SCs under it, and a Binding on a nearer SC
  overrides one on a farther, so that an enterprise forbids on the Root SC and allows on the SCs it means to share, and
  a household binds nothing: with no Binding, Foreign Members are allowed. The Perimeter resolves it at admission by
  walking up from the SC to the nearest Binding, bounded as a Permission read is (Section 4.5); where two at the same
  distance disagree, forbidden wins. It refuses a Membership of a Principal of another Domain in an SC where they are
  forbidden, and an Edge which would newly forbid an SC which already holds one.
- **External Principals, `1-000-001-006`.** Whether the Domain's own Principals may be Foreign Members elsewhere: a
  Binding on the Root SC is the Domain's default, allowed or forbidden, and a Binding naming a Peering overrides it for
  that peer, allowed, forbidden or only those listed, where an Export record in the Peering Security Context allows or
  forbids one Principal; with no Binding, Principals are exported (peering.md Section 7.1). It is enforced by the
  Principal's own Domain, whose Perimeter alone sends its writes to the peer and serves it the peer's records.
- **Retention, `1-000-001-004`.** A record's expiry is honoured by default (protection.md Section 6.6); a Binding names
  an SC and overrides it for the Domain's own copies, by either or both of a **longest life**, under which the Perimeter
  refuses a submission with no expiry, or one later than its signing time and that life, so that nothing in the SC
  outlives a duty to delete; and a **hold**, under which nothing in the SC expires, and the SC cannot be deleted, while
  the Binding stands, for a duty to keep. A hold applies to the Domain's copies of other Domains' records as to its own
  (peering.md Section 8.5). Security records, Descriptors and the Walls' history are never subject to it.
- **Review, `1-000-001-005`.** A Binding names an SC and the compliance function, a Principal with Read in the SC,
  usually through an Edge from an oversight SC (Section 4.6). The Perimeter admits a write into the SC only after the
  function has read the submission and accepted it, for its content or, in an encrypted SC, for decrypting at all; the
  exchange is perimeters.md Section 5.

### 5.1. Attestation's Policies

The Policies an Attestation cites (Section 3.6), all labels, cited only, whose descriptions say what the issuer did:

- **Identity checked in person, `1-000-001-007`.** The subject presented themselves to the issuer, who compared them
  with the photographs of the documents the Attestation lists, and read its claims from those documents.
- **Copy of a document, `1-000-001-008`.** The attached image is a true copy of the document listed, which the issuer
  saw, as presented to it by the subject.
- **Document addressed to the subject, `1-000-001-009`.** The subject showed the issuer the document listed, such as a
  utility bill, addressed to them at the address claimed.
- **Telephone answered, `1-000-001-00A`.** The issuer rang the number claimed, and the subject answered and spoke to
  the issuer.
- **Email code returned, `1-000-001-00B`.** The issuer sent a code to the address claimed, which the subject gave back
  to the issuer.
- **The issuer's records, `1-000-001-00F`.** The claims are what the issuer's own records hold, as an employer's of
  its workers do.
- **Authorised for a purpose, `1-000-001-00G`.** The issuer authorises the subject for the purpose claimed, under
  whatever mandate the issuer's own records hold.
- **Revocation, best effort, `1-000-001-00C`, and maintained, `1-000-001-00D`.** Cited by an Attestation for its status
  ID's revocation list: best effort, the issuer may revoke it and will then list it, and an Attestation not listed may
  nonetheless no longer be good; maintained, the issuer keeps the list current, and one not listed is good.

The **document Policies** bruce-db publishes, with IDs in `1-000-004-000` to `1-000-004-ZZZ` (bruce-id.md Section
6.3), each a kind of document an Attestation lists, whatever the country which issued it: other Domains publish their
own, for kinds of document these do not cover, in their own Domains, and an Attestation names whichever it means.

| ID | Document | What it holds, as printed |
| --- | --- | --- |
| `1-000-004-000` | Other document | Whatever its description says, which the Attestation MUST give |
| `1-000-004-001` | Passport | Its number, names, nationality and issuing state as ICAO 9303 codes, birth date, sex, issuing authority, issue and expiry dates |
| `1-000-004-002` | Driving licence, government-issued | Its number, names, birth date, address, issuing jurisdiction, issuing authority, valid from and until |
| `1-000-004-003` | Identity card, government-issued | Its number, names, nationality, birth date, issuing jurisdiction, issuing authority, valid from and until |
| `1-000-004-004` | Other government-issued document | Whatever its description says, such as a residence permit, with its issuing authority |
| `1-000-004-005` | Utility bill | The supplier, the name and address it is sent to, and its date |
| `1-000-004-006` | Bank or building society statement | The bank, the name and address it is sent to, and its date |

## 6. The Domain's indexes

bruce-db keeps the Sequences by which its own Entities are found. They are System Entities with hash keys of bruce-db's
own Kinds, never an application's, and never Sets: an application enumerates its own things; bruce-db enumerates these.
Each lives in the SC it belongs to, so that who may read it is the SC's membership and nothing else, and each is
written by the Perimeter, as Notary, in the same transaction as the admission of the thing it indexes, so that an index
is never behind the records it lists.

Each index belongs to an SC or a Principal, its owner, and its Sequence ID is the Compound ID (bruce-id.md Section 4.2,
Type 8) of the owner and the index's ID in the table below, which bruce-db publishes in the Registry Domain's range
`1-000-003-000` to `1-000-003-ZZZ`. Any Node therefore constructs an index's Sequence ID with no lookup, an index needs
no Descriptor, and the signed submission names exactly which index a record is in, so that no Node can move a record
from one index to another. A Principal's own indexes are stored under the hash key Kind `principal`, an SC's directory
under `directory`, and the rest under `security` (records.md Section 8). A System Entity's record has the entity's own
ID as its Object ID, or, for one identified by two Entities, their Compound ID (records.md Section 2.2).

**Index entries.** An index's entry is in most cases the record it lists, written into the index by its Author: the
Domain's record, a Node's record, a Binding, a Peering record, an SC's record, a SecurityContextMemberKey, a Membership,
a destruction event, a Principal's public records, a Delegation and an Attestation. Five indexes list a record which is
written elsewhere, and their entries are written by the Perimeter beside it: the Domain's SCs, beside an SC's record;
the Domain's Principals, beside a Principal's record; Foreign Principals, beside the first public record of a Principal
of another Domain; an SC's Sequences, beside a Descriptor; and a Principal's Memberships, beside a Membership, its
**reverse entry**, in the member's own SC, or, for an Edge, in the member SC. Such an entry cannot be a copy of the
record, since the copy would share the record's ID (Rule 5) and its signed submission names the Sequence the record is
in, so that no Node can move it (above). It is an **IndexEntry**: an Object of its own, its first Version's ID allocated
by the Node which writes it, as any Object's is (records.md Section 2.6), at the index's place for it, the sort key the
table gives; written by the Trusted Node which admits the record it lists, as its Author, in the same transaction
(perimeters.md Section 6.1), and so with no Notarisation of its own (records.md Section 4.2); and holding the listed
record's Version ID, its Object ID, and its payload as its Author wrote it, so that a reader of the index needs no
second read. Each new Version of the listed record brings a new Version of its entry, naming the entry's head as its
Predecessor, a removed Membership's entry among them, which says the Membership is removed. An entry is the Node's
word, a copy for finding things: the listed record, which it names by Version ID, is the authority, and a reader which
must rely on what an entry says reads the record. The Perimeter admits an IndexEntry only from a Trusted Node of the
Domain, and an entry which reaches a Node by Replication is held as any record is. Since an entry is derived, and can
be written again from its record, two entries contending for one place, written at once by two Trusted Nodes, are
settled by the standard tie-break (records.md Section 6.1) and raise no Exception. A Foreign Member's reverse entry is
its own Domain's to write, when the copy of its Membership reaches that Domain (peering.md Section 7.1).

| Index | ID | In the SC of | Sort key | Written at the admission of |
| --- | --- | --- | --- | --- |
| The Domain's record | `1-000-003-000` | the Root SC | `-` | the Founding, and each change to it |
| The Domain's SCs | `1-000-003-001` | the Directory SC | the SC's ID | an SC's record |
| The Domain's Principals | `1-000-003-002` | the Directory SC | the Principal's ID | a Principal's record |
| The Domain's Nodes | `1-000-003-003` | the Directory SC | the Node's Principal | a Node's record |
| The Domain's Bindings | `1-000-003-004` | the Directory SC | the Binding's ID | a Binding |
| The Domain's Peerings | `1-000-003-005` | the Directory SC | the peer Domain's ID | a Peering record |
| Foreign Principals | `1-000-003-006` | the Directory SC | the Principal's ID | the first public record of a Principal of another Domain |
| An SC's record | `1-000-003-007` | each SC | `-` | the SC, and each change to it |
| An SC's member keys | `1-000-003-008` | each SC | the member's ID | a Membership, rotation, removal |
| An SC's Memberships | `1-000-003-009` | each SC | the member's ID | a Membership, its history kept |
| An SC's Sequences | `1-000-003-00A` | each SC | the Sequence's ID | a Descriptor |
| An SC's destruction Log | `1-000-003-00B` | each SC | the period | a destruction event |
| A Principal's public records | `1-000-003-00C` | the Public SC | `-`, or a Key's or Device's ID | it, a Key, a Device |
| A Principal's Memberships | `1-000-003-00D` | each Principal's SC | the SC's ID | a Membership, the reverse entry |
| A Principal's Delegations | `1-000-003-00F` | the Public SC | the Actor's ID | a Delegation |
| An SC's directory | `1-000-003-00G` | each SC | `<subject>/<issuer>/<label>`, by IDs | an Attestation, which is itself the entry |
| A Node's ID marks | `1-000-003-00H` | the Node's own SC | the Block's Prefix, or for Type 1 IDs the Node's Base ID | a reservation of IDs, by the Node alone |

**Nothing is kept in the Root SC which anyone might need to reach.** By Rule 1 a Permission on the Root SC holds on
every SC in the Domain, so a Principal given one to read or write a single record there would reach everything. The Root
SC therefore holds only what concerns itself and the Domain's record: its own record, Memberships, keys, destruction Log
and Domain Exceptions, and the Domain's record, written at Founding and changed by its Owners. Its Permissions are held
only by those meant to reach the whole Domain: its Owners, with Admin, its Trusted Nodes, with Serve, and any Replica or
oversight SC given the whole Domain. What else is Domain-wide is in SCs of its own, children of the Root SC made at
Founding (Section 2.4), whose Permissions reach nothing else:

- **The Directory SC** holds the Domain-wide indexes: its SCs, Principals, Nodes, Bindings, Peerings and Foreign
  Principals. Its readers are the Trusted Nodes, by Rule 1, and anyone given Read in it, such as an auditor who must see
  the Domain's Principals and nothing else; nobody else is served them as a list.
- **The Nodes SC** holds the Domain's sub-Blocks and their Proposals (Section 2.2). Every Node of the Domain, Trusted or
  Client, is a member with Read, to see its grants, and Write, to ask for more.
- **The Exceptions SC** handles the Domain Exceptions of every SC which leaves its own to it: the Public, Directory and
  Nodes SCs and each Principal's own SC, from Founding, and any SC made later which names it (exceptions.md Section
  3.1). Its Admins resolve them.

**Each SC** holds its own record, its Memberships, its keys and the grants which carry them to its members, its index of
Sequences and its destruction Log. A member with Read in the SC reads them, which is what lets a reader find the SC's
Sequences for a full copy and lets a Chinese Wall read a Membership history.

**Each Principal's SC** holds what Section 3.3 lists. An SC which is a member of another has its Memberships in its own
SC in the same way, which is how the SCs under it (Section 4.4) are found.

Three of the indexes are stated here because other documents depend on them:

- **A Principal's Memberships** is how a Principal learns which SCs it is in, and so what to follow in Replication and
  which SCs a full copy walks. Without it the question is a scan of every SC's Memberships, which no Node at scale and
  no Client may do.
- **The Domain's Nodes** is the list of the Domain's Trusted Nodes and Replicas as Nodes rather than as Principals:
  each record gives the Node's ID, the Principal whose Keys sign its records, the sub-Block it issues from, its store
  generation, and the endpoints at which peers pull from it. The Root SC's Memberships say which Principals hold
  Replicate and Serve; this index says where their stores are and which IDs they may issue.
- **Foreign Principals** lists the Principals of other Domains whose public records the Domain holds, exported to it
  under its Peerings, by which a Node finds a Foreign Member's Keys without a scan.

## 7. Changes from foundations.md

For checking against the master, this document departs from foundations.md as follows:

- A Domain's ID is allocated from the Block it holds, Global or Private, not made from its founder's first Key, and the
  Domain record is no longer self-certifying: a Global Domain is traceable through the Registry, a Private one is known
  only through Peering. The Domain's Blocks and their sub-allocation to Nodes are new.
- Edges keep the parent and child of foundations.md, the member SC the parent, and are drawn as a tree with loops
  rooted at the Root SC, the parent of every SC by Rule 1; "the SCs under an SC" is defined as its children.
- Oversight is a section of its own: an SC with Read, by Edge, in whatever it oversees, and the receiving Domain's
  requirement under a Peering.
- Foreign Members rest on a Peering, which is where their authentication is specified; Cards and discovery move to
  peering.md. A Domain's Peerings are an index in the Directory SC.
- Policies are published with well-known IDs, bruce-db's in the Registry Domain, and a Domain applies one by a Binding,
  which MAY be recorded in the SC it alone concerns and is critical or not.
- The Block's first ID is the Domain, its second the founding Owner, its third the Root SC, its fourth the Public SC and
  its fifth the Root SC's Domain Exceptions Sequence.
- The Root SC has a record of its own, an ordinary SC record naming the CipherSuite, and the Domain record names it by
  ID; in foundations.md the Domain record was the Root SC's record and carried the suite itself.
- Memberships, Edges, Delegations, Node records, Peerings and SecurityContextMemberKeys have no ID of their own: each is
  identified by a pair, and its Object ID is the Compound ID of the pair, bruce-id.md's Type 8; its changes are its
  Versions, where foundations.md wrote a record for each.
- The lifecycle of a Block is spelled out: sub-Blocks granted by Node record Versions, more asked for by Proposal,
  widening through the Registry's Reservation, announcements to peers in the Peering Security Context, and the peer's
  collision check on Private Prefixes.
- A Key is named by its ID in every signature, is for one CipherSuite, which it names, and chooses no algorithm: the
  suite does, and the key's encoding must agree.
- A Client talks only to its own Domain's Trusted Nodes (Rule 6), a Foreign Member's writes reaching the holding Domain
  by Transfer from its own; a Domain decides by the External Principals Policy which of its Principals may be Foreign
  Members elsewhere; another Domain's Principals are verified against their public records, which replicate under the
  Peering, not against Dossiers; and every Domain has a Public SC, which holds every Principal's public records,
  formerly in the Principal's own SC, and crosses to a peer only filtered by export (Rule 7).
- An SC says whether it handles its own Exceptions or names an exceptions parent which does (exceptions.md Section 3.1).
- A Founding has no start date: its records are in force from the time they were admitted, like every other, and data
  kept before the Domain existed is brought in signed now (backends.md Section 8). An earlier version of this document
  let a Founding name a start date, the Domain record's `since`, from which its records, Keys among them, were in force,
  which was the only way a Key could be current before it was made.

- foundations.md's DirectoryInfo, what is said of a Principal within one SC, returns as an Attestation in each SC's
  directory (Section 3.6), which also holds attestations by others; the single profile in the Public SC, which
  replaced it for a while, is the Principal's DirectoryInfo there.
- An SC is made under a parent which its record names, by an Admin of the parent, and the parent is an Edge granting
  every Permission (Section 4.1). Five indexes' entries are IndexEntries, which the Perimeter writes beside the record
  they list (Section 6).
- A Principal's own SC is an ordinary SC with an ID of its own, named in the Principal's record, which the Principal
  reads and writes by a Membership (Section 3.3); the Rule which gave it the Principal's ID, and Read and Write without
  a Membership, is gone, and the Rules after it are renumbered.
- A third PrincipalType, authority, holds no Keys and acts only through Actors holding its Delegations, which those who
  govern it write (Sections 3.1 and 3.4); a Delegation, formerly only for a machine acting while its person was away,
  is also how a person acts for an authority, and a Notarisation names the Delegation a delegated write was admitted
  under.

## 8. Open decisions

- [ ] **The Domain's ID as its Block's first ID** is a convention here; whether to make it a Rule, so that a Node can
      find a Domain's record from any ID it issued.
- [ ] **Sub-Blocks for Nodes**: whether every Trusted Node MUST have one, or a Domain with one Node may give it the
      whole Block, as a Private-range Domain in example-chat.md does.
- [ ] **Moving a sequencer** (future work, with systems management): for now an Owned Sequence's sequencer, the founding
      Node for the Domain's sub-Blocks, must be running for anything to be written to it, and nothing moves it. A Node
      which holds the role should be able to shut down cleanly by handing it to another Trusted Node, as its last act,
      with no interruption of service, and an Owner should be able to force the move when the sequencer fails, which a
      fork left behind is reported as a Domain Exception rather than prevented. Both need the Domain to know which of
      its Nodes are up and running, which it does not yet: the systems management capability, with which a more scalable
      scheme, such as more than one sequencer, can be designed.
- [ ] **Joining a Node** (Section 2.7), built 30 Dec 2026: whether the Perimeter should admit the joining records as
      one batch, whole or not at all, as first designed, rather than one at a time with a removal if one is refused;
      what sets a capture device apart from a full Node; and, when the Owner's Node is not the sequencer and the
      sequencer has already granted the sub-Block, withdrawing it on a cancellation, which only the sequencer can.
- [ ] **Delegation's end**: on revocation or on the end of the Subject's Membership, as stated, or also on the roll of
      the Subject's Key which signed it.
- [ ] **Threshold's signatures**: a Version has one Author's signature (records.md); how a record carries the further
      signatures a Threshold Binding requires, and how an action collects them, before anyone relies on Threshold.
- [ ] **Active Owners** for a Threshold: never by elapsed time, which an attacker who could keep an Owner away would
      exploit, but declared by the other Owners under a Threshold, with an Owner's death the backup Owner's case
      (Section 2.5); to be written up.
- [ ] **Claim names and document Policies as records**, which a Node can look up, in place of the lists in
      bruce-id.md Section 6.5 and Section 5.1 here; and each document Policy's form, a GraphQL type of the fields the
      document holds, from which an issuer's application builds its forms.
- [ ] **Who may read a revocation list**: a verifier which holds an Attestation must be able to read its issuer's
      list, and nothing yet serves an SC to those who are not its members or a peer's (Section 3.6).
- [ ] **A chain of trust**: how a verifier whose Domain has no Peering with an issuer's comes to hold the issuer's Keys,
      as a certificate chain does, from a root it trusts, such as the Registry Domain or a professional body; each link
      would have to bind the Keys or the Domain below it, not only a Principal's ID, since an Attestation of a Principal
      says nothing of which Keys are its (Section 3.6).
- [ ] **A Notary of the Author's Domain**: `record::check` accepts a Notarisation by any Node whose Key the reader
      holds, so a Node of a peer could vouch for a Delegation its Domain never granted (Section 3.4), or for any
      record's admission. A reader should accept a Notarisation of a write only from a Trusted Node of the Author's
      Domain. Every Principal's ID lies in a Block its Domain holds, so the check is that the Author's and the Notary's
      IDs lie in Blocks of the same Domain, and that the Notary is one of its Trusted Nodes; what is missing is the
      reader's knowing which Blocks and Nodes are whose, which is a question of a root of trust. Within the reader's
      Domain it holds them; under a Peering, the peer's Domain record, with its Blocks, and its Nodes index cross in the
      Peering Security Context (peering.md Section 6), so everything needed is there; beyond the Domains the reader
      peers with it is the chain of trust's question above.
- [ ] **Roots of trust in DNS** (a placeholder, to be filled out later): a Domain might tie its Blocks, its Nodes' Keys
      and its revocation lists to a DNS record in an Internet domain it controls, so that whoever trusts that domain,
      `jpmorgan.com` say, can trust the IDs, Keys and lists the record names, without a Peering, as a root for the
      chain of trust.
- [ ] **Who is competent to check what**: whether some authority should say, as statements a verifier can require in
      an Attestation's basis, that, say, members of a professional body may check a country's identity documents.
- [ ] **Statements about those outside**: whether a Domain may forbid, by a Binding, Attestations about Principals who
      are not its members, since what is said publicly of a person carries legal duties, such as data protection's and
      the law of defamation, which fall on the issuer and its Domain's Owners.

[bruce-id.md]: https://github.com/bruceskingle/bruce-id/blob/main/docs/bruce-id.md
