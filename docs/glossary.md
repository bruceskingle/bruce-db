# Glossary

Every term written with a capital letter in bruce-db's documents is defined here, and nowhere else, except the
terms of the identifier specification, which [bruce-id.md](bruce-id.md) defines in its own Terminology section.
Where a term is the subject of a document, the entry says which.

## Records ([records.md](records.md))

- **Record**: a JSON document in the store, with an identifier, a payload, a string holding bytes bruce-db never reads,
  and the fields the store acts on: a Version's value and the store's metadata about it.
- **Entity**: a single thing in the database. A **System Entity** is one bruce-db defines, such as a Principal or a
  Security Context; an **Application Entity** is one an application defines.
- **Object**: a thing with an identity which persists while its content changes, such as a meter's reading for one
  half hour as several devices report it. Every Object is in exactly one Security Context.
- **Version**: one immutable value of an Object. A record is a Version.
- **Observation**: a Version recorded by a Node of something it measured or fetched, as opposed to something made.
- **Absolute ID**: the ID of a Version, a Type 1 ID allocated by the Trusted Node which admitted it and never reused.
- **Object ID**: the ID every Version of one Object carries, by which "the latest" is named: the Absolute ID of the
  first Version of a made Object, a Timestamped ID constructed from the thing observed and the time, or the Compound ID
  of the two Entities a compound Object is identified by.
- **Compound ID**: a Type 8 Bruce ID, two Base IDs in a stated order, the Object ID of a record identified by a pair:
  a Membership by its Security Context and member, a Delegation by Subject and Actor, a Peering by the two Domains.
- **Predecessor**: the Absolute ID of the Version from which a Version was made.
- **Author**: the Principal under whose authority a Version was written; the Subject of the write.
- **Submission**: the part of a Version its Author composed and sent to a Trusted Node, before it had an Absolute ID:
  one JSON text in canonical form, carried as a SignedText with the Author's signature over its bytes beside it.
- **SignedText**: the scalar of a signed text, a submission or a Notary's or reviewer's statement: bytes composed once
  in canonical form and signed, kept exactly as written, a string on the wire and a byte string in a store, parsed by a
  reader for its fields and never serialised again (record-types.md Section 2, records.md Section 8).
- **Content Hash**: a Hash ID of a submission text's bytes, of the Type its Security Context's CipherSuite names, by
  which a Client names it until it has an Absolute ID, and by which its Notarisations name the Version. Never an
  identifier.
- **Version Time**: the time a Version is of, asserted by its author: the time observed, or the time of making or
  fetching; never the time of signing or storing.
- **Notarisation**: the statement a Trusted Node attaches to a record on admitting it to its Domain, with its own time:
  one JSON text, carried as a string with the Notary's signature over its bytes beside it. A record which crosses
  several Domains carries a chain of them, each naming the signature before it. A record a Trusted Node writes as its
  own Author carries none until it crosses a Perimeter. The **Notary** is the Trusted Node which made one.
- **Sequence**: the store's structure for a collection, one hash key holding records in sort key order: either the
  Versions of one Object, a **Version Sequence**, or a collection kept by an application, an **Application Sequence**.
- **Descriptor**: a Sequence's first record, which says what the Sequence is. The **Sequence ID** is the Descriptor's
  Absolute ID.
- **DataSet**: the part of an Application Sequence which an application works with as a unit, such as one month of
  readings; the **DataSetType** says how a Sequence is cut into DataSets.
- **Volume**: the records of a Sequence for one period of its sort key, the unit in which records are kept, copied,
  dropped and destroyed.
- **Kind**: the part of a hash key which says which of bruce-db's families of Sequences it belongs to.
- **Set**: an Application Sequence of IDs, an application's index of things it enumerates.
- **Blob**: a payload held outside the record files, with a pointer in a Sequence.
- **ConflictResolutionPolicy**: a Sequence's rule for choosing among several Versions of one Object, **Ordered** or
  **KeepAll**.
- **Owned Sequence**: a Sequence which only its **Owning Principal** may write to; everyone else writes a **Proposal**.

## Domains and security ([domains.md](domains.md))

- **Domain**: one owner's realm, whether a person's, a household's or an organisation's, holding the data of one or
  more applications. Validity is decided within a Domain, by its own Nodes, from its own records.
- **Principal**: an actor known to a Domain, with its own identifier: a person (a user Principal) or a device or
  installation of an application (a system Principal).
- **Security Context (SC)**: a set of Principals with permissions, within which Objects are held. Every Object is in
  exactly one.
- **Root SC**: a Domain's own Security Context, an ordinary one named in the Domain's record, which holds the Domain's
  records. A Permission held on it is held on every Security Context in the Domain.
- **Principal's SC**: the Security Context each Principal has of its own, with the Principal's ID, holding its record,
  Keys, Memberships and Delegations.
- **Owner**: a Principal with Admin on a Domain's Root SC.
- **Founding**: making a Domain and its first Owner in one operation, on one Trusted Node.
- **PrincipalType**: user, a person, or system, a program; nothing else.
- **Key**: a signing key pair belonging to a Principal, recorded in the Principal's SC with its own ID. A Principal has
  a current Key and MAY have retired ones; a Key is rolled when replaced.
- **Actor** and **Subject**: an operation is performed by its Actor, the Principal executing it, on behalf of its
  Subject, the Principal whose authority is used. They MAY be the same Principal.
- **Delegation**: a record signed by a Subject which permits a named Actor to act for it with named Permissions when
  the Subject is absent or did not approve the action itself; a present Subject signs with its own Key.
- **Permission**: one of **Read**, **Write**, **Admin**, **Replicate** and **Serve**, each independent of the others.
- **Membership**: a record in a Security Context stating that a Principal, or another Security Context, is a member of
  it with a set of Permissions; one per member, named by the Compound ID of the two, its history its Versions.
- **Edge**: a Membership whose member is another Security Context. The member is the **parent** and the SC it joins the
  **child**; Permissions flow from parent to child, intersected with the Edge's. The Root SC is the parent of every SC,
  and the SCs form a tree with loops. The **SCs under** an SC are its children, directly or through further Edges.
- **SecurityContextMemberKey**: a record in a Security Context wrapping the SC's key for one period for one member,
  under one of the member's Keys; how a member reads an encrypted SC. Removed with the Membership.
- **Foreign Member**: a member of a Security Context which is a Principal of another Domain, held under a Peering.
- **Rule**: a property which bruce-db makes true in every Domain and which no Policy can change.
- **Policy**: a named rule with a well-known ID, published as a record by bruce-db in the Registry Domain,
  `1-000-001-000` to `1-000-001-ZZZ`, or by anyone in their own Domain, with a description and, where the code enforces
  it, a form and parameters. bruce-db's are **Discretion**, **Threshold**, **Chinese Wall**, **Foreign Members**,
  **Retention** and **Review**.
- **Binding**: a Domain's application of a Policy, a signed record naming the Policy and its parameters, which binds
  everyone, Owners included, and is **critical**, so that a Node which does not know the Policy must refuse to serve, or
  not.
- **Dossier**: the public part of a Principal's SC, its record, Keys and Delegations, by which another Domain verifies
  its signatures over time ([peering.md](peering.md) Section 4.1).
- **CipherSuite**: a named set of cryptographic methods and their parameters: the hash, which is the one its signature
  scheme uses internally (records.md Section 2.5), the cipher, the signature
  scheme and the rest. A Security Context names exactly one, and nothing within it names an algorithm of its own.
- **Perimeter**: the Domain's boundary of trust, formed by its Trusted Nodes, through which every record enters once
  ([perimeters.md](perimeters.md)).
- **Ingestion**: a record entering its Domain for the first time, submitted by a Client and admitted by a Trusted Node.
- **Transfer**: a record of another Domain arriving under a Peering and admitted by this Domain's Trusted Node.
- **Review**: the Policy under which an SC's writes are passed to a **compliance function**, a Client with Read in the
  SC, before they are admitted.
- **Peering**: the bilateral agreement between two Domains to exchange a Security Context and those reachable from it,
  each Domain holding its own record of it, and saying whether Shared Secret protects the hops between them
  ([peering.md](peering.md)).
- **Card**: what one person gives another to be known to them: a Principal's record and Keys, its display name, and
  its Domain's record with its Blocks and endpoints; exchanged by any means, checked by fingerprint.
- **Pool**: the pre-shared key material two Domains hold under a Peering with Shared Secret, consumed and never reused.
- **Relay**: a Replica on a Peering's route, holding the records or one Shard of each and serving them by Cursor,
  trusted with nothing else.
- **Peering Security Context**: the Security Context each Domain keeps for one Peering, its management channel: the
  Domain's record, Block announcements and answers, copies about the shared Security Contexts, and other management
  traffic.
- **Public Key** security: records signed by their Author and by every Notary, and encrypted for their Security
  Context's members, protected wherever they rest, on computational assumptions; always in force.
- **Shared Secret** security: an additional layer on the hops nobody is trusted with, between Domains and to cloud
  stores: Wegman-Carter authentication under pre-shared key material, and Sharding for privacy, holding against
  unlimited computation.
- **Shard**: one of several pieces into which a record is split for a Node which is not trusted with it, such that
  fewer than a threshold of the pieces reveal nothing of the record.

## Nodes and replication

- **Node**: a running copy of bruce-db with a store, such as a device, an application or a cloud replica, which issues
  IDs from Blocks it holds. A **Trusted Node** is one the Domain trusts to hold its records and to decide for it.
- **Replica**: a Node whose Principal holds Replicate on a Security Context, holding a copy of it as written or one
  Shard of each record. A **Domain Replica** holds Replicate on the Root SC, and so a copy of the whole Domain.
- **Client**: a program which uses a Trusted Node through its API without being a Node of the Domain, such as an
  application composing submissions.
- **Replication**: the copying of records between Nodes, each pulling from a peer everything after the last change it
  saw.
