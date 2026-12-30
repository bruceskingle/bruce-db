"""Builds docs/record-types.md in story order, each type defined before the type which holds it, with the examples
taken from the chat example's own objects, which it gets by running chat.py beside it, so that they are exactly the
objects docs/example-chat.md shows.

Run it from anywhere with `python3 docs/tools/record_types.py`; it overwrites docs/record-types.md (and, through
chat.py, docs/example-chat.md). Edit the types and examples here, never in the Markdown, since the next run replaces
it."""
import hashlib, json, subprocess, sys, tempfile, textwrap
from pathlib import Path
HERE = Path(__file__).resolve().parent
with tempfile.TemporaryDirectory() as tmp:
    subprocess.run([sys.executable, str(HERE / "chat.py"), "--json", f"{tmp}/chat.json"], check=True,
                   stdout=subprocess.DEVNULL)
    C = json.loads(Path(f"{tmp}/chat.json").read_text(encoding="utf-8"))
def P(text):
    return textwrap.fill(" ".join(text.split()), width=120, break_long_words=False, break_on_hyphens=False)
# Each example, with the type it is, for tests/records.rs, which reads every one as that type: T names the type of the
# example J writes next.
EXAMPLES = []
NEXT_TYPE = None
def T(name):
    global NEXT_TYPE
    NEXT_TYPE = name
    return ""
def J(obj):
    global NEXT_TYPE
    text = obj if isinstance(obj, str) else json.dumps(obj, ensure_ascii=False)
    EXAMPLES.append({"type": NEXT_TYPE, "json": text})
    NEXT_TYPE = None
    return "```json\n" + (obj if isinstance(obj, str) else json.dumps(obj, indent=2, ensure_ascii=False)) + "\n```"
def G(text):
    return "```graphql\n" + text.strip("\n") + "\n```"
BB = "ZM-XZ2-3N2-C00-000-000-000-000-001"; BOB = "ZM-XZ2-3N2-C00-000-000-000-000-002"
BB_PEERING = "ZM-XZ2-3N2-C00-000-000-000-000-004"; BB_OVERSIGHT = "ZM-XZ2-3N2-C00-000-000-000-000-005"
BB_POOL = "ZM-XZ2-3N2-C00-000-000-000-000-006"
AA_CANON = "00000000000000000ZJ70000000"
A32 = "0123456789ABCDFGHJKLMNPQRSTVWXYZ"
def enc32(v, n):
    out = []
    for _ in range(n):
        out.append(A32[v & 31]); v >>= 5
    assert v == 0
    return "".join(reversed(out))
def framed(*parts: bytes) -> bytes:
    """Each part preceded by its length in eight bytes, most significant first, as a countersignature and a Type 9
    digest frame what they cover."""
    return b"".join(len(part).to_bytes(8, "big") + part for part in parts)
def exception_id(sequence_canonical: str, kind: str, subject_canonical: str) -> str:
    """The Type 9 ID of a Domain Exception: its handler's Domain Exceptions Sequence's Base ID and the SHA-256 digest of
    its kind and its subject's Canonical form, each framed by its length (exceptions.md Section 3.2)."""
    digest = hashlib.sha256(framed(kind.encode(), subject_canonical.encode())).digest()
    return "9" + sequence_canonical[1:] + enc32(int.from_bytes(digest, "big"), 52)
ROOT_EXCEPTIONS = "Z-J70-000-00S"; ROOT_EXCEPTIONS_CANON = "00000000000000000ZJ7000000S"

CIPHER_SUITE_BLOCK = '''
"""
A CipherSuite's record (protection.md Section 3): every algorithm and parameter an SC's protection depends on, named in
one place. bruce-db's are published in the Registry Domain; a Domain MAY publish its own for its own code.
"""
type CipherSuite {
  id: BruceId!
  name: String!
  signatureScheme: String!
  keyWrapping: String!
  recordCipher: String!
  chainDerivation: String!
  tagFamily: String!
  "How many bytes of a pool one tag consumes."
  poolBytesPerTag: Int!
  shardingField: String!
}
'''

BLOCKS = [
'''
"""
Names the stored form of every record type and interface, the record with the store it is in, which follows its links:
the type's Rust name takes the place of `{}` (bruce-graphql's README, "Stores").
"""
directive @bruce_stored_names(pattern: String!) on SCHEMA

"""
Names one record type's or interface's stored form itself, in place of the schema's pattern, e.g. to avoid a clash.
"""
directive @bruce_stored_name(name: String!) on OBJECT | INTERFACE

"Names every record type's builder: the type's Rust name takes the place of `{}`."
directive @bruce_builder_names(pattern: String!) on SCHEMA

"Names one record type's builder itself, in place of the schema's pattern, e.g. to avoid a clash."
directive @bruce_builder_name(name: String!) on OBJECT

schema @bruce_stored_names(pattern: "Stored{}") @bruce_builder_names(pattern: "{}Builder") { }
''',
'''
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

"What a network endpoint serves: the feed to pull, or submissions."
enum EndpointService { PULL SUBMIT }

"A network endpoint of a Domain or a Node, and what it serves."
type Endpoint {
  url: String!
  serves: [EndpointService!]!
}
''',
'''
"The kinds of Domain Exception (exceptions.md Sections 3, 5 and 6)."
enum ExceptionKind {
  "An Object with several heads."
  HEADS
  "Two records claiming one ID."
  DUPLICATE_ID
  "An Observation's records from different Keys, under Resolve."
  OBSERVATION_RECORDS
  "A record signed by a Key revoked before its Notary's time."
  KEY_REVOKED
  "A Notarisation which does not verify, or a broken chain."
  NOTARISATION_INVALID
  "A record which would break a Rule."
  RULE_BROKEN
  "Damage to a store."
  STORE_DAMAGED
  "A Key suspected to be stolen."
  KEY_STOLEN
  "An Object's Version under an Observation Sequence's ID, admitted before its Descriptor arrived."
  VERSION_UNDER_OBSERVATION_SEQUENCE
}

"One record an Exception concerns, named so that records sharing an ID are told apart."
type Evidence {
  id: BruceId!
  "The Key which signed it."
  key: BruceId!
  signedAt: Time!
}

"What a Node found (exceptions.md Section 3.2)."
type ExceptionReport {
  "The records concerned."
  evidence: [Evidence!]!
  "Those the store does not otherwise keep, whole: a duplicate's loser, or under Resolve a losing Observation record."
  carried: [Version!]!
  "The Node, Author or Domain whose fault it appears to be."
  concerned: [BruceId!]!
  "Records written meanwhile which refer to the subject, whose writers may have meant any of the evidence."
  referring: [BruceId!]!
}

"What an Admin decided (exceptions.md Section 3.2): the records it covers, and why."
type ExceptionResolution {
  covers: [Evidence!]!
  decision: String!
  reason: String
}

"""
What a writer composed and signed: the shape of a submission text, whose `__typename` comes first and says which kind
of record it is (records.md Section 2.2). Every record has its ID, its Version ID, allocated by the writer's Node or
built from IDs allocated before.
"""
interface Record {
  id: BruceId!
  "The SC it is in: an Object's Sequence's, an Observation's Sequence's, or the SC which handles an Exception."
  securityContext: BruceId!
  author: BruceId!
  signedAt: Time!
}

"""
A Version of an Object (records.md Section 2.2): a thing which changes, each change a new Version naming its
Predecessors. A first Version's Object ID is its own ID.
"""
type Object implements Record {
  id: BruceId!
  objectId: BruceId!
  "The Version IDs of the Versions this one was made from; empty for a first Version."
  predecessors: [BruceId!]!
  sequence: BruceId!
  securityContext: BruceId!
  author: BruceId!
  """
  Who executed the write when not the Author itself: the Device a person wrote from, for audit only, or a Principal
  acting in the Author's name, which holds a Delegation and signs where the Author did not (domains.md Section 3.4).
  """
  actor: BruceId
  "In an Application Sequence, the application's sort key; absent in a Version Sequence (records.md Section 3.2)."
  sortKey: String
  "The writer's clock when it signed, strictly increasing for each signing Key (records.md Section 3.2)."
  signedAt: Time!
  "A time to live, after which every Node deletes the Object (records.md Section 3.2)."
  expires: Time
  "Where this re-encrypts a refused pending record: that record's signing time (records.md Section 4.5)."
  reencrypts: Time
  "What the payload's bytes are: a media type, such as application/json."
  contentType: String!
  "The payload as the Author wrote it: the text itself in a clear SC; Base64 of the ciphertext in an encrypted one."
  payload: String!
  "In an encrypted SC: the number of the SC Key which encrypted the payload, and the nonce (protection.md Section 6.2)."
  scKey: Int
  nonce: Bytes
}

"""
An Observation (records.md Section 2.2): a record of a thing at an instant. Its ID MUST be an Indexed ID, whose Base ID
is its Observation Sequence's ID and whose Index is its sort key, so it carries neither; every observer's record of the
same thing at the same instant has the same ID.
"""
type Observation implements Record {
  id: BruceId!
  securityContext: BruceId!
  author: BruceId!
  actor: BruceId
  signedAt: Time!
  expires: Time
  reencrypts: Time
  contentType: String!
  payload: String!
  scKey: Int
  nonce: Bytes
}

"""
A Domain Exception's report or resolution (exceptions.md Section 3.2), bruce-db's own kind of record, always in the
clear. Its ID is the Type 9 ID of its handler's Domain Exceptions Sequence and the digest of its subject, shared by
every report and resolution of one Exception.
"""
type Exception implements Record {
  id: BruceId!
  "The SC which handles it, whose Domain Exceptions Sequence holds it."
  securityContext: BruceId!
  author: BruceId!
  signedAt: Time!
  kind: ExceptionKind!
  "What the Exception is about: the duplicated ID, the Object ID, the Observation's ID, or the record, Node or Key."
  subject: BruceId!
  "A report: what was found. A resolution: what was decided."
  report: ExceptionReport
  resolution: ExceptionResolution
}
''',
'''
enum Decision { ACCEPT REJECT }

"The shape of a Review's statement text."
type ReviewStatement {
  "The Version ID of the submission reviewed."
  id: BruceId!
  reviewer: BruceId!
  decision: Decision!
  reason: String
}

"""
A compliance function's decision: a ReviewStatement as one JSON text, with the function's countersignature over the
submission's bytes and the statement's, each preceded by its length (records.md Section 3.1).
"""
type Review {
  "A ReviewStatement as the reviewer composed it; the bytes its signature covers."
  statement: SignedText!
  signature: Signature!
}
''',
'''
enum AdmissionKind { WRITE TRANSFER }

"What a Notary admitted: a write by an Author, or a transfer under a Peering."
type Admitted {
  kind: AdmissionKind!
  "On a write: the Author."
  author: BruceId
  "On a write which an Actor signed in the Author's name: the Actor, and the Version ID of the Delegation it held."
  actor: BruceId
  delegation: BruceId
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
  "The Version's identifiers, which the Notary confirms: its ID, and an Object's Object ID."
  id: BruceId!
  objectId: BruceId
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
  """
  The Notary's countersignature: over the submission's bytes followed by the statement's, each preceded by its length
  in bytes as eight bytes, most significant first, which binds the statement to the Version's bytes (records.md Section
  3.1).
  """
  signature: Signature!
}
''',
'''
"The value: identical on every copy."
type Version {
  "The record's ID, copied from the submission so that a reader finds it without parsing it."
  id: BruceId!
  "An Object's Object ID, copied likewise; absent for an Observation or an Exception."
  objectId: BruceId
  "A Record as the Author composed it, its `__typename` first; the bytes the Author's signature covers."
  submission: SignedText!
  "The Author's signature over the submission's bytes."
  signature: Signature!
}
''',
'''
"What the store keeps beside the value, and may add to as the record travels."
type Metadata {
  "The Node through which the record came, by its Principal's ID: its Lane."
  nodeId: BruceId!
  """
  One per Perimeter crossed, in order, never removed; empty for a record a Trusted Node wrote as its own Author and
  which has not yet crossed one (records.md Section 4.2).
  """
  notarisations: [Notarisation!]!
}

"A record as stored: its keys, its immutable value and the metadata the store keeps beside it."
type Item {
  "<owning Domain>/<Kind>/<Sequence ID>, the owning Domain being the one whose SC it is in (records.md Section 8)."
  hashKey: String!
  "The application's sort key and the ID, an Observation's Index, or a Version Sequence's own (backends.md Section 3.3)."
  sortKey: String!
  value: Version!
  metadata: Metadata!
}
''',
'''
"""
A payload carried inside a record, as a Submission carries its own (Section 3.1): bytes bruce-db never reads, encrypted
in an encrypted SC under one of the SC's SC Keys, which a member holds through a SecurityContextMemberKey (Section
4.4).
"""
type Payload {
  "What the bytes are: a media type, such as application/json."
  contentType: String!
  "The bytes as their author wrote them: the text itself in a clear SC; Base64 of the ciphertext in an encrypted one."
  bytes: String!
  "In an encrypted SC: the number of the SC Key which encrypted the bytes, and the nonce."
  scKey: Int
  nonce: Bytes
}
''',
'''
"The Domain's record (domains.md Section 2.3). Its ID is its Block's first ID."
type Domain {
  id: BruceId!
  "Display name, self-issued."
  name: String
  "The Blocks the Domain holds, as Prefixes in Canonical characters; one unless a Reservation was used up."
  blocks: [String!]!
  "The Root SC, an ordinary SecurityContext (Section 4.4) whose CipherSuite this record follows; the Block's third ID."
  rootSecurityContext: BruceId!
  "The Public SC, which every Principal of the Domain reads and which holds their public records (domains.md 4.9)."
  publicSecurityContext: BruceId!
  "The Directory SC, which holds the Domain-wide indexes (domains.md Section 6); the Block's seventh ID."
  directorySecurityContext: BruceId!
  "The Nodes SC, which every Node of the Domain reads and writes (domains.md Section 2.2); the Block's eighth ID."
  nodesSecurityContext: BruceId!
  "The Owned Sequence of the Domain's sub-Block grants, in the Nodes SC (domains.md Section 2.2); the Block's 11th ID."
  subBlocks: BruceId!
  "The Proposals Sequence of requests for sub-Blocks, which proposes to subBlocks; the Block's 12th ID."
  subBlockProposals: BruceId!
  endpoints: [Endpoint!]!
}
''',
'''
"""
A person, a program, or an authority: a body in whose name others act, such as a corporation's treasury, which holds no
Keys and signs nothing itself (domains.md Section 3.1).
"""
enum PrincipalType { USER SYSTEM AUTHORITY }

"An actor the Domain knows (domains.md Section 3.1), one of its public records, in the Domain's Public SC (Section 3.3)."
type Principal {
  id: BruceId!
  domain: BruceId!
  type: PrincipalType!
  """
  Its own SC, an ordinary one made with it, in which it holds Read and Write by a Membership, and which holds its
  Memberships' reverse entries and whatever it keeps for itself; for an authority, those who govern it hold Admin there
  (domains.md Section 3.3).
  """
  securityContext: BruceId!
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
''',
'''
"""
A Subject's permission for an Actor to act in its name, one of the Subject's public records (domains.md Section 3.4):
for a machine while its person is away, signed by the Subject; or for a person acting for an authority, which signs
nothing, written by an Admin of the authority's SC or an Owner. A machine acting on its own account acts as its own Node
and needs none. Its Object ID is the Compound ID of (subject, actor).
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
''',
'''
"A Security Context's record (domains.md Section 4.1); the Root SC's is one of these (Section 2.3)."
type SecurityContext {
  id: BruceId!
  domain: BruceId!
  name: String
  "The CipherSuite everything in the SC follows, by ID (Section 4.5; protection.md Section 3)."
  cipherSuite: BruceId!
  "Whether payloads in it are encrypted, under its SC Keys. Fixed when the SC is made, never changed."
  encrypted: Boolean!
  "In an encrypted SC: how long an SC Key serves before a new one replaces it (protection.md Section 6.4)."
  rotation: Duration
  "Whether Observations from different Keys are settled by the standard tie-break or kept (records.md Section 6.4)."
  conflictResolution: ConflictResolutionPolicy!
  """
  The SC it was made under, fixed when it is made, whose Admins made it and administer it, an Edge granting every
  Permission; absent only for the Root SC (domains.md Section 4.1).
  """
  parent: BruceId
  "Whether it handles its own Domain Exceptions; the Root SC always does (exceptions.md Section 3.1)."
  handlesExceptions: Boolean!
  "Where it handles its own: its Domain Exceptions Sequence, a Type 0 ID."
  domainExceptions: BruceId
  "Where it does not: the SC whose handler handles them, which gives it no Permission on this SC; fixed when it is made."
  exceptionsParent: BruceId
  """
  On a Principal's own SC (domains.md Section 3.3): that Principal, fixed when the SC is made, so that what is kept
  there for it, its Memberships' reverse entries and a Node's ID marks, is found from the SC (domains.md Section 6).
  """
  principal: BruceId
}

"""
An index's entry for a record written elsewhere, which the Perimeter writes beside it (domains.md Section 6): in the
Domain's SCs, the Domain's Principals, Foreign Principals, an SC's Sequences, or a Principal's Memberships, a
Membership's reverse entry. Written by the Trusted Node which admitted the record, as its Author; its ID allocated by
that Node, at the index's place for the record; a new Version for each Version of the record. The record is the
authority, and the entry the Node's copy of it, for finding it.
"""
type IndexEntry {
  "The Version ID of the record listed, the Version this entry reflects."
  indexed: BruceId!
  objectId: BruceId!
  "The record's payload, as its Author wrote it, so that a reader of the index needs no second read."
  payload: String!
}

"""
The start of one SC Key of an encrypted SC, written by the Admin's Client which made it (protection.md Section 6.2).
Its Object ID is the Type 1 ID of the SC with the key's number as its Index.
"""
type SCKey {
  securityContext: BruceId!
  "Numbered within the SC from 1, never reused."
  number: Int!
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
One SC Key, wrapped for one member under one of the member's wrapping Keys, one for each of its Devices and one for its
Recovery Key, by which the member reads the SC's payloads written under that key. Written by an Admin's Client when the
Membership is granted and at each new SC Key, and by the member's enrolling Device for a Device it enrols; deleted
before an SC's other records when the SC is deleted (protection.md Section 6.6). Its Object ID is the Compound ID of
(securityContext, wrappingKey): one Object per wrapping Key, each SC Key's wrap a new Version (protection.md Section
6.3). foundations.md Section 8.6 calls this a Key Grant.
"""
type SecurityContextMemberKey {
  securityContext: BruceId!
  "The member: a Principal, or an SC which holds a wrapping key pair of its own."
  member: BruceId!
  "The member's Key the wrap is under."
  wrappingKey: BruceId!
  "The number of the SC Key wrapped."
  scKey: Int!
  wrapped: Bytes!
}
''',
'''
"The forms the code knows, each of which a Binding can apply; a Policy with none is a label, which can only be cited."
enum PolicyForm { THRESHOLD CHINESE_WALL FOREIGN_MEMBERS EXTERNAL_PRINCIPALS RETENTION REVIEW }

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
A Domain's application of a Policy, in the Directory SC or in the SC it alone concerns (domains.md Section 5). Each Policy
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

enum ExportRule { ALLOWED FORBIDDEN LISTED }

"""
A Binding of External Principals (peering.md Section 7.1): on the Root SC, the Domain's default, allowed or forbidden;
naming a Peering, for that peer, allowed, forbidden, or only those an Export record allows.
"""
type ExternalPrincipalsBinding implements Binding {
  id: BruceId!
  policy: BruceId!
  critical: Boolean!
  changeRequires: BruceId
  "Present for a peer's Binding; absent for the Domain's default."
  peering: BruceId
  rule: ExportRule!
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
''',
'''
"""
An Export record (peering.md Section 7.1), in the Peering Security Context: whether one Principal may be a Foreign Member
of the peer's SCs. Its Object ID is the Compound ID of (principal, peer); each change is a new Version.
"""
type Export {
  principal: BruceId!
  peer: BruceId!
  allowed: Boolean!
}

enum LocalExceptionCode { SC_KEY_REPLACED NO_ANSWER RANGE_UNKNOWN NOT_HEAD NOT_PERMITTED REVIEW_REJECTED }
enum LocalExceptionState { WAITING RETRYING NEEDS_USER RESOLVED }
enum LocalExceptionResolution { RESUBMITTED REENCRYPTED COPIED ABANDONED }

"""
A Client Node's Local Exception (exceptions.md Section 2.1): one of its pending records refused, kept in its own Local
Exceptions Sequence, which is never replicated, at the refused record's ID as sort key; each change of state a new
Version.
"""
type LocalException {
  refused: BruceId!
  code: LocalExceptionCode!
  "The Trusted Node's own words."
  words: String
  state: LocalExceptionState!
  "How it was resolved, once it is."
  resolution: LocalExceptionResolution
}

"""
A Trusted Node's record, in the Domain's Nodes index (domains.md Sections 2.1 and 6). Its Object ID is the Compound ID
of (domain, principal).
"""
type Node {
  domain: BruceId!
  "The Principal whose Keys sign its records."
  principal: BruceId!
  "The store's generation, which changes on a restore from backup (bruce-id.md Section 8)."
  generation: Int!
  endpoints: [Endpoint!]!
}

enum SubBlockStatus { GRANTED WITHDRAWN }

"""
A decision about a sub-Block, a Version in the Domain's sub-Blocks, its Owned Sequence (domains.md Section 2.2): a
Prefix in one of the Domain's Blocks granted to a Node, or withdrawn from it. The Versions in order are the whole
history of who holds which sub-Block; a Node issues only from a sub-Block granted to it and not withdrawn.
"""
type SubBlockGrant {
  "The Node, as its Principal."
  node: BruceId!
  "The sub-Block, as a Prefix."
  subBlock: String!
  status: SubBlockStatus!
  "The Proposal the grant answers, by Version ID, if it answers one."
  proposal: BruceId
}

"A Node's request for another sub-Block, a Proposal to the Domain's sub-Blocks (records.md Section 7)."
type SubBlockRequest {
  "The Node, as its Principal."
  node: BruceId!
}

"""
A Node's high-water mark of the IDs it issues from one range, in its ID marks (domains.md Section 6; bruce-id.md
Section 8), in the Node's own SC: the Base IDs of a Block, at its Prefix, or the Type 1 IDs it allocates under its own
Base ID, the IDs of later Versions, at that Base ID; written by the Node before it issues any ID it reserves. Each
reservation is a new Version, whose ID is the last ID reserved, which the Node issues to nothing else; the first
Version's is its Object ID.
"""
type IdMark {
  "The Node, as its Principal."
  node: BruceId!
  "The Block or sub-Block it issues from, as a Prefix; for Type 1 IDs, all of the Base ID they are under."
  block: String!
  "The first ID not reserved: after a restart the Node issues from here, and never below it."
  reservedTo: BruceId!
}
''',
'''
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
''',
'''
enum SequenceType { VERSION APPLICATION OBSERVATION }
enum DataSetType { SINGLE_RECORD LIST ORDERED_LIST MONTHLY MONTHLY_FIXED_SLOT MULTI_QUERY }
"An SC's policy for Observations from different Keys (records.md Section 6.4)."
enum ConflictResolutionPolicy { SETTLE RESOLVE }

"A Sequence's first record, at sort key - (records.md Section 5.4). The Sequence's ID is its Object ID."
type Descriptor {
  securityContext: BruceId!
  sequenceType: SequenceType!
  "Absent for a Version Sequence."
  dataSetType: DataSetType
  "Present for an Owned Sequence."
  owningPrincipal: BruceId
  """
  Present for an Owned Sequence: the Trusted Node which alone admits its Versions, so that one store decides their
  order (records.md Section 7).
  """
  sequencer: BruceId
  "Present for a Proposals Sequence: the Owned Sequence it proposes to."
  proposesTo: BruceId
  "The application's part, what the Sequence is about and its schema, carried as a payload is (Section 3.6)."
  application: Payload
}
''',
'''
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
''',
'''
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
  id: BruceId!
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
''',
'''
"""
A message between a Client, a Trusted Node and a compliance function, about one submission, which its Version ID
names; each type is told apart by `__typename`. A relay's exchange, Changes and the Shards which answer it, is not one:
its request and its answer are each of one type.
"""
interface Message {
  id: BruceId!
}

"A Client's submission (perimeters.md Section 4.1): the submission text and the Author's signature over its bytes."
type Submit implements Message {
  id: BruceId!
  submission: SignedText!
  signature: Signature!
}

"The Trusted Node's answer on admission: its Notarisation."
type Accepted implements Message {
  id: BruceId!
  notarisation: Notarisation!
}

"The Trusted Node's answer on refusal: the check which failed, or what the reviewer said."
type Rejected implements Message {
  id: BruceId!
  reason: String!
}

"The Trusted Node's request to the compliance function (perimeters.md Section 5): the submission as submitted."
type ReviewRequest implements Message {
  id: BruceId!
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
  id: BruceId!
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
  id: BruceId!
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
''',
'''
"A system of codes, in which a code on a document is written."
enum CodeSystem { ISO_3166_1_ALPHA_2 ISO_3166_1_ALPHA_3 ISO_3166_2 ICAO_9303 }

"A code as a document writes it, such as `GBR` in ICAO 9303 or `US-CA` in ISO 3166-2."
type Code {
  system: CodeSystem!
  value: String!
}

"""
One thing an Attestation says: a claim name (bruce-id.md Section 6.5) and the value, as the document it was read from
writes it, or as the issuer writes it where none did (domains.md Section 3.6).
"""
type Claim {
  name: BruceId!
  value: String!
  "Where the value is a code: the system it is in."
  system: CodeSystem
}

"A document the issuer checked, as it is printed (domains.md Section 3.6)."
type DocumentChecked {
  "The document Policy: what kind of document it is and what it holds (domains.md Section 5.1)."
  policy: BruceId!
  "The jurisdiction which issued it, in the system the document uses, or the nearest one where it is of a smaller one."
  jurisdiction: Code
  "The issuing authority as printed, such as `Woking Borough Council`."
  authority: String
  validFrom: Date
  validUntil: Date
  "What the document is, which a document of the kind Other document MUST give."
  description: String
}

"""
An image an Attestation carries, such as a copy of a passport's photograph page, kept as a Blob (records.md Section 2.4)
and bound to its bytes by their digest, which the issuer's signature covers.
"""
type Attachment {
  blob: BruceId!
  contentType: String!
  "SHA-256 of the Blob's bytes."
  sha256: Bytes!
  description: String
}

"Where an Attestation's status is kept, and what the list promises (domains.md Section 3.6)."
type Status {
  "The issuer's revocation list, its Descriptor's ID, a Type 0 ID, which names this Attestation by its Object ID."
  list: BruceId!
  "Revocation, best effort, or maintained (domains.md Section 5.1)."
  policy: BruceId!
}

"""
What a Principal, the issuer, says about a Principal, its subject, perhaps itself, in the directory of the SC it is in,
whose members are its audience (domains.md Section 3.6): a DirectoryInfo where the issuer is its subject, and an
attestation otherwise. The issuer is its Author, and its signing time is when it was made. Its Object ID is a Type 0
ID, allocated, and every Version is the issuer's. It carries no Keys: a verifier checks it with the issuer's Keys it
already holds.
"""
type Attestation {
  subject: BruceId!
  "The issuer's name for it among its Attestations about the subject in the SC, such as `friends`."
  label: String!
  claims: [Claim!]!
  "The Policy which says what the issuer did to make it (domains.md Section 5.1); absent for a DirectoryInfo."
  policy: BruceId
  documents: [DocumentChecked!]!
  attachments: [Attachment!]!
  "Records whole, with their Notarisations, which the issuer's standing rests on, such as its registration."
  basis: [Item!]!
  "A date after which the issuer says it is not to be relied on; its own assertion, not a document's."
  notValidAfter: Date
  "Present where the issuer keeps a revocation list which may name it."
  status: Status
  "Present, and true, on the Version by which the issuer withdraws it."
  withdrawn: Boolean
}

"""
A record in an issuer's revocation list, at the revoked Attestation's Object ID: the Attestation is revoked. Its ID is
the Compound ID of the list and the Attestation (bruce-id.md Section 4.2, Type 8), so that there is one per Attestation.
"""
type Revocation {
  list: BruceId!
  attestation: BruceId!
  reason: String
}
'''
]

doc = f"""# Record types: the schema

## 1. Introduction

### 1.1. Purpose and scope

{P('''This document is the first draft of the schema of bruce-db's own records, written in the GraphQL schema language, with
an example of each type. It covers the record: the submission an Author composes, the reviewer's and the Notary's
statements, the Version, and the record as stored ([records.md](records.md)); the System Entities a Domain keeps,
Domain, Principal, Key, Delegation, Security Context, Membership and Edge, Policy, Binding, Node, Peering, Pool,
Descriptor and Attestation ([domains.md](domains.md), [peering.md](peering.md)); the Registry's Allocation and Contact
([registry.md](registry.md)); the messages of the Peering Security Context; and the messages on the wire
between a Client, a Trusted Node, a compliance function and a relay ([perimeters.md](perimeters.md)). Application
payloads are not covered: bruce-db never reads them, and their schemas are the applications' own (records.md Section
9).''')}

{P('''The schema is the definition the code is to be generated from, by bruce-graphql from the schema alone, with no query;
until that generator handles everything here this document is the schema's home, and when it does the schema moves to a
file of its own and this document keeps the examples and the prose. Where this document and the prose documents differ,
the prose is the newer until the schema is reconciled, which Section 8 lists.''')}

### 1.2. Conventions

{P('''The schema language is GraphQL's, used as a data definition and not as a query language: there is no Query type, and a
type is a record's shape. The document reads from the parts to the whole: each type is defined before the type which
holds it, so that nothing is referred to before it has been seen. Every field is non-null unless its description says
when it is absent; an absent field is left out of the JSON. Names are lowerCamelCase for fields and PascalCase for
types. Enum values are UPPER_SNAKE_CASE, as GraphQL writes them and as bruce-graphql writes them in JSON, so `"kind":
"WRITE"` in a record is the `WRITE` value of `AdmissionKind` here. A `BruceId` is a Bruce ID in any text form on the
wire, held in one fixed-width form in a store (bruce-id.md Section 3.3); Type 0 IDs in the examples are in the Short
form. Anything signed, a submission or a statement, is carried as one JSON text in a string field with its signature
beside it, and a payload as a string of bytes (Section 3); the schema gives each text's shape as a type, and the
examples show the text pretty-printed beside the envelope which carries it. A message on the wire carries `__typename`
first, naming its type in Section 7, as bruce-graphql tells the types of an interface apart. The examples are
the objects of [example-chat.md](example-chat.md). Terms in capitals are defined in the
[glossary](glossary.md).''')}

## 2. Scalars and shared types

{G(BLOCKS[0])}

{T("Signature")}{J({"key": "Z-J70-000-008", "value": "Lk3fWq9pZr…"})}

{T("Endpoint")}{J({"url": "https://aa.example/bruce-db", "serves": ["PULL", "SUBMIT"]})}

## 3. The record, from the inside out

{P('''Every record a store holds is a Version with its metadata (records.md Section 3). The Version holds what the Author
composed and signed, its identifiers among them; the metadata holds the Notarisations the record has
gathered, each a statement a Notary composed and signed, carrying the reviewer's signed statement where there was a
review. Everything signed is carried as a `SignedText` (Section 2), one text in a field which is a string on the wire,
with its signature beside it, never inside it: the signer composes the text once, as one line, and signs its bytes; a
verifier verifies the bytes it finds in the field, and nothing is ever serialised again to check anything
(records.md Sections 2.5 and 3.1). A reader parses the text into its type for the fields. This section defines each text
and its envelope in the order they are made: the submission, the review, the Notarisation, the Version, and the record
as stored.''')}

### 3.1. The submission

{P('''The writer composes a `Record` as one line of JSON, its `__typename` first, and signs its bytes: an `Object`'s
Version, an `Observation`, or, for bruce-db itself, an `Exception` (records.md Section 2.2). The payload inside it is a
string holding the bytes the Author wrote, never JSON embedded in the submission, so that the bytes a reader hands to an
application, or decrypts, are the bytes in the record, with no canonicalisation of application JSON anywhere, and so
that a clear and an encrypted payload have one shape, which no store parses or normalises. The cost, that a store can
never index a field inside a payload, is bruce-db's position anyway: Sequences and Sets are the indexes.''')}

{G(BLOCKS[1])}

Alice's submission text, in a clear Security Context (example-chat.md Section 2):

{T("Record")}{J(C["submission"])}

An `Observation`, a battery's charge at one second, whose ID is a Type 2 ID under its Observation Sequence's ID, so
that it carries neither a Sequence nor a sort key:

{T("Record")}{J({"__typename": "Observation", "id": "20000000000000000ZJ700000588000001NJ2V0D", "securityContext": "Z-J70-000-006",
    "author": "Z-J70-000-002", "signedAt": "2026-12-03T13:18:05.412Z", "contentType": "application/json", "payload": '{"percentage":74.5}'})}

A Domain Exception's report, written by AA's Node on finding two heads of one Object, in the Root SC's Domain Exceptions
Sequence `{ROOT_EXCEPTIONS}`; its ID is that Sequence's Base ID and the digest of `HEADS` and the Object's ID:

{T("Record")}{J({"__typename": "Exception", "id": exception_id(ROOT_EXCEPTIONS_CANON, "HEADS", C["id"]), "securityContext": "Z-J70-000-003",
    "author": "Z-J70-000-002", "signedAt": "2026-12-05T10:02:11.031Z", "kind": "HEADS", "subject": C["id"],
    "report": {"evidence": [{"id": "10000000000000000ZJ7000000200000000000000000000000CR8", "key": "Z-J70-000-008", "signedAt": "2026-12-05T10:01:58.2Z"},
                            {"id": "10000000000000000ZJ7000000200000000000000000000000CR9", "key": "Z-J70-000-00Q", "signedAt": "2026-12-05T10:01:59.64Z"}],
               "carried": [], "concerned": [], "referring": []}})}

### 3.2. The review

{P('''Where the Security Context is under Review (domains.md Section 5), the compliance function reads the submission and
composes a `ReviewStatement` naming it by its Version ID, and countersigns it with its own Key: it signs the
submission's bytes followed by the statement's, each preceded by its length in eight bytes, most significant first
(records.md Section 3.1). The `Review` is the statement text with the signature beside it (perimeters.md Section 5).''')}

{G(BLOCKS[2])}

The compliance function's statement text, and the Review which carries it (example-chat.md Section 3):

{T("ReviewStatement")}{J(json.loads(C["review_statement"]))}

{T("Review")}{J(C["review"])}

### 3.3. The Notarisation

{P('''A Trusted Node which admits a record composes a `NotaryStatement`: who it is, when, the Version's identifiers, which it
confirms, what it admitted, and the signature of the Notarisation before it where the record came from another Domain,
so that the chain is by value. The Node countersigns the submission with the statement, with its own Key, which binds
the statement to the submission's bytes; the `Notarisation` is the text with the signature beside it (records.md Section
4). On a write under Review the statement carries the `Review` exactly as the reviewer signed it, a text with its
signature, so that one Notarisation holds two envelopes, one inside the other.''')}

{G(BLOCKS[3])}

AA's Node's statement text, the Review within it, and the Notarisation which carries it (example-chat.md Section 4):

{T("NotaryStatement")}{J(json.loads(C["aa_statement"]))}

{T("Notarisation")}{J(C["aa_notarisation"])}

### 3.4. The Version

{P('''The `Version` is the record's value: the submission text and the Author's signature as submitted, plus its identifiers,
copied from the submission so that a reader finds them without parsing it. It is immutable and identical on every copy (records.md Section 3.3).''')}

{G(BLOCKS[4])}

{T("Version")}{J(C["value"])}

### 3.5. Metadata and the stored record

{P('''The `Metadata` is what the store keeps beside the value and may add to as the record travels: the
Node through which the record came, and the Notarisations, one per Perimeter crossed, in order, never removed. The
`Item` is the two together under the keys the store finds them by (records.md Section 8).''')}

{G(BLOCKS[5])}

Alice's message as stored in AA, every member shown (example-chat.md Section 4):

{T("Item")}{J(C["stored_aa"])}

### 3.6. Payloads within records

{P('''A System Entity's record is a Version like any other, in a System Sequence of its Security Context: the types of
Sections 4 to 6 are the shapes of the JSON its payload carries. A device's sample is a Version in an Application Sequence
whose payload is the application's. Where a System Entity's record itself carries a part which is an application's, the
Descriptor's application part (Section 4.8), that part is carried as a `Payload`, with the same fields a Submission
carries its own in.''')}

{G(BLOCKS[6])}

{T("Payload")}{J({"contentType": "application/json", "bytes": '{"about":"chat","schema":"Z-J70-000-00B"}'})}

## 4. System Entities

### 4.1. Domain

{G(BLOCKS[7])}

{T("Domain")}{J({"id": "Z-J70-000-000", "name": "Alice's household", "blocks": ["0000000000000000ZJ70000"],
    "rootSecurityContext": "Z-J70-000-003", "publicSecurityContext": "Z-J70-000-00R",
    "directorySecurityContext": "Z-J70-000-010", "nodesSecurityContext": "Z-J70-000-011",
    "subBlocks": "Z-J70-000-00S", "subBlockProposals": "Z-J70-000-00T",
    "endpoints": [{"url": "https://aa.example/bruce-db", "serves": ["PULL", "SUBMIT"]}]})}

The Domain record names its Root SC and the Root SC's record names its Domain, each by an allocated ID, so neither is
written first by necessity; Founding allocates both IDs before it writes either record (domains.md Section 2.4).

### 4.2. Principal and Key

{G(BLOCKS[8])}

Alice, naming her own SC, her phone, one of her Devices, a Client with no store and so no system Principal, and the
phone's current signing and wrapping Keys:

{T("Principal")}{J({"id": "Z-J70-000-001", "domain": "Z-J70-000-000", "type": "USER", "securityContext": "Z-J70-000-00V"})}

{T("Device")}{J({"id": "Z-J70-000-004", "principal": "Z-J70-000-001", "name": "Alice's phone", "enrolling": True, "status": "ACTIVE"})}

{T("Key")}{J({"id": "Z-J70-000-008", "principal": "Z-J70-000-001", "cipherSuite": "1-000-002-001", "use": "SIGNING",
    "device": "Z-J70-000-004", "recovery": False, "publicKey": ["Z9x2c3Ld…"], "status": "CURRENT"})}

{T("Key")}{J({"id": "Z-J70-000-00Q", "principal": "Z-J70-000-001", "cipherSuite": "1-000-002-003", "use": "WRAPPING",
    "device": "Z-J70-000-004", "recovery": False, "publicKey": ["q4Rt7mWa…", "Hc0aVb5K…"], "status": "CURRENT"})}

### 4.3. Delegation

{G(BLOCKS[9])}

Alice's Delegation to AA's Trusted Node, used when it carries out a change she scheduled, while she is away:

{T("Delegation")}{J({"subject": "Z-J70-000-001", "actor": "Z-J70-000-002", "permissions": ["READ", "WRITE"], "securityContexts": []})}

AA's treasury, an authority, which has no Keys, naming its SC, whose Admins govern it, and its Delegation to Alice,
written by one of them, under which she writes in the treasury's name the list of those it authorises to trade with BB,
and nothing else:

{T("Principal")}{J({"id": "Z-J70-000-00Y", "domain": "Z-J70-000-000", "type": "AUTHORITY", "description": "Treasury",
    "securityContext": "Z-J70-000-00X"})}

{T("Delegation")}{J({"subject": "Z-J70-000-00Y", "actor": "Z-J70-000-001", "permissions": ["WRITE"], "securityContexts": ["Z-J70-000-00Z"]})}

### 4.4. Security Context, Membership and Edge

{G(BLOCKS[10])}

AA's Root SC, a clear one, whose CipherSuite the Domain's own records follow, and which alone has no parent; the
chat's Security Context, a clear one, which Alice made in her own SC; and AA's oversight Security Context, an encrypted
one, made under the Root SC:

{T("SecurityContext")}{J({"id": "Z-J70-000-003", "domain": "Z-J70-000-000", "name": "Root", "cipherSuite": "1-000-002-001", "encrypted": False,
    "conflictResolution": "SETTLE", "handlesExceptions": True, "domainExceptions": ROOT_EXCEPTIONS})}

{T("SecurityContext")}{J({"id": "Z-J70-000-006", "domain": "Z-J70-000-000", "name": "Chat with Bob", "cipherSuite": "1-000-002-001", "encrypted": False,
    "conflictResolution": "SETTLE", "parent": "Z-J70-000-00V", "handlesExceptions": False, "exceptionsParent": "Z-J70-000-003"})}

{T("SecurityContext")}{J({"id": "Z-J70-000-00M", "domain": "Z-J70-000-000", "name": "Oversight", "cipherSuite": "1-000-002-003", "encrypted": True,
    "rotation": "P1Y", "conflictResolution": "SETTLE", "parent": "Z-J70-000-003", "handlesExceptions": False,
    "exceptionsParent": "Z-J70-000-003"})}

The oversight Security Context's first SC Key:

{T("SCKey")}{J({"securityContext": "Z-J70-000-00M", "number": 1})}

Bob's Membership in the chat, a Foreign Member, and the Edge by which AA's oversight Security Context reads it:

{T("Membership")}{J({"securityContext": "Z-J70-000-006", "member": BOB, "memberKind": "PRINCIPAL", "memberDomain": BB,
    "permissions": ["READ", "WRITE"], "status": "ACTIVE"})}

{T("Membership")}{J({"securityContext": "Z-J70-000-006", "member": "Z-J70-000-00M", "memberKind": "SECURITY_CONTEXT",
    "permissions": ["READ"], "status": "ACTIVE"})}

The Edge's reverse entry, which AA's Trusted Node wrote in the oversight Security Context's own Memberships when it
admitted the Edge, the Edge's first Version, whose ID is its Object ID, the Compound ID of the two SCs (Bob's reverse
entry is BB's to write):

{T("IndexEntry")}{J({"indexed": "80000000000000000ZJ700000060000000000000000ZJ7000000M",
    "objectId": "80000000000000000ZJ700000060000000000000000ZJ7000000M",
    "payload": json.dumps({"securityContext": "Z-J70-000-006", "member": "Z-J70-000-00M", "memberKind": "SECURITY_CONTEXT",
        "permissions": ["READ"], "status": "ACTIVE"}, separators=(",", ":"))})}

Alice's SecurityContextMemberKey for the oversight Security Context under her phone's wrapping Key, under which she
reads on the phone what is written under its first SC Key; her other Devices and her Recovery Key have one each:

{T("SecurityContextMemberKey")}{J({"securityContext": "Z-J70-000-00M", "member": "Z-J70-000-001", "wrappingKey": "Z-J70-000-00Q",
    "scKey": 1, "wrapped": "Yk2pFh6tNb…"})}

### 4.5. Policy, Binding and CipherSuite

{G(BLOCKS[11])}

The Owner's Decision Policy as published, a label with no form, which the Registry's Allocations cite; then AA's
Review Binding for the chat:

{T("Policy")}{J({"id": "1-000-001-000", "name": "Owner's Decision",
    "description": "The record's Author, an Owner of the Domain or a Node acting for one, decided what it records."})}

{T("Binding")}{J({"__typename": "ReviewBinding", "id": "Z-J70-000-00N", "policy": "1-000-001-005", "critical": True,
    "securityContext": "Z-J70-000-006", "reviewer": "Z-J70-000-005"})}

{G(CIPHER_SUITE_BLOCK)}

Suite 1, as bruce-db publishes it in the Registry Domain (protection.md Section 3.2):

{T("CipherSuite")}{J({"id": "1-000-002-001", "name": "Suite 1", "signatureScheme": "Ed25519 (RFC 8032)",
    "keyWrapping": "X25519 with HPKE base mode, HKDF-SHA-512, ChaCha20-Poly1305 (RFC 9180)",
    "recordCipher": "XChaCha20-Poly1305", "chainDerivation": "HKDF-SHA-512",
    "tagFamily": "Poly1305, one-time", "poolBytesPerTag": 32, "shardingField": "GF(2^8), points 1 to 255"})}

### 4.6. Node

{G(BLOCKS[12])}

{T("Node")}{J({"domain": "Z-J70-000-000", "principal": "Z-J70-000-002", "generation": 1,
    "endpoints": [{"url": "https://aa.example/bruce-db", "serves": ["PULL", "SUBMIT"]}]})}

The grant of the Node's sub-Block, the first Version in the Domain's sub-Blocks, at position 1, and a later request by
another Node for one of its own, in the Domain's sub-Block Proposals:

{T("SubBlockGrant")}{J({"node": "Z-J70-000-002", "subBlock": "0000000000000000ZJ7001", "status": "GRANTED"})}

{T("SubBlockRequest")}{J({"node": "Z-J70-000-00V"})}

The Node's ID mark after it reserved 128 IDs from `Z-J70-000-100`: the last of them, `Z-J70-000-13Z`, is this
Version's ID, and the Node issues from `Z-J70-000-100` to `Z-J70-000-13Y`, then reserves again:

{T("IdMark")}{J({"node": "Z-J70-000-002", "block": "0000000000000000ZJ70000", "reservedTo": "Z-J70-000-140"})}

### 4.7. Peering and Pool

{G(BLOCKS[13])}

BB's record of the Peering with AA (example-chat.md Section 5), and its pool:

{T("Peering")}{J({"domain": BB, "peer": "Z-J70-000-000", "securityContexts": ["Z-J70-000-006"], "direction": "BOTH",
    "oversight": {"securityContext": BB_OVERSIGHT, "requires": "READ"}, "pool": BB_POOL,
    "sharding": {"n": 2, "k": 2, "t": 1},
    "routes": [{"shard": 1, "url": f"https://relay.provider-one.example/{AA_CANON}"},
               {"shard": 2, "url": f"https://relay.provider-two.example/{AA_CANON}"}], "status": "ACTIVE"})}

{T("Pool")}{J({"id": BB_POOL, "peering": BB_PEERING, "size": 1048576, "consumed": 204816,
    "provenance": "exchanged in person, 2026-11-20; hardware source"})}

### 4.8. Descriptor

{G(BLOCKS[14])}

The chat Sequence's Descriptor:

{T("Descriptor")}{J({"securityContext": "Z-J70-000-006", "sequenceType": "APPLICATION", "dataSetType": "ORDERED_LIST",
    "application": {"contentType": "application/json", "bytes": '{"about":"chat","schema":"Z-J70-000-00B"}'}})}

Bob's Export record in BB's Peering Security Context for AA, by which BB lets him be a Foreign Member of AA's SCs
(peering.md Section 7.1), and a Local Exception on Alice's phone for a record refused under a replaced SC Key
(exceptions.md Section 2):

{T("Export")}{J({"principal": BOB, "peer": "Z-J70-000-000", "allowed": True})}

{T("LocalException")}{J({"refused": C["id"], "code": "SC_KEY_REPLACED", "words": "SC Key 1 has been replaced by 2", "state": "WAITING"})}

### 4.9. Attestation

{G(BLOCKS[19])}

Alice's DirectoryInfo in AA's Public SC, which every Principal of AA reads and which crosses to peers with her public
records, and another for her family, in their SC, with what she tells only them:

{T("Attestation")}{J({"subject": "Z-J70-000-001", "label": "public", "claims": [{"name": "1-000-005-000", "value": "Alice"},
    {"name": "1-000-005-00B", "value": "alice@aa.example"}], "documents": [], "attachments": [], "basis": []})}

{T("Attestation")}{J({"subject": "Z-J70-000-001", "label": "family", "claims": [{"name": "1-000-005-001", "value": "Ali"},
    {"name": "1-000-005-00C", "value": "+447700900123"}], "documents": [], "attachments": [], "basis": []})}

Two of the statements a solicitor, a Principal of another Domain, made when checking Alice's identity in person, each
written into an encrypted SC Alice made for it: that she is over 18, from her passport and her driving licence, which
the solicitor may revoke on a list kept best effort; and a copy of her passport, with what it shows. Their `basis`, the
professional body's attestation of the solicitor, is carried whole, an Item as Section 3.5 shows one, and is left out
here for length:

{T("Attestation")}{J({"subject": "Z-J70-000-001", "label": "identity check, over 18",
    "claims": [{"name": "1-000-005-007", "value": "18"}], "policy": "1-000-001-007",
    "documents": [{"policy": "1-000-004-001", "jurisdiction": {"system": "ICAO_9303", "value": "GBR"},
        "authority": "HMPO", "validFrom": "2022-03-01", "validUntil": "2032-03-01"},
      {"policy": "1-000-004-002", "jurisdiction": {"system": "ISO_3166_1_ALPHA_2", "value": "GB"},
        "authority": "DVLA", "validFrom": "2021-06-15", "validUntil": "2031-06-14"}],
    "attachments": [], "basis": [],
    "status": {"list": "Z-K00-000-006", "policy": "1-000-001-00C"}})}

{T("Attestation")}{J({"subject": "Z-J70-000-001", "label": "identity check, passport", "claims": [
    {"name": "1-000-005-00F", "value": "123456789"}, {"name": "1-000-005-004", "value": "EXAMPLE"},
    {"name": "1-000-005-003", "value": "ALICE"}, {"name": "1-000-005-008", "value": "GBR", "system": "ICAO_9303"},
    {"name": "1-000-005-005", "value": "1990-01-31"}], "policy": "1-000-001-008",
    "documents": [{"policy": "1-000-004-001", "jurisdiction": {"system": "ICAO_9303", "value": "GBR"},
        "authority": "HMPO", "validFrom": "2022-03-01", "validUntil": "2032-03-01"}],
    "attachments": [{"blob": "Z-J70-000-00W", "contentType": "image/jpeg", "sha256": "DvisRHfpvR4pPU4RBafyYvW+v3n3hlTpMn/je9o5FWo=",
        "description": "The photograph page"}], "basis": []})}

AA's directory of its workers, kept as a corporation's would be, beside Alice's own DirectoryInfo, and its list of those
authorised to trade with a peer, which the Peering covers, with the corporation's revocation list maintained:

{T("Attestation")}{J({"subject": "Z-J70-000-001", "label": "HR", "claims": [{"name": "1-000-005-002", "value": "Example, Alice"},
    {"name": "1-000-005-00J", "value": "10243636"}], "policy": "1-000-001-00F", "documents": [], "attachments": [],
    "basis": []})}

{T("Attestation")}{J({"subject": "Z-J70-000-001", "label": "FX execution", "claims": [{"name": "1-000-005-00K",
    "value": "Execute foreign exchange trades with BB"}], "policy": "1-000-001-00G", "documents": [], "attachments": [],
    "basis": [], "notValidAfter": "2027-12-31"})}

A revocation in the solicitor's list of the first, which names only the list and the Attestation's Object ID:

{T("Revocation")}{J({"list": "Z-K00-000-006", "attestation": "Z-K00-010-000", "reason": "Issued in error"})}

## 5. The Registry's records

{G(BLOCKS[15])}

{T("Allocation")}{J({"blockPrefix": "1J700000000000000000000", "reservation": "1J700000000000000000", "name": "Alice's household",
    "status": "ALLOCATED", "allocated": "2026-12-05", "policy": "1-000-001-000"})}

{T("Contact")}{J({"blockPrefix": "1J700000000000000000000", "address": "bruce-id@example.com",
    "verifications": [{"time": "2026-12-05T10:02:11Z", "purpose": "new Block"}]})}

## 6. The Peering Security Context's messages

{G(BLOCKS[16])}

{T("Announcement")}{J({"kind": "SEEKING", "prefix": "ZMXZ23N2D"})}

{T("Answer")}{J({"prefix": "ZMXZ23N2D", "accepted": False, "reason": "within a Prefix held by another peer"})}

## 7. Messages on the wire

{P('''The messages between a Client and a Trusted Node, between a Trusted Node and a compliance function, and between a
Trusted Node and a relay, are never stored. Those between a Client, a Trusted Node and a compliance function implement
the `Message` interface and carry `__typename` first, naming their type, so that a reader of example-chat.md can find
it here. The compliance function's answer is a `Reviewed`, carrying its `Review` (Section 3.2). A relay is asked with
`Changes` and answers with `Shard`s, each of one type, which need no `__typename`.''')}

{G(BLOCKS[17])}

{P('''The examples are in example-chat.md: `Submit` in Section 2, `ReviewRequest`, `Reviewed` and `Rejected` in Section 3,
`Accepted` in Section 4, `Shard` in Section 6 and `Changes` in Section 7.''')}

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
- [x] **Protection's records.** `Key.use`, `SecurityContext.rotation`, the `SCKey` record and `Shard.randomness`
  follow protection.md; `SecurityContextMemberKey` is one Object per SC and wrapping Key, a Version per wrap.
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
- [x] **`Message` is an interface** (11 December 2026), not a union, with the field every message shares, now `id`,
  earlier `contentHash`; the compliance function answers with `Reviewed`, so that a stored Review carries no
  `__typename`, and a relay's `Changes` and `Shard` are not Messages.
- [x] **Records of 16 and 17 December 2026.** A submission is a `Record`, an interface implemented by `Object`,
  `Observation` and `Exception`, its `__typename` first; IDs are allocated by the writer, so the Notary confirms them
  and `Accepted` gives back only its Notarisation; there is no Content Hash: messages are named by `id`, and a Review
  and a Notarisation are countersigned, the submission's bytes and the statement's each preceded by its length in eight
  bytes, most significant first; `versionTime` is replaced by `signedAt` and the application's `sortKey`, with `expires`
  and `reencrypts`; `KeyPeriod` by `SCKey` and `keyPeriod` by `scKey`; the SC names its `conflictResolution`, `SETTLE`
  or `RESOLVE`, and whether it handles its Exceptions; the Domain names its Public SC; the Descriptor's identification
  is gone and `SequenceType` gains `OBSERVATION`; `Export`, `LocalException` and External Principals are new;
  `Domain.since` and the `DOSSIER` endpoint are gone.
- [x] **A Principal's name** is its DirectoryInfo's (18 December 2026): `Principal.name` is gone, and a Founding
  writes each Principal's DirectoryInfo in the Public SC.
- [x] **SC parents and index entries** (18 December 2026): `SecurityContext.parent` names the SC an SC was made
  under, by an Admin of it, and is an Edge granting every Permission; `IndexEntry` is the record the Perimeter writes
  beside a record listed in an index other than its own: the Domain's SCs and Principals, Foreign Principals, an SC's
  Sequences, and a Membership's reverse entry.
- [x] **A Principal's SC is an ordinary SC** (18 December 2026): `Principal.securityContext` names it; it has an ID
  of its own, a record and a Membership giving the Principal Read and Write, and the Rule which gave every Principal an
  SC with its own ID, and Read and Write in it without a Membership, is gone.
- [x] **Authorities** (18 December 2026): `PrincipalType` gains `AUTHORITY`, a Principal with no Keys in whose name
  Actors write under Delegations, which an Admin of its SC or an Owner writes; `Admitted` gains `actor` and
  `delegation`, so that a Notarisation says which Delegation a delegated write was admitted under.
- [x] **Attestations** (18 December 2026): `Attestation`, with `Claim`, `Code`, `DocumentChecked`, `Attachment`,
  `Status` and `Revocation`, in each SC's directory, replace `Profile`; a Principal's DirectoryInfo for the Domain is
  its Attestation about itself in the Public SC; claim names are IDs (bruce-id.md Section 6.5), and documents are named
  by document Policies (domains.md Sections 3.6 and 5.1). An Attestation carries no Keys, and a Revocation names its
  list and the Attestation's Object ID, its ID the Compound ID of the two, with no random status ID.
- [x] **Owned Sequences and sub-Blocks** (19 December 2026): a Descriptor names an Owned Sequence's `sequencer`, the
  Trusted Node which alone admits its Versions; the Domain names its sub-Blocks Owned Sequence and its Proposals;
  `SubBlockGrant` and `SubBlockRequest` are their records, and the Node record's `subBlock` is gone.
- [x] **ID marks** (19 December 2026): `IdMark` is a Node's high-water mark of the IDs it issues from a Block, or of
  the Type 1 IDs it allocates under its own Base ID, in a new index, the Node's ID marks, in its own SC; a Founding
  writes the founding Node's first of each.
- [ ] **registry.md's Allocation** writes `status` as `allocated` and `private-notice`; it should follow the enum's
  spelling, `ALLOCATED` and `PRIVATE_NOTICE`.
- [x] **CipherSuites are records** with IDs `1-000-002-000` to `1-000-002-ZZZ`, Suite 1 `1-000-002-001`; an SC names
  its suite by `BruceId`. A Shard is a `SignedText` signed by the Node which made it, with its tag beside it.
- [x] **SecurityContextMemberKey** replaces foundations.md Section 8.6's Key Grant; SC Keys and their rotation are
  protection.md Section 6's, with no grace period.
- [ ] **Stored records' types.** A message carries `__typename`; a stored record's type is known from its Sequence's
  Kind. Whether the payload of a System Entity's record should carry `__typename` too, for readers and for
  bruce-graphql's interfaces, is open.
"""
(HERE.parent / "record-types.md").write_text(doc, encoding="utf-8")
print("written", doc.count("\n"))

# The schema alone, which build.rs generates bruce-db's record types from.
parts = [block.strip("\n") for block in BLOCKS + [CIPHER_SUITE_BLOCK]]
schema = ("# Generated by docs/tools/record_types.py from the schema in docs/record-types.md; edit that script, not this file.\n\n"
          + "\n\n".join(parts) + "\n")
(HERE.parent.parent / "graphql").mkdir(exist_ok=True)
(HERE.parent.parent / "graphql" / "records.graphql").write_text(schema, encoding="utf-8")
print("written graphql/records.graphql", schema.count("\n"))
(HERE.parent.parent / "tests").mkdir(exist_ok=True)
(HERE.parent.parent / "tests" / "record_examples.json").write_text(
    json.dumps(EXAMPLES, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
print("written tests/record_examples.json", len(EXAMPLES))
