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
[foundations.md](foundations.md), and Section 2.6 of it in so far as that concerns Foreign Members.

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
Domain; the Block's second ID, the Prefix followed by zeros and a final `1`, is the founding Owner's Principal; and
its third, ending in `2`, is the Root SC (Sections 2.3 and 2.4). The Registry Domain shows the convention:
`1-000-000-000`, `1-000-000-001` and `1-000-000-002`.

A Domain sub-allocates its Block to the Nodes which write, its Trusted Nodes and its Client Nodes (perimeters.md Section
3), each of which issues IDs from a sub-Block of its own, so that no two Nodes of the Domain can issue the same ID
without any coordination between them, and a Client Node can write offline (records.md Section 4.5). Which sub-Block
each Node holds is recorded in the Node's record in the Domain's Nodes index (Section 6), in the Root SC, and every
Trusted Node of the Domain reads it: a Perimeter admits a record from its own Domain only if the Base ID of its Absolute
ID lies in the sub-Block of the Node which issued it. A Node spends its sub-Block on the Entities it makes; its
Versions take Type 1 Version IDs, a Base ID of its own with an Index it allocates (records.md Section 2.1), so that a
sub-Block of a few thousand IDs lasts most Nodes their lives. A Domain with one Trusted Node MAY give it the whole
Block. Sub-allocation within a Domain is the Domain's own affair and is never recorded in the Registry, which records
Holders and nothing below them.

Running out is rare but real, so the lifecycle of a Block is complete, and every step of it is a record:

- **Granting a sub-Block** is a new Version of the Node's record, written with Admin on the Root SC. A Node MUST NOT
  issue from a sub-Block before that Version is admitted. A Client Node is granted one when it is enrolled, which is
  the one time it must reach a Trusted Node before it can write.
- **A new generation takes a new sub-Block.** A store which is restored or rebuilt has a new generation, and its index
  by ID lacks whatever was issued after the copy it was restored from; a Node MUST NOT issue from a sub-Block granted
  to an earlier generation of its store, and asks for a new one (records.md Section 2.7).
- **A Node that needs more** writes a Proposal to the Nodes index (records.md Section 7) when half of its sub-Block is
  used. The decider acting for an Owner grants the next free sub-Block; in a household the decider is the application
  under a Delegation, so nobody is asked, and an enterprise MAY make it a person.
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
it, then the founder's Principal, the Block's second ID, in the Domain with its Membership as Admin of the Root SC, and
the Node's own record with its sub-Block. The founding Node notarises all of it. Every Domain is founded; a copy, a
demonstration or a test is founded too, by a throwaway founder whose Key is kept with it. There is no unfounded state.
The Founding also makes the Domain's Public SC (Section 4.9), which the Domain's record names, and the founder's and the
founding Node's public records are in it.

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
5. Every Principal has an SC of its own, identified by the Principal's ID, on which it holds Read and Write without a
   Membership record (Section 3.3).
6. Every Node keeps a Record Index of the records it holds, which MAY leave out Observations, MUST NOT issue an ID it
   holds, and MUST NOT admit a record whose ID it holds with different content, unless the record declares under its
   Author's signature that it re-encrypts the one held; a duplicate ID found at any time is a Domain Exception, never
   resolved by dropping a record (records.md Section 2.7, exceptions.md Sections 2.3 and 5).
7. A Client talks only to its own Domain's Trusted Nodes: its reads of another Domain's SCs, and its writes into them,
   pass through its own Domain's Perimeter (peering.md Section 7.2).
8. Every Principal of a Domain holds Read in the Domain's Public SC, and Write to its own public records there, without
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

## 3. Principals

### 3.1. What a Principal is

A Principal is an actor, contained in exactly one Domain. Its PrincipalType is **user**, a person, or **system**, a
program: a device, an installation of an application, or a service; and nothing else. What sort of system a Principal
is, a device or an application, is said of it in its records, not part of its type.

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

Every Principal has an SC of its own, with the Principal's ID (Rule 5), holding its Memberships as the reverse of the
SCs' Memberships, and whatever the Principal keeps for itself. The Principal reads and writes it, and the Domain's Serve
and Replicate Nodes hold it by Rule 1. Its Memberships are not served outside the Domain, since they would show which
SCs the Principal is in and so where a Chinese Wall runs.

A Principal's **public records**, its record, its Devices, its Keys, signing and wrapping, the Delegations it has
granted and its profile, are in the Domain's Public SC (Section 4.9), where every Principal of the Domain reads them
(Rule 8), so that any Client can verify a colleague's signature, and from which they cross to each peer Domain to which
the Principal is exported (peering.md Sections 4.1 and 7.1). The Principal writes its own; an Owner changes its record,
to revoke it say, by Admin on the Root SC. An earlier version of this document kept them in the Principal's own SC,
whose record was the Principal's record.

### 3.4. Actor, Subject and Delegation

An operation is performed by its Actor, the Principal executing it, on behalf of its Subject, the Principal whose
authority is used. A request names both. When a person acts, on any of their Devices, the application signs with the
Key of that Device, which is the person's own, and no Delegation is involved: the Device is named as Actor beside the
Author for the audit trail, since it is what the Perimeter talked to, and nothing rests on it. What a machine does
on its own account, polling, replicating, notarising, its Node does as itself, both Actor and Subject, as a device
does. A Delegation is needed only for a machine acting in the person's name while the person is away or did not
approve the action, as when an application carries out later a change its user scheduled: then the Actor alone signs,
and names a Delegation.

A Delegation is a record in the Subject's SC, signed by the Subject, which permits a named Actor to act for it with a
named set of Permissions, which MUST NOT include Admin. It ends when the Subject revokes it or when the Subject's
Membership in the SC concerned ends, whichever is first. Its Object ID is the Compound ID of the Subject and the Actor
(records.md Section 2.2), so a Subject has one Delegation to each Actor, changed and revoked by new Versions. The Author
of a Version (records.md Section 3.1) is its Subject; the Actor is recorded beside it.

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

## 4. Security Contexts

### 4.1. Definition

An SC is a set of members, each with Permissions, and the keys by which its records are protected, and nothing else.
Every Object is in exactly one SC, through its Sequence (Rule 4), and an SC names exactly one CipherSuite which
everything within it follows, and one ConflictResolutionPolicy, which says whether Observations from different Keys are
settled by the standard tie-break or put to a person (records.md Section 6.4). Its record also says whether it handles
its own Exceptions, in a Domain Exceptions Sequence it names, or names an exceptions parent, fixed when it is made,
which MUST hold Admin on it, and whose handler handles its Exceptions too; the Root SC always handles its own
([exceptions.md](exceptions.md) Section 3.1). It is not an application: bruce-db neither knows nor checks which
application uses which SC. An application MAY keep SCs of its own, as a convention it uses to find them, not a
requirement of bruce-db.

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
Domain, so the Root SC is the parent of every SC, whether or not an Edge is written, and the SCs are a tree with the
Root SC at its root. The tree has loops: an SC MAY join an SC above it, or two SCs each other, and the graph is drawn
as a tree with loops rather than as an arbitrary graph. Loops are safe because of the intersection: going round a loop
can only remove Permissions, never add them; without it, two Edges in a loop could lift a member of one SC to the
Permissions the other grants. The intersection is also what makes groups safe to use: a team SC whose leads hold Admin
in it can be given Read in a project SC without its leads holding Admin there.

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
on the Root SC, plus what flows along Edges from the SCs it is in: a few reads, bounded by the graph's depth, never a
walk over the Domain. The validity of each record was decided when the record was admitted, so that an access decision
is a read of the current records and never a replay of history.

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
Domain holds Read, and Write to its own public records, without a Membership record (Rule 8). It holds every Principal's
public records (Section 3.3), each naming the Principal it concerns, which the Perimeter admits only from that
Principal, an Admin of the Public SC or an Owner. It is the Domain's directory of its people: what each of them may see
of the others, and the Keys by which any of them verifies another's signature.

It is never covered by a Peering as a whole, and a Perimeter refuses a Peering record which would cover it. A peer
follows it as one SC, with a Lane for each of the sending Domain's Trusted Nodes whatever the number of Principals, and
the sending Nodes serve the peer only the records of Principals exported to it, and of their own Principals, which are
always exported (peering.md Sections 4.1 and 7.1), skipping the rest as a Client is served only what it may read. Which
of its people another Domain can see is therefore one decision.

## 5. Policies and Bindings

A **Policy** is a named meaning with an ID, published as a record: the ID, a name, a description for people and, where
bruce-db implements it, the form the code knows and the parameters a Binding supplies. bruce-db publishes the Policies
every Domain may use in the Registry Domain, with IDs `1-000-001-000` to `1-000-001-ZZZ` (bruce-id.md Section 6.3);
anyone MAY publish a Policy of their own in their own Domain, understood by their own code. A Policy is used in one of
two ways:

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
claim cites one, and which claims a reader accepts, from whom, is the reader's choice. Identity's records are not yet
designed (Section 8).

A **Binding** is a Domain's application of a Policy: a signed record in the Root SC, or in an SC for what concerns only
it, naming the Policy's ID and giving its parameters, which SCs, which Principals, how many, which period. Bindings are
the users' own limits on their Domain and bind everyone, Owners included. A Binding which is a test is applied when a
record is admitted, against the Bindings in force at that time, never afterwards. A Binding is marked **critical** or
not: a Trusted Node which does not know a critical Binding's Policy MUST refuse to serve the Domain rather than admit
records under a Policy it cannot apply, and an uncritical Binding of a Policy a Node does not know is a label to that
Node. Every Binding, whatever its Policy, carries the fields every Binding has, its ID, its Policy and whether it is
critical (record-types.md Section 4.5), so that a Node can read those of a Binding whose Policy it does not know. A
Binding which lacks them, or which cannot be read at all, is refused at admission like any malformed record; one which
nevertheless reaches a Node, by Replication or under a Peering, fails closed: the Node MUST treat it as critical,
refuse to serve the Domain, and report it, since a Binding it cannot read may be one it was meant to enforce.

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
from one index to another. A Principal's own indexes are stored under the hash key Kind `principal`, and the rest under
`security` (records.md Section 8). A System Entity's record has the entity's own ID as its Object ID, or, for one
identified by two Entities, their Compound ID (records.md Section 2.2).

| Index | ID | In the SC of | Sort key | Written at the admission of |
| --- | --- | --- | --- | --- |
| The Domain's record | `1-000-003-000` | the Root SC | `-` | the Founding, and each change to it |
| The Domain's SCs | `1-000-003-001` | the Root SC | the SC's ID | an SC's record |
| The Domain's Principals | `1-000-003-002` | the Root SC | the Principal's ID | a Principal's record |
| The Domain's Nodes | `1-000-003-003` | the Root SC | the Node's Principal | a Node's record, with its sub-Block |
| The Domain's Bindings | `1-000-003-004` | the Root SC | the Binding's ID | a Binding |
| The Domain's Peerings | `1-000-003-005` | the Root SC | the peer Domain's ID | a Peering record |
| Foreign Principals | `1-000-003-006` | the Root SC | the Principal's ID | the first public record of a Principal of another Domain |
| An SC's record | `1-000-003-007` | each SC | `-` | the SC, and each change to it |
| An SC's member keys | `1-000-003-008` | each SC | the member's ID | a Membership, rotation, removal |
| An SC's Memberships | `1-000-003-009` | each SC | the member's ID | a Membership, its history kept |
| An SC's Sequences | `1-000-003-00A` | each SC | the Sequence's ID | a Descriptor |
| An SC's destruction Log | `1-000-003-00B` | each SC | the period | a destruction event |
| A Principal's record, Keys | `1-000-003-00C` | its SC | `-`, or a Key's or Device's ID | it, a Key, a Device |
| A Principal's Memberships | `1-000-003-00D` | each Principal's SC | the SC's ID | a Membership, the reverse entry |
| A Principal's Delegations | `1-000-003-00F` | the Public SC | the Actor's ID | a Delegation |

**The Root SC** holds only what is Domain-wide. By Rule 1 its readers are the Nodes with Serve or Replicate on it and
any SC given Read on it, such as an oversight SC; nobody else is served the Domain's Principals, SCs or Nodes as a list.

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
  peering.md. A Domain's Peerings are an index in the Root SC.
- Policies are published with well-known IDs, bruce-db's in the Registry Domain, and a Domain applies one by a Binding,
  which MAY be recorded in the SC it alone concerns and is critical or not.
- The Block's first ID is the Domain, its second the founding Owner and its third the Root SC.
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
- A Client talks only to its own Domain's Trusted Nodes (Rule 7), a Foreign Member's writes reaching the holding Domain
  by Transfer from its own; a Domain decides by the External Principals Policy which of its Principals may be Foreign
  Members elsewhere; another Domain's Principals are verified against their public records, which replicate under the
  Peering, not against Dossiers; and every Domain has a Public SC, which holds every Principal's public records,
  formerly in the Principal's own SC, and crosses to a peer only filtered by export (Rule 8).
- An SC says whether it handles its own Exceptions or names an exceptions parent which does (exceptions.md Section 3.1).
- A Founding has no start date: its records are in force from the time they were admitted, like every other, and data
  kept before the Domain existed is brought in signed now (backends.md Section 8). An earlier version of this document
  let a Founding name a start date, the Domain record's `since`, from which its records, Keys among them, were in force,
  which was the only way a Key could be current before it was made.

## 8. Open decisions

- [ ] **The Domain's ID as its Block's first ID** is a convention here; whether to make it a Rule, so that a Node can
      find a Domain's record from any ID it issued.
- [ ] **Sub-Blocks for Nodes**: whether every Trusted Node MUST have one, or a Domain with one Node may give it the
      whole Block, as a Private-range Domain in example-chat.md does.
- [ ] **Delegation's end**: on revocation or on the end of the Subject's Membership, as stated, or also on the roll of
      the Subject's Key which signed it.
- [ ] **Identity attestations**: the records by which one Principal attests to another's identity, each citing the
      Policy that says what the attester did, such as checking a passport in person, and where the evidence's details
      are kept, which are personal data and belong only in an encrypted SC (Section 5).
- [ ] **Threshold's signatures**: a Version has one Author's signature (records.md); how a record carries the further
      signatures a Threshold Binding requires, and how an action collects them, before anyone relies on Threshold.
- [ ] **Bindings in an SC other than the Root SC**: whether every Binding belongs in the Root SC, as foundations.md has
      it, so that the Perimeter finds them all in one place.

[bruce-id.md]: https://github.com/bruceskingle/bruce-id/blob/main/docs/bruce-id.md
