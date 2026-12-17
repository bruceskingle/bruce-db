# Record types: the schema

## 1. Introduction

### 1.1. Purpose and scope

This document is the first draft of the schema of bruce-db's own records, written in the GraphQL schema language, with
an example of each type. It covers the record: the submission an Author composes, the reviewer's and the Notary's
statements, the Version, and the record as stored ([records.md](records.md)); the System Entities a Domain keeps,
Domain, Principal, Key, Delegation, Security Context, Membership and Edge, Policy, Binding, Node, Peering, Pool and
Descriptor ([domains.md](domains.md), [peering.md](peering.md)); the Registry's Allocation and Contact
([registry.md](registry.md)); the messages of the Peering Security Context; and the messages on the wire between a
Client, a Trusted Node, a compliance function and a relay ([perimeters.md](perimeters.md)). Application payloads are not
covered: bruce-db never reads them, and their schemas are the applications' own (records.md Section 9).

The schema is the definition the code is to be generated from, by bruce-graphql from the schema alone, with no query;
until that generator handles everything here this document is the schema's home, and when it does the schema moves to a
file of its own and this document keeps the examples and the prose. Where this document and the prose documents differ,
the prose is the newer until the schema is reconciled, which Section 8 lists.

### 1.2. Conventions

The schema language is GraphQL's, used as a data definition and not as a query language: there is no Query type, and a
type is a record's shape. The document reads from the parts to the whole: each type is defined before the type which
holds it, so that nothing is referred to before it has been seen. Every field is non-null unless its description says
when it is absent; an absent field is left out of the JSON. Names are lowerCamelCase for fields and PascalCase for
types. Enum values are UPPER_SNAKE_CASE, as GraphQL writes them and as bruce-graphql writes them in JSON, so `"kind":
"WRITE"` in a record is the `WRITE` value of `AdmissionKind` here. A `BruceId` is a Bruce ID in any text form on the
wire, held in one fixed-width form in a store (bruce-id.md Section 3.3); Type 0 IDs in the examples are in the Short
form. Anything signed, a submission or a statement, is carried as one JSON text in a string field with its signature
beside it, and a payload as a string of bytes (Section 3); the schema gives each text's shape as a type, and the
examples show the text pretty-printed beside the envelope which carries it. A message on the wire carries `__typename`
first, naming its type in Section 7, as bruce-graphql tells the types of an interface apart. The examples are the
objects of [example-chat.md](example-chat.md), whose Content Hashes are real. Terms in capitals are defined in the
[glossary](glossary.md).

## 2. Scalars and shared types

```graphql
"A Bruce ID in any text form; a store holds one fixed-width form."
scalar BruceId
"An instant, RFC 3339 in UTC, with fractional seconds where the source has them."
scalar Time
"A calendar date, YYYY-MM-DD."
scalar Date
"An ISO 8601 duration, such as P1M or P7D."
scalar Duration
"Bytes, written in JSON as Base64."
scalar Bytes
"""
A signed text: the bytes a signer composed as one JSON text, one line with no line break (records.md Section 2.5), and
signed, kept exactly as written and never serialised again. On the wire and in these examples it is a JSON string. A
store holds it in whatever byte-string form it has and gives back the same bytes (records.md Section 8). A reader parses
it into the type its field names for the fields, and hashes or verifies the bytes themselves; the signature over it is
always carried beside it, never inside.
"""
scalar SignedText
"""
One component of a public key, in that component's own standard encoding, Base64 without padding, with no algorithm
identifier: a Key's suite says which component each entry of its list is, and the entry's length is fixed by it
(protection.md Section 4.3).
"""
scalar PublicKey

"A signature: the Key which made it, by ID, and its value. The scheme is the Security Context's CipherSuite's."
type Signature {
  key: BruceId!
  value: Bytes!
}

"The five Permissions, independent of one another (domains.md Section 4.2)."
enum Permission { READ WRITE ADMIN REPLICATE SERVE }

"What a network endpoint serves: the feed to pull, submissions, or Dossiers."
enum EndpointService { PULL SUBMIT DOSSIER }

"A network endpoint of a Domain or a Node, and what it serves."
type Endpoint {
  url: String!
  serves: [EndpointService!]!
}
```

```json
{
  "key": "Z-J70-000-008",
  "value": "Lk3fWq9pZr…"
}
```

```json
{
  "url": "https://aa.example/bruce-db",
  "serves": [
    "PULL",
    "SUBMIT",
    "DOSSIER"
  ]
}
```

## 3. The record, from the inside out

Every record a store holds is a Version with its metadata (records.md Section 3). The Version holds what the Author
composed and signed and the identifiers the Trusted Node assigned; the metadata holds the Notarisations the record has
gathered, each a statement a Notary composed and signed, carrying the reviewer's signed statement where there was a
review. Everything signed is carried as a `SignedText` (Section 2), one text in a field which is a string on the wire,
with its signature beside it, never inside it: the signer composes the text once, as one line, and signs its bytes; a
verifier hashes or verifies the bytes it finds in the field, and nothing is ever serialised again to check anything
(records.md Sections 2.5 and 3.1). A reader parses the text into its type for the fields. This section defines each text
and its envelope in the order they are made: the submission, the review, the Notarisation, the Version, and the record
as stored.

### 3.1. The submission

The Author's Client composes a `Submission` as one line of JSON and signs its bytes. The payload inside it is a string
holding the bytes the Author wrote, never JSON embedded in the submission, so that the bytes a reader hands to an
application, or decrypts, are the bytes in the record, with no canonicalisation of application JSON anywhere, and so
that a clear and an encrypted payload have one shape, which no store parses or normalises. The cost, that a store can
never index a field inside a payload, is bruce-db's position anyway: Sequences and Sets are the indexes.

```graphql
"What the Author's Client composed and signed: the shape of the submission text."
type Submission {
  sequence: BruceId!
  securityContext: BruceId!
  author: BruceId!
  """
  Who executed the write when not the Author itself: the Device a person wrote from, for audit only, or a Principal
  acting in the Author's name, which holds a Delegation and signs where the Author did not (domains.md Section 3.4).
  """
  actor: BruceId
  "The Object's ID, for a Version of an Object, equal to the Version ID for its first Version; absent for an Observation."
  objectId: BruceId
  "Version IDs of the Versions this one was made from; empty for a first Version."
  predecessors: [BruceId!]!
  versionTime: Time!
  "What the payload's bytes are: a media type, such as application/json."
  contentType: String!
  "The payload as the Author wrote it: the text itself in a clear SC; Base64 of the ciphertext in an encrypted one."
  payload: String!
  "In an encrypted SC: the period of the SC's Chain whose key encrypted the payload, and the nonce."
  keyPeriod: Int
  nonce: Bytes
}
```

Alice's submission text, in a clear Security Context (example-chat.md Section 2):

```json
{
  "sequence": "Z-J70-000-007",
  "securityContext": "Z-J70-000-006",
  "author": "Z-J70-000-001",
  "actor": "Z-J70-000-004",
  "predecessors": [],
  "versionTime": "2026-12-04T09:15:30Z",
  "contentType": "application/json",
  "payload": "{\"schema\":\"Z-J70-000-00B\",\"text\":\"Hi Bob, are you free at 3?\"}"
}
```

### 3.2. The review

Where the Security Context is under Review (domains.md Section 5), the compliance function reads the submission and
composes a `ReviewStatement` naming it by its Content Hash, the Hash ID of the submission text's bytes of the Type its
CipherSuite names, Type 5 in Suite 1, (records.md Section 2.5), and signs the statement's bytes with its own Key. The
`Review` is the statement text with the signature beside it (perimeters.md Section 5).

```graphql
enum Decision { ACCEPT REJECT }

"The shape of a Review's statement text."
type ReviewStatement {
  "The Content Hash of the submission reviewed."
  contentHash: BruceId!
  reviewer: BruceId!
  decision: Decision!
  reason: String
}

"A compliance function's decision: a ReviewStatement as one JSON text, with the function's signature over its bytes."
type Review {
  "A ReviewStatement as the reviewer composed it; the bytes its signature covers."
  statement: SignedText!
  signature: Signature!
}
```

The compliance function's statement text, and the Review which carries it (example-chat.md Section 3):

```json
{
  "contentHash": "510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD",
  "reviewer": "Z-J70-000-005",
  "decision": "ACCEPT"
}
```

```json
{
  "statement": "{\"contentHash\":\"510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD\",\"reviewer\":\"Z-J70-000-005\",\"decision\":\"ACCEPT\"}",
  "signature": {
    "key": "Z-J70-000-00D",
    "value": "Tq8wNc2vHd…"
  }
}
```

### 3.3. The Notarisation

A Trusted Node which admits a record composes a `NotaryStatement`: who it is, when, the Version's identifiers, the
submission's Content Hash, which binds the statement to the submission's bytes, what it admitted, and the signature of
the Notarisation before it where the record came from another Domain, so that the chain is by value. The Node signs the
statement's bytes with its own Key; the `Notarisation` is the text with the signature beside it (records.md Section 4).
On a write under Review the statement carries the `Review` exactly as the reviewer signed it, a text with its signature,
so that one Notarisation holds two envelopes, one inside the other.

```graphql
enum AdmissionKind { WRITE TRANSFER }

"What a Notary admitted: a write by an Author, or a transfer under a Peering."
type Admitted {
  kind: AdmissionKind!
  "On a write: the Author."
  author: BruceId
  "On a write under Review: the reviewer's signed decision (perimeters.md Section 5)."
  review: Review
  "On a transfer: the Peering, the Domain it came from, and the routes the Shards took."
  peering: BruceId
  from: BruceId
  routes: [Int!]
}

"The shape of a Notarisation's statement text."
type NotaryStatement {
  notary: BruceId!
  domain: BruceId!
  time: Time!
  "The Version's identifiers: assigned by this Notary on a write, confirmed by it on a transfer."
  absoluteId: BruceId!
  objectId: BruceId!
  "The Content Hash of the submission, binding the statement to the Version's bytes."
  contentHash: BruceId!
  admitted: Admitted!
  """
  The signature before this one in the chain, so that the chain is by value: the previous Notarisation's, or the
  Author's for the first Notarisation of a record its own Node admitted without one (records.md Section 4.2); absent
  for the first Notarisation of a record submitted to a Node by another Author.
  """
  previous: Bytes
}

"A Trusted Node's statement that it admitted the record, as a text it composed, with its signature over that text."
type Notarisation {
  "A NotaryStatement as the Notary composed it; the bytes its signature covers."
  statement: SignedText!
  "The Notary's signature over the statement's bytes."
  signature: Signature!
}
```

AA's Node's statement text, the Review within it, and the Notarisation which carries it (example-chat.md Section 4):

```json
{
  "notary": "Z-J70-000-002",
  "domain": "Z-J70-000-000",
  "time": "2026-12-04T09:15:31.204Z",
  "absoluteId": "10000000000000000ZJ7000000200000000000000000000000CR7",
  "objectId": "10000000000000000ZJ7000000200000000000000000000000CR7",
  "contentHash": "510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD",
  "admitted": {
    "kind": "WRITE",
    "author": "Z-J70-000-001",
    "review": {
      "statement": "{\"contentHash\":\"510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD\",\"reviewer\":\"Z-J70-000-005\",\"decision\":\"ACCEPT\"}",
      "signature": {
        "key": "Z-J70-000-00D",
        "value": "Tq8wNc2vHd…"
      }
    }
  }
}
```

```json
{
  "statement": "{\"notary\":\"Z-J70-000-002\",\"domain\":\"Z-J70-000-000\",\"time\":\"2026-12-04T09:15:31.204Z\",\"absoluteId\":\"10000000000000000ZJ7000000200000000000000000000000CR7\",\"objectId\":\"10000000000000000ZJ7000000200000000000000000000000CR7\",\"contentHash\":\"510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD\",\"admitted\":{\"kind\":\"WRITE\",\"author\":\"Z-J70-000-001\",\"review\":{\"statement\":\"{\\\"contentHash\\\":\\\"510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD\\\",\\\"reviewer\\\":\\\"Z-J70-000-005\\\",\\\"decision\\\":\\\"ACCEPT\\\"}\",\"signature\":{\"key\":\"Z-J70-000-00D\",\"value\":\"Tq8wNc2vHd…\"}}}}",
  "signature": {
    "key": "Z-J70-000-00F",
    "value": "9hR2Km5xBt…"
  }
}
```

### 3.4. The Version

The `Version` is the record's value: the submission text and the Author's signature as submitted, plus the identifiers
the Trusted Node assigned. It is immutable and identical on every copy (records.md Section 3.3).

```graphql
"The value: identical on every copy."
type Version {
  absoluteId: BruceId!
  objectId: BruceId!
  "The Submission as the Author composed it; the bytes the Author's signature and the Content Hash cover."
  submission: SignedText!
  "The Author's signature over the submission's bytes."
  signature: Signature!
}
```

```json
{
  "absoluteId": "10000000000000000ZJ7000000200000000000000000000000CR7",
  "objectId": "10000000000000000ZJ7000000200000000000000000000000CR7",
  "submission": "{\"sequence\":\"Z-J70-000-007\",\"securityContext\":\"Z-J70-000-006\",\"author\":\"Z-J70-000-001\",\"actor\":\"Z-J70-000-004\",\"predecessors\":[],\"versionTime\":\"2026-12-04T09:15:30Z\",\"contentType\":\"application/json\",\"payload\":\"{\\\"schema\\\":\\\"Z-J70-000-00B\\\",\\\"text\\\":\\\"Hi Bob, are you free at 3?\\\"}\"}",
  "signature": {
    "key": "Z-J70-000-008",
    "value": "Lk3fWq9pZr…"
  }
}
```

### 3.5. Metadata and the stored record

The `Metadata` is what the store keeps beside the value and may add to as the record travels: the Content Hash, the Node
through which the record came, and the Notarisations, one per Perimeter crossed, in order, never removed. The
`StoredRecord` is the two together under the keys the store finds them by (records.md Section 8).

```graphql
"What the store keeps beside the value, and may add to as the record travels."
type Metadata {
  "The Hash ID of the submission text's bytes, of the Type the CipherSuite names (records.md Section 2.5)."
  contentHash: BruceId!
  "The Node through which the record came, by its Principal's ID: its Lane."
  nodeId: BruceId!
  """
  One per Perimeter crossed, in order, never removed; empty for a record a Trusted Node wrote as its own Author and
  which has not yet crossed one (records.md Section 4.2).
  """
  notarisations: [Notarisation!]!
}

"A record as stored: its keys, its immutable value and the metadata the store keeps beside it."
type StoredRecord {
  "<Domain of origin>/<Kind>/<Sequence ID> (records.md Section 8)."
  hashKey: String!
  "The Version Time, then the Version ID."
  sortKey: String!
  value: Version!
  metadata: Metadata!
}
```

Alice's message as stored in AA, every member shown (example-chat.md Section 4):

```json
{
  "hashKey": "00000000000000000ZJ70000000/data/00000000000000000ZJ70000007",
  "sortKey": "2026-12-04T09:15:30Z/10000000000000000ZJ7000000200000000000000000000000CR7",
  "value": {
    "absoluteId": "10000000000000000ZJ7000000200000000000000000000000CR7",
    "objectId": "10000000000000000ZJ7000000200000000000000000000000CR7",
    "submission": "{\"sequence\":\"Z-J70-000-007\",\"securityContext\":\"Z-J70-000-006\",\"author\":\"Z-J70-000-001\",\"actor\":\"Z-J70-000-004\",\"predecessors\":[],\"versionTime\":\"2026-12-04T09:15:30Z\",\"contentType\":\"application/json\",\"payload\":\"{\\\"schema\\\":\\\"Z-J70-000-00B\\\",\\\"text\\\":\\\"Hi Bob, are you free at 3?\\\"}\"}",
    "signature": {
      "key": "Z-J70-000-008",
      "value": "Lk3fWq9pZr…"
    }
  },
  "metadata": {
    "contentHash": "510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD",
    "nodeId": "Z-J70-000-002",
    "notarisations": [
      {
        "statement": "{\"notary\":\"Z-J70-000-002\",\"domain\":\"Z-J70-000-000\",\"time\":\"2026-12-04T09:15:31.204Z\",\"absoluteId\":\"10000000000000000ZJ7000000200000000000000000000000CR7\",\"objectId\":\"10000000000000000ZJ7000000200000000000000000000000CR7\",\"contentHash\":\"510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD\",\"admitted\":{\"kind\":\"WRITE\",\"author\":\"Z-J70-000-001\",\"review\":{\"statement\":\"{\\\"contentHash\\\":\\\"510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD\\\",\\\"reviewer\\\":\\\"Z-J70-000-005\\\",\\\"decision\\\":\\\"ACCEPT\\\"}\",\"signature\":{\"key\":\"Z-J70-000-00D\",\"value\":\"Tq8wNc2vHd…\"}}}}",
        "signature": {
          "key": "Z-J70-000-00F",
          "value": "9hR2Km5xBt…"
        }
      }
    ]
  }
}
```

### 3.6. Payloads within records

A System Entity's record is a Version like any other, in a System Sequence of its Security Context: the types of
Sections 4 to 6 are the shapes of the JSON its payload carries. A device's sample is a Version in an Application
Sequence whose payload is the application's. Where a System Entity's record itself carries a part which is an
application's, the Descriptor's application part (Section 4.8), that part is carried as a `Payload`, with the same
fields a Submission carries its own in.

```graphql
"""
A payload carried inside a record, as a Submission carries its own (Section 3.1): bytes bruce-db never reads, encrypted
in an encrypted SC under the key of a period of the SC's Chain, which a member holds through a SecurityContextMemberKey
(Section 4.4).
"""
type Payload {
  "What the bytes are: a media type, such as application/json."
  contentType: String!
  "The bytes as their author wrote them: the text itself in a clear SC; Base64 of the ciphertext in an encrypted one."
  bytes: String!
  "In an encrypted SC: the period of the SC's Chain whose key encrypted the bytes, and the nonce."
  keyPeriod: Int
  nonce: Bytes
}
```

```json
{
  "contentType": "application/json",
  "bytes": "{\"about\":\"chat\",\"schema\":\"Z-J70-000-00B\"}"
}
```

## 4. System Entities

### 4.1. Domain

```graphql
"The Domain's record (domains.md Section 2.3). Its ID is its Block's first ID."
type Domain {
  id: BruceId!
  "Display name, self-issued."
  name: String
  "The Blocks the Domain holds, as Prefixes in Canonical characters; one unless a Reservation was used up."
  blocks: [String!]!
  "The Root SC, an ordinary SecurityContext (Section 4.4) whose CipherSuite this record follows; the Block's third ID."
  rootSecurityContext: BruceId!
  endpoints: [Endpoint!]!
}
```

```json
{
  "id": "Z-J70-000-000",
  "name": "Alice's household",
  "blocks": [
    "0000000000000000ZJ70000"
  ],
  "rootSecurityContext": "Z-J70-000-003",
  "endpoints": [
    {
      "url": "https://aa.example/bruce-db",
      "serves": [
        "PULL",
        "SUBMIT",
        "DOSSIER"
      ]
    }
  ]
}
```

The Domain record names its Root SC and the Root SC's record names its Domain, each by an allocated ID, so neither is
written first by necessity; Founding allocates both IDs before it writes either record (domains.md Section 2.4).

### 4.2. Principal and Key

```graphql
enum PrincipalType { USER SYSTEM }

"An actor the Domain knows (domains.md Section 3.1). Its record is its own SC's record."
type Principal {
  id: BruceId!
  domain: BruceId!
  type: PrincipalType!
  name: String
  "What sort of system Principal, said of it and not part of its type: device, installation, service."
  description: String
  "Present once revoked, with the Notary's time of the revocation."
  revoked: Time
}

enum DeviceStatus { ENROLLING ACTIVE REVOKED }

"""
A computer or phone from which a user Principal acts, in the Principal's SC, holding Keys of the Principal's own
(protection.md Section 4.5). Written and revoked only by an enrolling Device or the Recovery signing Key; the Version
which sets `status` ACTIVE marks the enrolment complete.
"""
type Device {
  id: BruceId!
  principal: BruceId!
  "What its owner calls it, to pick it from a list."
  name: String!
  "Whether it may enrol and revoke Devices."
  enrolling: Boolean!
  "The system Principal of the Node on it, if the machine keeps a store; revoked with the Device."
  node: BruceId
  status: DeviceStatus!
  "Present once revoked, with the Notary's time of the revocation."
  revoked: Time
}

enum KeyStatus { CURRENT RETIRED REVOKED }
"What a Key is for: signing, or receiving an SC's keys wrapped under it (protection.md Section 4)."
enum KeyUse { SIGNING WRAPPING }

"""
A key pair of a Principal, in the Principal's SC (domains.md Section 3.2): a signing Key, or the wrapping Key under
which an encrypted SC's keys reach it, for one CipherSuite. A user Principal holds a current Key for each suite and use
on each Device, and MAY hold a Recovery Key; a system Principal holds one for each suite and use. An SC which is a
member of another SC holds a wrapping Key too, with the SC as its principal (protection.md Section 4.2).
"""
type Key {
  id: BruceId!
  principal: BruceId!
  "The CipherSuite whose scheme this key is for."
  cipherSuite: BruceId!
  use: KeyUse!
  "The Device holding it; absent for a system Principal's, an SC's or a Recovery Key."
  device: BruceId
  "Whether it is the Principal's Recovery Key, derived from a seed kept on paper (protection.md Section 4.4)."
  recovery: Boolean!
  "One entry for each of the suite's components, in the suite's order (protection.md Section 4.3)."
  publicKey: [PublicKey!]!
  status: KeyStatus!
  "The Key this one replaced; the roll is signed by it. Absent for the first Key."
  rolledFrom: BruceId
}
```

Alice, her phone, one of her Devices, a Client with no store and so no system Principal, and the phone's current
signing and wrapping Keys:

```json
{
  "id": "Z-J70-000-001",
  "domain": "Z-J70-000-000",
  "type": "USER",
  "name": "Alice"
}
```

```json
{
  "id": "Z-J70-000-004",
  "principal": "Z-J70-000-001",
  "name": "Alice's phone",
  "enrolling": true,
  "status": "ACTIVE"
}
```

```json
{
  "id": "Z-J70-000-008",
  "principal": "Z-J70-000-001",
  "cipherSuite": "1-000-002-001",
  "use": "SIGNING",
  "device": "Z-J70-000-004",
  "recovery": false,
  "publicKey": [
    "Z9x2c3Ld…"
  ],
  "status": "CURRENT"
}
```

```json
{
  "id": "Z-J70-000-00Q",
  "principal": "Z-J70-000-001",
  "cipherSuite": "1-000-002-003",
  "use": "WRAPPING",
  "device": "Z-J70-000-004",
  "recovery": false,
  "publicKey": [
    "q4Rt7mWa…",
    "Hc0aVb5K…"
  ],
  "status": "CURRENT"
}
```

### 4.3. Delegation

```graphql
"""
A Subject's permission for an Actor to act in its name when the Subject is away, in the Subject's SC, signed by it
(domains.md Section 3.4). A machine acting on its own account acts as its own Node and needs none. Its Object ID is the
Compound ID of (subject, actor).
"""
type Delegation {
  subject: BruceId!
  actor: BruceId!
  "Never ADMIN."
  permissions: [Permission!]!
  "The SCs it covers; empty means every SC the Subject is in."
  securityContexts: [BruceId!]!
  "Present once revoked."
  revoked: Time
}
```

Alice's Delegation to AA's Trusted Node, used when it carries out a change she scheduled, while she is away:

```json
{
  "subject": "Z-J70-000-001",
  "actor": "Z-J70-000-002",
  "permissions": [
    "READ",
    "WRITE"
  ],
  "securityContexts": []
}
```

### 4.4. Security Context, Membership and Edge

```graphql
"A Security Context's record (domains.md Section 4.1); the Root SC's is one of these (Section 2.3)."
type SecurityContext {
  id: BruceId!
  domain: BruceId!
  name: String
  "The CipherSuite everything in the SC follows, by ID (Section 4.5; protection.md Section 3)."
  cipherSuite: BruceId!
  "Whether payloads in it are encrypted, under the keys of its Chain. Fixed when the SC is made, never changed."
  encrypted: Boolean!
  "In an encrypted SC: how long a key period runs, and after how long a new Chain starts (protection.md Section 6)."
  period: Duration
  rotation: Duration
}

"""
The start of one key period of an encrypted SC, written by the Admin's Client which started it (protection.md Section
6.2). Its Object ID is the Type 1 ID of the SC with the period's number as Index.
"""
type KeyPeriod {
  securityContext: BruceId!
  "Numbered within the SC from 1, never reused."
  period: Int!
  "The Version Time from which payloads are encrypted under this period's key."
  start: Time!
  "The Chain the period's key belongs to; a new Chain starts with a fresh key, derived from nothing before it."
  chain: Int!
}

enum MemberKind { PRINCIPAL SECURITY_CONTEXT }
enum MembershipStatus { ACTIVE REMOVED }

"""
A member of an SC with Permissions; an Edge when the member is an SC (domains.md Sections 4.3 and 4.4). Its Object ID
is the Compound ID of (securityContext, member); each change is a new Version.
"""
type Membership {
  securityContext: BruceId!
  member: BruceId!
  memberKind: MemberKind!
  "The member's Domain when it is a Foreign Member; absent for a member of this Domain."
  memberDomain: BruceId
  permissions: [Permission!]!
  status: MembershipStatus!
}

"""
The SC's key for one period, wrapped for one member under one of the member's wrapping Keys, one for each of its Devices
and one for its Recovery Key, by which the member reads the SC's payloads of that period and, the Chain running forward,
of the periods after it. Written by an Admin's Client when the Membership is granted and at each rotation, and by the
member's enrolling Device for a Device it enrols; removed with the Membership (domains.md Section 4.7). Periods are
numbered within the SC from 1 and never reused, so the period alone names the key. Its Object ID is the Compound ID of
(securityContext, wrappingKey): one Object per wrapping Key, each period's wrap a new Version (protection.md Section
6.3). foundations.md Section 8.6 calls this a Key Grant.
"""
type SecurityContextMemberKey {
  securityContext: BruceId!
  "The member: a Principal, or an SC which holds a wrapping key pair of its own."
  member: BruceId!
  "The member's Key the wrap is under."
  wrappingKey: BruceId!
  period: Int!
  wrapped: Bytes!
}
```

AA's Root SC, a clear one, whose CipherSuite the Domain's own records follow; the chat's Security Context, a clear one;
and AA's oversight Security Context, an encrypted one:

```json
{
  "id": "Z-J70-000-003",
  "domain": "Z-J70-000-000",
  "name": "Root",
  "cipherSuite": "1-000-002-001",
  "encrypted": false
}
```

```json
{
  "id": "Z-J70-000-006",
  "domain": "Z-J70-000-000",
  "name": "Chat with Bob",
  "cipherSuite": "1-000-002-001",
  "encrypted": false
}
```

```json
{
  "id": "Z-J70-000-00M",
  "domain": "Z-J70-000-000",
  "name": "Oversight",
  "cipherSuite": "1-000-002-003",
  "encrypted": true,
  "period": "P1M",
  "rotation": "P1Y"
}
```

The oversight Security Context's first key period, the start of its first Chain:

```json
{
  "securityContext": "Z-J70-000-00M",
  "period": 1,
  "start": "2026-11-01T00:00:00Z",
  "chain": 1
}
```

Bob's Membership in the chat, a Foreign Member, and the Edge by which AA's oversight Security Context reads it:

```json
{
  "securityContext": "Z-J70-000-006",
  "member": "ZM-XZ2-3N2-C00-000-000-000-000-002",
  "memberKind": "PRINCIPAL",
  "memberDomain": "ZM-XZ2-3N2-C00-000-000-000-000-001",
  "permissions": [
    "READ",
    "WRITE"
  ],
  "status": "ACTIVE"
}
```

```json
{
  "securityContext": "Z-J70-000-006",
  "member": "Z-J70-000-00M",
  "memberKind": "SECURITY_CONTEXT",
  "permissions": [
    "READ"
  ],
  "status": "ACTIVE"
}
```

Alice's SecurityContextMemberKey for the oversight Security Context under her phone's wrapping Key, under which she
reads its first period onwards on the phone; her other Devices and her Recovery Key have one each:

```json
{
  "securityContext": "Z-J70-000-00M",
  "member": "Z-J70-000-001",
  "wrappingKey": "Z-J70-000-00Q",
  "period": 1,
  "wrapped": "Yk2pFh6tNb…"
}
```

### 4.5. Policy, Binding and CipherSuite

```graphql
"The forms the code knows, each of which a Binding can apply; a Policy with none is a label, which can only be cited."
enum PolicyForm { THRESHOLD CHINESE_WALL FOREIGN_MEMBERS RETENTION REVIEW }

"""
A named meaning with a well-known ID (domains.md Section 5), bound by a Binding or cited by a record as the basis on
which its Author made it; bruce-db's are in the Registry Domain.
"""
type Policy {
  id: BruceId!
  name: String!
  description: String!
  "The form the code knows, when bruce-db implements the Policy; absent for a label."
  form: PolicyForm
}

"""
Lets an interface hold a record of a type the schema does not define, such as a Binding of another publisher's Policy:
it is read as the type `variant` names, with its typename and its JSON in the fields `typename` and `json` name
(bruce-graphql's README, "Unknown variants").
"""
directive @bruce_allow_unknown_variants(variant: String!, typename: String!, json: String!) on INTERFACE

"""
A Domain's application of a Policy, in the Root SC or in the SC it alone concerns (domains.md Section 5). Each Policy
form has a type implementing it with the parameters that form takes, told apart by `__typename`. A Policy published by
anyone else has a type of its publisher's, which a Node that does not know it reads as an `UnknownBinding`: it can
still see whether the Binding is critical, and refuses to serve the Domain if it is.
"""
interface Binding @bruce_allow_unknown_variants(variant: "UnknownBinding", typename: "type_name", json: "source") {
  id: BruceId!
  policy: BruceId!
  "A Node which does not know the Policy must refuse to serve the Domain."
  critical: Boolean!
  "What is needed to change this Binding: a Threshold Binding's ID, or absent for any Owner acting alone."
  changeRequires: BruceId
}

"The set approvals come from: the Owners, or the members of an SC holding a Permission."
type ApproverSet {
  owners: Boolean
  securityContext: BruceId
  permission: Permission
}

"A Binding of Threshold: an action needs this many approvals from the set."
type ThresholdBinding implements Binding {
  id: BruceId!
  policy: BruceId!
  critical: Boolean!
  changeRequires: BruceId
  "The sort of action: deleteDomain, ejectOwner, grantRead, or an application's."
  action: String!
  set: ApproverSet!
  count: Int!
}

"A Binding of Chinese Wall: no Principal may be in an SC of both sets."
type ChineseWallBinding implements Binding {
  id: BruceId!
  policy: BruceId!
  critical: Boolean!
  changeRequires: BruceId
  left: [BruceId!]!
  right: [BruceId!]!
}

"A Binding of Foreign Members: allowed or forbidden for the SC and the SCs under it; the nearest Binding governs."
type ForeignMembersBinding implements Binding {
  id: BruceId!
  policy: BruceId!
  critical: Boolean!
  changeRequires: BruceId
  securityContext: BruceId!
  allowed: Boolean!
}

"A Binding of Retention: the SC's records are destroyed after the period."
type RetentionBinding implements Binding {
  id: BruceId!
  policy: BruceId!
  critical: Boolean!
  changeRequires: BruceId
  securityContext: BruceId!
  period: Duration!
}

"A Binding of Review: the SC's writes are passed to the reviewer before they are admitted."
type ReviewBinding implements Binding {
  id: BruceId!
  policy: BruceId!
  critical: Boolean!
  changeRequires: BruceId
  securityContext: BruceId!
  reviewer: BruceId!
}
```

The Owner's Decision Policy as published, a label with no form, which the Registry's Allocations cite; then AA's
Review Binding for the chat:

```json
{
  "id": "1-000-001-000",
  "name": "Owner's Decision",
  "description": "The record's Author, an Owner of the Domain or a Node acting for one, decided what it records."
}
```

```json
{
  "__typename": "ReviewBinding",
  "id": "Z-J70-000-00N",
  "policy": "1-000-001-005",
  "critical": true,
  "securityContext": "Z-J70-000-006",
  "reviewer": "Z-J70-000-005"
}
```

```graphql
"""
A CipherSuite's record (protection.md Section 3): every algorithm and parameter an SC's protection depends on, named in
one place. bruce-db's are published in the Registry Domain; a Domain MAY publish its own for its own code.
"""
type CipherSuite {
  id: BruceId!
  name: String!
  "The Bruce ID Type of its Content Hashes: no weaker than any hash its signature scheme uses (records.md Section 2.5)."
  contentHashType: Int!
  signatureScheme: String!
  keyWrapping: String!
  recordCipher: String!
  chainDerivation: String!
  tagFamily: String!
  "How many bytes of a pool one tag consumes."
  poolBytesPerTag: Int!
  shardingField: String!
}
```

Suite 1, as bruce-db publishes it in the Registry Domain (protection.md Section 3.2):

```json
{
  "id": "1-000-002-001",
  "name": "Suite 1",
  "contentHashType": 5,
  "signatureScheme": "Ed25519 (RFC 8032)",
  "keyWrapping": "X25519 with HPKE base mode, HKDF-SHA-512, ChaCha20-Poly1305 (RFC 9180)",
  "recordCipher": "XChaCha20-Poly1305",
  "chainDerivation": "HKDF-SHA-512",
  "tagFamily": "Poly1305, one-time",
  "poolBytesPerTag": 32,
  "shardingField": "GF(2^8), points 1 to 255"
}
```

### 4.6. Node

```graphql
"""
A Trusted Node's record, in the Domain's Nodes index (domains.md Sections 2.1 and 6). Its Object ID is the Compound ID
of (domain, principal).
"""
type Node {
  domain: BruceId!
  "The Principal whose Keys sign its records."
  principal: BruceId!
  "The sub-Block it issues from, as a Prefix; widened by a new Version."
  subBlock: String!
  "The store's generation, which changes on a restore from backup (bruce-id.md Section 8)."
  generation: Int!
  endpoints: [Endpoint!]!
}
```

```json
{
  "domain": "Z-J70-000-000",
  "principal": "Z-J70-000-002",
  "subBlock": "0000000000000000ZJ70000",
  "generation": 1,
  "endpoints": [
    {
      "url": "https://aa.example/bruce-db",
      "serves": [
        "PULL",
        "SUBMIT"
      ]
    }
  ]
}
```

### 4.7. Peering and Pool

```graphql
enum PeeringDirection { SEND RECEIVE BOTH }
enum PeeringStatus { PROPOSED ACTIVE SUSPENDED ENDED }

"On the receiving side: the SC which must hold a Permission, through an Edge, in every SC shared."
type Oversight {
  securityContext: BruceId!
  requires: Permission!
}

"""
The split across routes: n Shards, one per route, any k of which reconstruct the record, while fewer than t reveal
nothing of it. n = k = t = 1 is one route and no split: the record travels whole.
"""
type Sharding {
  n: Int!
  k: Int!
  t: Int!
}

"Where this Domain's Trusted Nodes pull from: a relay per Shard, or the peer's endpoint for a direct pull."
type Route {
  shard: Int!
  url: String!
}

"One Domain's record of a Peering (peering.md Section 2.1). Its Object ID is the Compound ID of (domain, peer)."
type Peering {
  "This Domain, the record's holder."
  domain: BruceId!
  peer: BruceId!
  "The roots of what is exchanged; the SCs under them are covered too."
  securityContexts: [BruceId!]!
  direction: PeeringDirection!
  "On the receiving side: the SC which must hold Read, through an Edge, in every SC shared."
  oversight: Oversight
  """
  Present where the hops carry Shared Secret protection as well as the signatures every record has: the pool record
  (peering.md Section 4). A Peering without a pool tags nothing.
  """
  pool: BruceId
  "How the record is split across the routes; shards 1, reconstruct from 1, reveal nothing below 1 means not at all."
  sharding: Sharding!
  routes: [Route!]!
  status: PeeringStatus!
}

"A pool of pre-shared key material, named and accounted for; the material itself is never a record."
type Pool {
  id: BruceId!
  peering: BruceId!
  "Bytes in the pool."
  size: Int!
  "Bytes consumed by this Domain so far; persisted before each tag is sent."
  consumed: Int!
  "How the material was exchanged and what produced it."
  provenance: String!
}
```

BB's record of the Peering with AA (example-chat.md Section 5), and its pool:

```json
{
  "domain": "ZM-XZ2-3N2-C00-000-000-000-000-001",
  "peer": "Z-J70-000-000",
  "securityContexts": [
    "Z-J70-000-006"
  ],
  "direction": "BOTH",
  "oversight": {
    "securityContext": "ZM-XZ2-3N2-C00-000-000-000-000-005",
    "requires": "READ"
  },
  "pool": "ZM-XZ2-3N2-C00-000-000-000-000-006",
  "sharding": {
    "n": 2,
    "k": 2,
    "t": 1
  },
  "routes": [
    {
      "shard": 1,
      "url": "https://relay.provider-one.example/00000000000000000ZJ70000000"
    },
    {
      "shard": 2,
      "url": "https://relay.provider-two.example/00000000000000000ZJ70000000"
    }
  ],
  "status": "ACTIVE"
}
```

```json
{
  "id": "ZM-XZ2-3N2-C00-000-000-000-000-006",
  "peering": "ZM-XZ2-3N2-C00-000-000-000-000-004",
  "size": 1048576,
  "consumed": 204816,
  "provenance": "exchanged in person, 2026-11-20; hardware source"
}
```

### 4.8. Descriptor

```graphql
enum SequenceType { VERSION APPLICATION OBSERVATION }
enum DataSetType { SINGLE_RECORD LIST ORDERED_LIST MONTHLY MONTHLY_FIXED_SLOT MULTI_QUERY }
enum ObjectIdentification { MADE OBSERVED }
enum ConflictResolutionPolicy { ORDERED KEEP_ALL }

"A Sequence's first record, at sort key - (records.md Section 5.4). The Sequence's ID is its Version ID."
type Descriptor {
  securityContext: BruceId!
  sequenceType: SequenceType!
  "Absent for a Version Sequence."
  dataSetType: DataSetType
  identification: ObjectIdentification!
  conflictResolution: ConflictResolutionPolicy!
  "Present for an Owned Sequence."
  owningPrincipal: BruceId
  "Present for a Proposals Sequence: the Owned Sequence it proposes to."
  proposesTo: BruceId
  "The application's part, what the Sequence is about and its schema, carried as a payload is (Section 3.6)."
  application: Payload
}
```

The chat Sequence's Descriptor:

```json
{
  "securityContext": "Z-J70-000-006",
  "sequenceType": "APPLICATION",
  "dataSetType": "ORDERED_LIST",
  "identification": "MADE",
  "conflictResolution": "ORDERED",
  "application": {
    "contentType": "application/json",
    "bytes": "{\"about\":\"chat\",\"schema\":\"Z-J70-000-00B\"}"
  }
}
```

## 5. The Registry's records

```graphql
enum AllocationStatus { ALLOCATED RESERVED RETIRED PRIVATE_NOTICE }

"An Allocation, a Version in the Registry's Allocations Sequence (registry.md Section 2)."
type Allocation {
  blockPrefix: String!
  "The Reservation's Prefix; equal to blockPrefix if none."
  reservation: String!
  "A display name for the Block's Holder."
  name: String
  status: AllocationStatus!
  allocated: Date!
  "Present once retired."
  retired: Date
  "The Policy the Version cites as the basis of the decision; who decided is its Author."
  policy: BruceId!
  note: String
}

"One verification of a Block's contact address."
type Verification {
  time: Time!
  "What the code sent to the address proved: a new Block, a widening, a change of address."
  purpose: String!
}

"A Block's contact, in the encrypted Contacts SC."
type Contact {
  blockPrefix: String!
  address: String!
  verifications: [Verification!]!
}
```

```json
{
  "blockPrefix": "1J700000000000000000000",
  "reservation": "1J700000000000000000",
  "name": "Alice's household",
  "status": "ALLOCATED",
  "allocated": "2026-12-05",
  "policy": "1-000-001-000"
}
```

```json
{
  "blockPrefix": "1J700000000000000000000",
  "address": "bruce-id@example.com",
  "verifications": [
    {
      "time": "2026-12-05T10:02:11Z",
      "purpose": "new Block"
    }
  ]
}
```

## 6. The Peering Security Context's messages

```graphql
enum AnnouncementKind { SEEKING HELD }

"An announcement about a Block or Private Prefix (peering.md Section 6)."
type Announcement {
  kind: AnnouncementKind!
  prefix: String!
}

"The peer's answer to an announcement."
type Answer {
  prefix: String!
  accepted: Boolean!
  reason: String
}

"A Transfer this Domain refused."
type Refused {
  absoluteId: BruceId!
  "The check which failed, as perimeters.md Section 4.2 numbers them."
  check: String!
}

"A change of routes or Sharding, effective from a sequence number of the Peering's feed."
type RoutesChange {
  routes: [Route!]!
  sharding: Sharding
  from: Int!
}

"Suspension, resumption or ending."
type StatusChange {
  status: PeeringStatus!
  reason: String
}
```

```json
{
  "kind": "SEEKING",
  "prefix": "ZMXZ23N2D"
}
```

```json
{
  "prefix": "ZMXZ23N2D",
  "accepted": false,
  "reason": "within a Prefix held by another peer"
}
```

## 7. Messages on the wire

The messages between a Client and a Trusted Node, between a Trusted Node and a compliance function, and between a
Trusted Node and a relay, are never stored. Those between a Client, a Trusted Node and a compliance function implement
the `Message` interface and carry `__typename` first, naming their type, so that a reader of example-chat.md can find it
here. The compliance function's answer is a `Reviewed`, carrying its `Review` (Section 3.2). A relay is asked with
`Changes` and answers with `Shard`s, each of one type, which need no `__typename`.

```graphql
"""
A message between a Client, a Trusted Node and a compliance function, about one submission, which its Content Hash
names; each type is told apart by `__typename`. A relay's exchange, Changes and the Shards which answer it, is not one:
its request and its answer are each of one type.
"""
interface Message {
  contentHash: BruceId!
}

"A Client's submission (perimeters.md Section 4.1): the submission text and the Author's signature over its bytes."
type Submit implements Message {
  contentHash: BruceId!
  submission: SignedText!
  signature: Signature!
}

"The Trusted Node's answer on admission: the identifiers it assigned and its Notarisation."
type Accepted implements Message {
  contentHash: BruceId!
  absoluteId: BruceId!
  objectId: BruceId!
  notarisation: Notarisation!
}

"The Trusted Node's answer on refusal: the check which failed, or what the reviewer said."
type Rejected implements Message {
  contentHash: BruceId!
  reason: String!
}

"The Trusted Node's request to the compliance function (perimeters.md Section 5): the submission as submitted."
type ReviewRequest implements Message {
  contentHash: BruceId!
  domain: BruceId!
  securityContext: BruceId!
  submission: SignedText!
  signature: Signature!
}

"""
The compliance function's answer (perimeters.md Section 5): its Review, as the Notary carries it in its statement, in
an envelope of its own, so that the Review itself carries no `__typename`.
"""
type Reviewed implements Message {
  contentHash: BruceId!
  review: Review!
}

"A pull from a relay or a peer: everything in the Peering's feed after a sequence number."
type Changes {
  peering: BruceId!
  after: Int!
  limit: Int!
}

"A Wegman-Carter tag: which pool, the offset of the material used, which is never reused, and the code itself."
type Tag {
  pool: BruceId!
  poolOffset: Int!
  value: Bytes!
}

"What made the randomness a record was split with (protection.md Section 8.2)."
enum Randomness { INFORMATION_THEORETIC COMPUTATIONAL }

"The shape of a Shard's text: what the Node which made it signs (protection.md Section 8.3)."
type ShardBody {
  peering: BruceId!
  "The sequence number in the Peering's feed."
  sequence: Int!
  absoluteId: BruceId!
  index: Int!
  n: Int!
  k: Int!
  t: Int!
  "The length of the record the Shards reconstruct."
  length: Int!
  randomness: Randomness!
  data: Bytes!
}

"""
One Shard of a record, as written to a relay (peering.md Section 5, example-chat.md Section 6): the ShardBody as the
sending Node composed it, the Node's signature over its bytes, and the hop's tag where the Peering names a pool.
"""
type Shard {
  shard: SignedText!
  signature: Signature!
  "Present where the Peering names a pool; over the same bytes as the signature."
  tag: Tag
}
```

The examples are in example-chat.md: `Submit` in Section 2, `ReviewRequest`, `Reviewed` and `Rejected` in Section 3,
`Accepted` in Section 4, `Shard` in Section 6 and `Changes` in Section 7.

## 8. Changes to make in the prose, and open decisions

- [x] **The Notarisation's review** is one `review`, a Review with the reviewer's signature, as perimeters.md Section
  5 requires; example-chat.md and records.md Section 4.2 follow.
- [x] **Signed texts.** The Version's `submission`, the Notarisation's `statement` and the Review's `statement` are
  strings holding one JSON text each, signed over their bytes, with the signature beside them; the
  Notarisation's `assigned` became the statement's `absoluteId` and `objectId`, and the chain is by the `previous`
  signature. records.md Sections 2.5, 3.1 and 4.3, perimeters.md Sections 4.1, 5 and 6.1 and example-chat.md follow.
  bruce-graphql therefore needs no copy of a record's received text.
- [x] **Enum values** are UPPER_SNAKE_CASE, as GraphQL and bruce-graphql write them; the examples follow.
- [x] **Messages name their type** with `__typename`, as the types of a union; the former `message` member is gone.
- [x] **Keys name their CipherSuite and their Device**, and their public key is a list of `PublicKey`, each the
  component's raw standard encoding, with no X.509, PKCS or PEM (protection.md Section 4.3); a user Principal has Keys
  on each Device, Device records, and a Recovery Key; SecurityContextMemberKeys are one Object per wrapping Key.
- [x] **Protection's records.** `Key.use`, `SecurityContext.period` and `rotation`, the `KeyPeriod` record and
  `Shard.randomness` follow protection.md; `SecurityContextMemberKey` is one Object per SC and member, a Version per
  wrap. Suite 1's Content Hashes are Type 5, SHA-512, as the examples' are.
- [x] **`SignedText`** is the scalar of the three signed texts and of the messages which carry a submission; its
  storage, inline, detached or as a backend's byte string, is records.md Section 8's.
- [x] **No canonical form.** A signed text parses as its type, holds no line break and is compact by convention
  (records.md Section 2.5); `@specifiedBy` is gone from the scalars, whose descriptions carry the references, so
  bruce-graphql needs no directive support.
- [x] **No Notarisation by the Author's own Node.** A Trusted Node writing as Author does not notarise its own record;
  `notarisations` is empty until the record crosses a Perimeter, and the first Notary names the Author's signature as
  `previous` (records.md Section 4.2). example-smart-home.md Section 4 shows and measures such a record.
- [x] **The Peering's `method`** is gone: signatures are always, and a Peering adds Shared Secret on its hops by naming
  a `pool`, without which nothing is tagged; `sharding` is always present, 1, 1, 1 meaning no split. example-chat.md
  Section 5 follows and no longer names a MAC.
- [x] **The record envelope's `payload`** is a string of the Author's bytes, with `contentType`, `keyPeriod` and `nonce`
  beside it; no key record is named. example-chat.md follows.
- [x] **Binding is an interface** (11 December 2026), with a type for each Policy form in place of the union
  `BindingParameters`, and `@bruce_allow_unknown_variants`, so that a Binding of another publisher's Policy is read
  as an `UnknownBinding` whose `critical` the Node can still see; bruce-graphql's records generator handles both.
- [x] **Discretion and `issuedBy` dropped** (11 December 2026): who decided is a record's Author, and a Policy is
  either bound by a Binding or cited by a record (domains.md Section 5); `Allocation.policy` cites Owner's Decision.
- [x] **`Message` is an interface** (11 December 2026), not a union, with `contentHash` the field every message shares;
  the compliance function answers with `Reviewed`, so that a stored Review carries no `__typename`, and a relay's
  `Changes` and `Shard` are not Messages.
- [ ] **registry.md's Allocation** writes `status` as `allocated` and `private-notice`; it should follow the enum's
  spelling, `ALLOCATED` and `PRIVATE_NOTICE`.
- [x] **CipherSuites are records** with IDs `1-000-002-000` to `1-000-002-ZZZ`, Suite 1 `1-000-002-001`; an SC names
  its suite by `BruceId`. A Shard is a `SignedText` signed by the Node which made it, with its tag beside it.
- [ ] **SecurityContextMemberKey** replaces foundations.md Section 8.6's Key Grant; the Chain, periods, rotation and the
  grace margin for a key period at the Perimeter are the Protection document's, and foundations.md's name is to change
  when it is written.
- [ ] **Stored records' types.** A message carries `__typename`; a stored record's type is known from its Sequence's
  Kind. Whether the payload of a System Entity's record should carry `__typename` too, for readers and for
  bruce-graphql's interfaces, is open.
