# Glossary

Every term written with a capital letter in bruce-db's documents is defined here, and nowhere else, except the terms of
the identifier specification, which [bruce-id.md] defines in its own Terminology section. Where a term is the subject of
a document, the entry says which.

## Records ([records.md](records.md))

- **Record**: a JSON document in the store, with an identifier, a payload, a string holding bytes bruce-db never reads,
  and the fields the store acts on: a Version's value and the store's metadata about it.
- **Entity**: a single thing in the database. A **System Entity** is one bruce-db defines, such as a Principal or a
  Security Context; an **Application Entity** is one an application defines.
- **Object**: a thing with an identity which persists while its content changes, such as a note, a bill or a Membership.
  Every Object is in exactly one Security Context.
- **Version**: one immutable value of an Object. Every record is a Version of an Object or an Observation, the two
  implementations of the **Record** interface, whose one required field is its `id` (records.md Section 2.2).
- **Observation**: a record of a thing at an instant, such as a meter's reading for a half hour. It has no Versions:
  every writer's record of the same thing at the same instant has the Observation's ID, and a Node keeps the one which
  wins the standard tie-break (records.md Section 6.3). Its ID MUST be an Indexed ID, whose Base ID is the ID of its
  **Observation Sequence**, which holds it and which that Base ID alone names, and whose Index is its sort key there, so
  that it is found from its ID alone (records.md Section 2.2).
- **Version ID**: a record's ID, allocated by the Node on which it was written, of whatever Type that Node chooses, or
  built from IDs allocated before, signed in its submission, and never reused. Only an Observation's records, and the
  first Versions of a compound Object, share one. Earlier called the Absolute ID.
- **Indexed ID**: a Bruce ID of Type 1, 2, 3 or 8, a Base ID followed by an **Index**: an Index the Base ID's holder
  allocates, earlier called the Suffix, a timestamp, or a second Base ID. Any other ID is a **Simple ID** (records.md
  Section 2.1).
- **Object ID**: the ID every Version of one Object carries, by which "the current Version" is named: its first
  Version's Version ID, which for a compound Object is the Compound ID of the two Entities it is identified by.
- **Compound ID**: a Type 8 Bruce ID, two Base IDs in a stated order, the Object ID of a record identified by a pair:
  a Membership by its Security Context and member, a Delegation by Subject and Actor, a Peering by the two Domains.
- **Predecessor**: the Version ID of a Version from which a Version was made. An Object's Versions and their
  Predecessors are a directed graph, which is their only order (records.md Section 6).
- **Head**: a Version of an Object which no Version held names as a Predecessor. One head is the Object's **current
  Version**; among several, concurrent ones, the standard tie-break chooses until they are resolved.
- **Record Index**: every Node's index from each ID it holds, a Version ID, an Object ID or an Observation's, to where
  its record is, by which references are followed and duplicate IDs found (Rule 5, records.md Section 2.7). Every record
  has an entry in the model, but a Node MAY leave Observations out, since their IDs give their place. Earlier called the
  index by ID.
- **Author**: the Principal under whose authority a Version was written; the Subject of the write.
- **Submission**: the part of a Version its Author composed, its IDs included, and sent to a Trusted Node: one JSON
  text, carried as a SignedText with the Author's signature over its bytes beside it.
- **SignedText**: the scalar of a signed text, a submission or a Notary's or reviewer's statement: bytes composed once,
  as one line, and signed, kept exactly as written, a string on the wire and a byte string in a store, parsed by a
  reader for its fields and never serialised again (record-types.md Section 2, records.md Sections 2.5 and 8).
- **Countersignature**: a signature over a submission's bytes followed by a statement's, each preceded by its length,
  which binds a Notary's or a reviewer's statement to the exact bytes it is about (records.md Section 3.1). It replaced
  the Content Hash.
- **Sort key**: the application's key, in the submission, which places a Version in its Application Sequence, such as
  the slot a reading is of; a label of what the record is about, which orders no Versions (records.md Section 3.2).
- **Signing time**: `signedAt`, the writer's clock when it signed a submission, by which a record with no Notarisation
  of its Domain is judged for which Keys were in force; never an order of Versions.
- **Notarisation**: the statement a Trusted Node attaches to a record on admitting it to its Domain, with its own time:
  one JSON text, carried as a string with the Notary's signature over its bytes beside it. A record which crosses
  several Domains carries a chain of them, each naming the signature before it. A record a Trusted Node writes as its
  own Author carries none until it crosses a Perimeter. The **Notary** is the Trusted Node which made one.
- **Sequence**: the store's structure for a collection, one hash key holding records in sort key order: either the
  Versions of one Object, a **Version Sequence**, or a collection kept by an application, an **Application Sequence**.
- **Descriptor**: a Sequence's first record, which says what the Sequence is. The **Sequence ID** is the Descriptor's
  Version ID.
- **DataSet**: the part of an Application Sequence which an application works with as a unit, such as one month of
  readings; the **DataSetType** says how a Sequence is cut into DataSets.
- **Volume**: the records of a Sequence for one period of its sort key, the unit in which records are kept and copied,
  and dropped by a Node for room; retention deletes by expiry, not by Volume.
- **Kind**: the part of a hash key which says which of bruce-db's families of Sequences it belongs to.
- **Set**: an Application Sequence of IDs, an application's index of things it enumerates.
- **Blob**: a payload held outside the record files, with a pointer in a Sequence.
- **ConflictResolutionPolicy**: an SC's rule for Observations from different Keys: **Settle**, the standard tie-break
  chooses and nothing is written, or **Resolve**, they are contention (records.md Section 6.4).
- **Standard tie-break**: the one rule every Node uses to choose among contending records: the later signing time, then
  the lowest Author ID, the lowest signing Key ID, the lower submission bytes and the lower signature bytes (records.md
  Section 6.1).
- **Contention**: records which contend, an Object's several heads or two records claiming one ID, a Domain Exception
  for an Admin, an Owner or the application to resolve (records.md Section 6.4).
- **Owned Sequence**: a Sequence which only its **Owning Principal** may write to; everyone else writes a **Proposal**.

## Domains and security ([domains.md](domains.md))

- **Domain**: one owner's realm, whether a person's, a household's or an organisation's, holding the data of one or
  more applications. Validity is decided within a Domain, by its own Nodes, from its own records.
- **Principal**: an actor known to a Domain, with its own identifier: a person (a user Principal) or a device or
  installation of an application (a system Principal).
- **Security Context (SC)**: a set of Principals with permissions, within which Objects are held. Every Object is in
  exactly one.
- **Root SC**: a Domain's own Security Context, an ordinary one named in the Domain's record, which holds the Domain's
  record and its own. A Permission held on it is held on every Security Context in the Domain, so nothing anyone might
  need to reach is kept in it (domains.md Section 6).
- **Directory SC**: the SC, made at Founding, which holds the Domain-wide indexes, its SCs, Principals, Nodes, Bindings,
  Peerings and Foreign Principals, so that reading them needs no Permission on the Root SC.
- **Nodes SC**: the SC, made at Founding, of which every Node of the Domain is a member, holding the Domain's
  sub-Blocks and their Proposals (domains.md Section 2.2).
- **Exceptions SC**: the SC, made at Founding, which handles the Domain Exceptions of every SC which leaves its own to
  it (exceptions.md Section 3.1).
- **Principal's SC**: the ordinary Security Context each Principal has of its own, named in its record, which it reads
  and writes by a Membership, holding its Memberships' reverse entries and what it keeps for itself; its public records
  are in the Public SC.
- **Authority**: a Principal in whose name others act, such as a corporation's treasury, which holds no Keys and signs
  nothing; its Actors write in its name under Delegations which those who govern it write (domains.md Section 3.1).
- **Attestation**: what one Principal, its **issuer**, says about a Principal, its **subject**, perhaps itself, as
  claims, kept in an SC's **directory**, whose members are its audience; it cites what the issuer did and lists the
  documents checked, and MAY carry images, the issuer's standing and the revocation list which may name it; it carries
  no Keys (domains.md Section 3.6).
- **Revocation list**: an issuer's optional list of the Attestations it has revoked, each named by its Object ID, best
  effort or maintained (domains.md Section 3.6).
- **DirectoryInfo**: an Attestation by a Principal about itself, for one audience; a Principal has one in the Public SC
  and as many others as it has audiences.
- **Owner**: a Principal with Admin on a Domain's Root SC.
- **Founding**: making a Domain and its first Owner in one operation, on one Trusted Node.
- **PrincipalType**: user, a person, or system, a program; nothing else.
- **Key**: a key pair belonging to a Principal, for signing or for wrapping, recorded in the Domain's Public SC with its
  own ID and naming the CipherSuite it is for and its Device; a user Principal holds a current one for each suite and
  use on each Device, a system Principal one, with retired and revoked ones. Its public half is a list of the suite's
  components' raw encodings; its private half is a seed, made on its machine and never leaving it.
- **Device**: a computer or phone from which a user Principal acts, recorded in the Domain's Public SC, holding Keys of
  the Principal's own; an **enrolling** Device may enrol and revoke others. A machine which also keeps a store is a Node
  with a system Principal of its own, which the Device record names.
- **Recovery Key**: a user Principal's signing and wrapping Keys derived from a recovery seed printed as SLIP-39
  shares and kept offline; every wrap for the Principal is made for it too, and it may enrol and revoke Devices.
- **Key Store**: the component on each machine which keeps its private keys, signs inside itself and unwraps; on a
  computer or phone an encrypted COSE file whose key the platform protects, on a capture device its NVS.
- **Actor** and **Subject**: an operation is performed by its Actor, the Principal executing it, on behalf of its
  Subject, the Principal whose authority is used. They MAY be the same Principal.
- **Delegation**: a record which permits a named Actor to act in its Subject's name with named Permissions, signed by
  the Subject, for a machine acting while its person is away or did not approve the action, or written by an Admin of
  an authority's SC, for a person acting for the authority; a person signs with the Key of the Device they use, and a
  machine acting on its own account acts as its own Node.
- **Permission**: one of **Read**, **Write**, **Admin**, **Replicate** and **Serve**, each independent of the others.
- **Membership**: a record in a Security Context stating that a Principal, or another Security Context, is a member of
  it with a set of Permissions; one per member, named by the Compound ID of the two, its history its Versions.
- **Edge**: a Membership whose member is another Security Context. The member is the **parent** and the SC it joins the
  **child**; Permissions flow from parent to child, intersected with the Edge's. The Root SC is the parent of every SC,
  and the SCs form a tree with loops. The **SCs under** an SC are its children, directly or through further Edges.
- **SecurityContextMemberKey**: the record in a Security Context by which a member reads an encrypted SC: one for each
  of the member's wrapping Keys, one per Device and one for its Recovery Key, named by the Compound ID of the SC and the
  Key, each Version wrapping one SC Key. No Version is written for a member once removed.
- **SC Key**: an encrypted Security Context's key, random and numbered within the SC, under which everything written is
  encrypted until a rotation or a removal makes a new one; a member holds each one it may read, through
  SecurityContextMemberKeys, and all are destroyed when the SC is deleted (protection.md Section 6.2).
- **Expiry**: a record's time to live, `expires`, optional, chosen by its writer; the current Version's is its Object's,
  and every Node deletes the Object once it has passed. Honoured by default, overridden only by its Domain's Retention
  Bindings (protection.md Section 6.6).
- **Wrapping Key**: a Principal's key agreement Key, one on each of its Devices, under which an SC's keys are wrapped
  for it; distinct from its signing Keys.
- **Foreign Member**: a member of a Security Context which is a Principal of another Domain, held under a Peering, while
  that Domain exports the Principal (peering.md Section 7). It reads and writes through its own Domain's Trusted Nodes.
- **Export**: a Domain's decision that one of its Principals may be a Foreign Member of a peer's SCs, by the External
  Principals Policy, by default and per peer, and per Principal by an **Export record** in the Peering Security Context;
  an exported Principal's **public records**, its record, Keys, Devices, Delegations and DirectoryInfo for the Domain,
  replicate to the peer (peering.md Section 7.1).
- **Owning Domain**: the Domain whose SC a record is in, which its hash key names (records.md Sections 4.4 and 8).
- **Public SC**: the SC which holds every Principal's public records, which every Principal of the Domain reads without
  a Membership, each writing only its own (Rule 7), and which crosses to a peer only filtered by export (domains.md
  Section 4.9).
- **Rule**: a property which bruce-db makes true in every Domain and which no Policy can change.
- **Policy**: a named meaning with a well-known ID, published as a record by bruce-db in the Registry Domain,
  `1-000-001-000` to `1-000-001-ZZZ`, or by anyone in their own Domain, with a description and, where the code enforces
  it, a form and parameters. It is **bound**, applied by a Binding, or **cited**, named by a record as the basis on
  which its Author made it; one with no form is a label and can only be cited. bruce-db's are **Owner's Decision**,
  cited, and **Threshold**, **Chinese Wall**, **Foreign Members**, **External Principals**, **Retention** and
  **Review**, bound.
- **Binding**: a Domain's application of a Policy, a signed record naming the Policy and its parameters, which binds
  everyone, Owners included, and is **critical**, so that a Node which does not know the Policy must refuse to serve, or
  not.
- **Dossier**: formerly, a Principal's public records fetched by ID from its Domain's endpoint; replaced by their
  replication under the Peering (peering.md Section 4.1).
- **CipherSuite**: a record naming a set of cryptographic methods and their parameters: the hash, no weaker than any its
  signature scheme uses internally (records.md Section 2.5), the signature scheme, the cipher and the rest; bruce-db's
  are published in the Registry Domain with IDs `1-000-002-000` to `1-000-002-ZZZ`. A Security Context names exactly
  one, by ID, and nothing within it names an algorithm of its own.
- **Perimeter**: the Domain's boundary of trust, formed by its Trusted Nodes, through which every record enters once
  ([perimeters.md](perimeters.md)).
- **Ingestion**: a record entering its Domain for the first time, submitted by a Client and admitted by a Trusted Node.
- **Transfer**: a record of another Domain arriving under a Peering and admitted by this Domain's Trusted Node.
- **Review**: the Policy under which an SC's writes are passed to a **compliance function**, a Client with Read in the
  SC, before they are admitted.
- **Peering**: the bilateral agreement between two Domains to exchange a Security Context and those reachable from it,
  each Domain holding its own record of it, and saying whether Shared Secret protects the hops between them
  ([peering.md](peering.md)).
- **Card**: what one person gives another to be known to them: a Principal's record and Keys, its DirectoryInfo, and
  its Domain's record with its Blocks and endpoints; exchanged by any means, checked by fingerprint.
- **Pool**: the pre-shared key material two Domains hold under a Peering with Shared Secret, consumed and never reused.
- **Relay**: a Replica on a Peering's route, holding the records or one Shard of each and serving them by Cursor,
  trusted with nothing else.
- **Tombstone**: a Version marking its Object deleted, added to its Versions rather than removing them; a Membership's
  is a Version with no Permissions. It crosses Domains as any Version does; a deletion never does (peering.md Section
  8).
- **Peering Security Context**: the Security Context each Domain keeps for one Peering, its management channel: the
  Domain's record, Block announcements and answers, copies about the shared Security Contexts, and other management
  traffic.
- **Public Key** security: records signed by their Author and by every Notary, and encrypted for their Security
  Context's members, protected wherever they rest, on computational assumptions; always in force.
- **Shared Secret** security: an additional layer on the hops nobody is trusted with, between Domains and to cloud
  stores: Wegman-Carter authentication under pre-shared key material, and Sharding for privacy, holding against
  unlimited computation.
- **Shard**: one of several pieces into which a record is split for a Node which is not trusted with it, such that fewer
  than a threshold of the pieces reveal nothing of the record; a SignedText signed by the Node which made it. A **Shard
  Group** is the n Replicas each holding one Shard of every record of a Domain.
- **Tag**: the Wegman-Carter authenticator a Shard carries across a hop under a Peering with Shared Secret, naming the
  pool and the offset of the one-time material it was made from; verified at the Perimeter and not kept.

- **Exception**: anything which cannot follow the normal flow (exceptions.md). A **Local Exception** is a Client Node's
  pending record refused, kept in its Local Exceptions Sequence, which is never replicated, and resolved by the Client
  Node, such as by **re-encryption** under a new SC Key, or by its user (Section 2). A **Domain Exception** is
  contention or a fault, such as an ID issued twice, kept in an SC's **Domain Exceptions Sequence** for an Admin, an
  Owner or the application to resolve: bruce-db's own kind of record, named by a Type 9 ID, whose state is worked out
  from all its **reports** and **resolutions** (Section 3). Earlier, a fault was an **Incident**.
- **Exceptions parent**: the SC, named when an SC is made, whose handler handles the SC's Domain Exceptions where it
  does not handle its own; it gives no Permission on the SC (exceptions.md Section 3.1).
- **Quarantine**: records kept and served to nobody as what they claim to be, while a Domain Exception about them is
  open (exceptions.md Section 4).

## Nodes and replication

- **Node**: a running copy of bruce-db with a store, such as a device, an application or a cloud replica, which issues
  IDs from Blocks it holds. A **Trusted Node** is one the Domain trusts to hold its records and to decide for it.
- **Replica**: a Node whose Principal holds Replicate on a Security Context, holding a copy of it as written or one
  Shard of each record. A **Domain Replica** holds Replicate on the Root SC, and so a copy of the whole Domain.
- **Client**: the program a person uses, such as an application. With no store of its own it is a **Client**, using a
  Trusted Node through its API; with one it is a **Client Node**, a Node which holds a sub-Block, writes offline and
  admits nothing (perimeters.md Section 3).
- **Pending**: a record a Client Node has written and holds, with its IDs and signature, which no Trusted Node has yet
  admitted (records.md Section 4.5); a Notarisation of its Domain, added to its metadata, ends it.
- **Replication**: the copying of records between Nodes, each pulling from a peer everything after the last change it
  saw.
- **Journal**: a Node's numbered record of what its store has stored, 1, 2, 3 with no gap, served as its **feed**; the
  numbers belong to the store's **generation**, which changes when it is restored or rebuilt.
- **Cursor**: what a reader keeps for each Node or Lane it pulls from: the Node, the generation and the last number
  received.
- **Lane**: in a store with several writers, the Journal of one Node's writes into one Security Context, with its own
  dense numbering.
- **Full Copy**: a reader's walk of the current state of what it may see, a Volume at a time, from a **watermark**,
  followed by catching up from the watermark; made when it has no Cursor or is too far behind.

[bruce-id.md]: https://github.com/bruceskingle/bruce-id/blob/main/docs/bruce-id.md
