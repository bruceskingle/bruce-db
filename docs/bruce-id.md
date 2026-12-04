# Bruce IDs

## 1. Introduction

### 1.1. Purpose and scope

A Bruce ID is an identifier allocated from a hierarchical address space modelled on IPv6. A Base ID is 130 bits,
written as 26 characters of 5 bits. An optional timestamp identifies an entity at a moment, for time series data. IDs
are written in a base-32 alphabet of the digits and the capital letters other than `E`, `I`, `O` and `U`, so that they
are readable and hard to confuse when spoken, with no upper and lower case, no `I` and `1` and no `O` and `0`, sort
correctly as plain text, spell few words, and are legal in a file name, a URL and a DNS label without escaping.

This document specifies the alphabet, the text forms and how they are parsed, the structure of an ID, timestamps, the
address space, the registry through which blocks of the space are allocated, how a node issues IDs, and how an ID is
validated. It does not specify what an ID identifies: that is for the documents which define the things identified,
see Section 10.

### 1.2. Conventions

The key words MUST, MUST NOT, REQUIRED, SHALL, SHOULD, SHOULD NOT, RECOMMENDED, MAY and OPTIONAL are to be interpreted
as described in RFC 2119 and RFC 8174 when, and only when, they appear in capitals.

A word with a capital letter is a term defined in Section 2 and is used only in the sense defined there. A paragraph
marked _recommended_ describes a choice which an implementer MAY change; everything else is normative.

### 1.3. Why identifiers are allocated

bruce-db initially identified every record by the SHA-256 hash of a JSON object describing it. Bruce IDs replace
those hashes, for these reasons:

- **A hash identifier rests on assumptions about the hash.** Its uniqueness depends on collision resistance, and a hash
  of an object which contains a secret key makes a public identifier a function of a secret. bruce-db now assumes that
  every computational assumption of cryptography may be invalidated (overview.md, Section 4), so neither property can
  be relied on. An allocated identifier has neither problem: its uniqueness is a matter of bookkeeping, and it is a
  function of nothing.
- **Allocation records provenance.** A random identifier is unique, but nothing records who issued it. With allocated
  blocks, every identifier traces back to the node which was entitled to issue it.
- **IPv6 is the model.** It offers hierarchical delegation of prefixes and private ranges with random prefixes
  (RFC 4193). A Base ID keeps these ideas at a size of 130 bits, 26 characters of 5 bits, so that each prefix is a
  whole number of characters.
- **Owner first, then time.** A timestamped ID puts the Base ID first, so that one entity's records sort together in
  time order. This suits a time series from a sensor, and a store such as DynamoDB in which the Base ID is the
  partition key and the time the sort key. UUIDv7 puts the time first because it serves a different purpose, new rows
  in a B-tree.
- **Allocations are permanent.** A block, once allocated, is never reclaimed or reused.

An ID says nothing about the content of what it identifies. Where an object must be shown to belong with its ID, a
checksum or an authenticator is kept alongside it; that is outside this specification.

## 2. Terminology

- **Bruce ID**, or **ID**: any identifier of this specification.
- **Base ID**: the 130-bit value which identifies an entity, written as 26 characters, without a timestamp.
- **Type**: the kind of an ID, which determines which fields it has. The initial Types are 0, 1 and 2 (Section 4.2).
- **Type header**: the first one or more characters of an ID, which encode its Type.
- **Field**: one fixed-width part of an ID: the Base ID, the seconds, or the nanoseconds.
- **Alphabet**: the 32 characters in which an ID is written (Section 3.1).
- **Canonical form**: the fixed-width text of an ID, the only form stored, compared or sorted (Section 3.2).
- **Short form**: a Type 0 ID's Canonical form with its leading zeros removed and a hyphen before every third
  character from the right.
- **Short ID**: a Base ID whose Short form has six characters or fewer, reserved for assignment by this specification.
- **Exclusion list**: the groups of characters which no Short ID may contain (Section 6.3).
- **Write**: to produce the text of an ID in one of its forms. **Parse**: to read text in any form back to the ID.
- **Prefix**: the first _k_ characters of a Base ID in canonical form, which are exactly its top 5*k* bits.
- **Block**: the set of Base IDs which share a Prefix; its size is written /5*k* for _k_ characters (Section 6.1).
- **Global ID**: a Base ID in the part of the address space allocated through the Registry.
- **Private ID**: a Base ID in the part of the address space which a Deployment assigns to itself.
- **Null ID**: the Base ID of all zero bits, meaning "no ID"; never issued.
- **Registry**: the record of which Blocks are allocated to which Holders: a JSON file in a GitHub repository.
- **Holder**: the email address to which a Block is allocated, standing for the person, organisation or node which
  controls that address.
- **Allocation**: an entry in the Registry granting a Block to a Holder, permanently.
- **Sub-allocation**: an Allocation of a Block within a Block its Holder holds, to another Holder.
- **Deployment**: an installation which assigns itself a private range of the address space.
- **Node**: an actor which issues IDs from Blocks it holds.
- **Timestamped ID**: an ID of Type 1 or 2, identifying its Base ID's entity at an instant.

## 3. Text forms

### 3.1. The alphabet

The Alphabet has 32 characters: the ten digits and the 22 capital letters other than `E`, `I`, `O` and `U`. In order of
value they are:

```
0123456789ABCDFGHJKLMNPQRSTVWXYZ
```

| Values | Characters |
| --- | --- |
| 0 to 9 | `0` to `9` |
| 10 to 15 | `A B C D F G` |
| 16 to 23 | `H J K L M N P Q` |
| 24 to 31 | `R S T V W X Y Z` |

The characters are in ASCII order, so that a character's value increases with its code, and IDs of one length sort as
text exactly as their values sort. `I` and `O` are left out because they are confused with `1` and `0`, and `E` and `U`
so that an ID spells few words; `A` is kept so that the Alphabet is letters and digits only, legal everywhere without a
substitute. Section 6.3 says how the words which `A` and the digits still allow are kept out of the IDs people read.

### 3.2. The forms

An ID is a value: a Type and its Fields (Section 4). It is written as text in one of two forms, and a parser
(Section 3.4) reads either back to the same value.

- The **Canonical form** is fixed-width: every character of every Field is written, leading zeros included, there are
  no hyphens or spaces, and letters are upper case. It is the only form used in storage, in comparison and in sorting,
  and the Short form is defined from it.
- The **Short form** exists for a Type 0 ID only: the Canonical form with every leading `0` removed, the Type header
  among them, since it is itself a `0`, and a hyphen before every third remaining character counted from the right:
  `1-234`, `123-456`, `12-345-678-9BC`. At least one character remains, so the Short form of the Null ID is `0`. A
  Type 1 or 2 ID has no Short form and never begins with `0`, so a string of fewer than 27 characters is always a Short
  form.
  An ID with its leading zeros removed MUST be written with its hyphens; the parser accepts it without them, but no
  implementation writes it so. The Short form is for people: logs, user interfaces, documentation and debugging.

| Canonical | Short |
| --- | --- |
| `000000000000000000000000123` | `123` |
| `000000000000000000123456789` | `123-456-789` |
| `01J700000000000000000000058` | `1J-700-000-000-000-000-000-000-058` |
| `0ZMXZ23N2C00000000000000001` | `ZM-XZ2-3N2-C00-000-000-000-000-001` |

### 3.3. Sorting

Only the Canonical form sorts. Any context which sorts or compares IDs as text, such as a sort key, a file name or a
directory, MUST hold the Canonical form. The Short form is variable-width and is never sorted or compared as text.
Leading zeros are never replaced by spaces.

### 3.4. Parsing

A parser reads a string in either form and recovers the ID:

1. Remove every `-`.
2. Fold to upper case, because a case-insensitive file system or name service may return an ID in lower case.
3. Reject any character outside the Alphabet. `E`, `I`, `O` and `U` are rejected, and `O` is not read as `0` nor `I` as
   `1` in the manner of Crockford's base 32.
4. If fewer than 27 characters remain, pad on the left with `0` to 27 characters: the string was a Short form.
5. Read the Type header (Section 4.1), and reject it if it is not minimal or the Type is unknown.
6. Require exactly the length the Type demands, 27, 40 or 46 characters, and read each Field (Section 4.3), rejecting a
   non-zero pad bit or a nanosecond count of 1,000,000,000 or more.

Whitespace is not part of either form: a parser rejects it, and a caller which reads IDs from a file trims it first.
Whatever the parser's caller stores or compares, it writes in the Canonical form at once, so that one ID is never held
under two spellings.

### 3.5. Implementations

An implementation MUST provide the parser of Section 3.4 and methods which write the Canonical and Short forms of
Section 3.2. Its tests MUST show that every form it writes, for every Type, parses back to the ID it was written from,
and that the Canonical form preserves order (Appendix A).

## 4. Structure

In Canonical form an ID is a Type header followed by fixed-width Fields. The Type determines which Fields follow, so
that every ID of one Type has one length.

### 4.1. The Type header

The first character has a value _v_ from 0 to 31:

- If _v_ < 16, the top bit clear, the Type is _v_ and the header is this one character.
- If _v_ ≥ 16, the top bit set, the low four bits give _n_ = _v_ − 16, and the next _n_ + 1 characters, from 1 to 16 of
  them, hold the Type number, most significant first. Types up to 80 bits are therefore possible.

A header MUST be minimal: Types 0 to 15 use the one-character form only, and an extended header uses the fewest
characters which hold the Type, with no leading `0`. A parser MUST reject a header which is not minimal, so that each
ID has exactly one spelling. Type 16 is written `HH` and Type 1000 is written `JZ8`.

### 4.2. The initial Types

| Type                             | Header | Fields after the header                     | Length        |
| -------------------------------- | ------ | ------------------------------------------- | ------------- |
| 0, a Base ID                     | `0`    | Base ID (26)                                | 27 characters |
| 1, timestamped to the second     | `1`    | Base ID (26), seconds (13)                  | 40 characters |
| 2, timestamped to the nanosecond | `2`    | Base ID (26), seconds (13), nanoseconds (6) | 46 characters |

Two IDs of different Types are distinct values, however alike their internal structure may appear. A Type 1 ID and a
Type 2 ID with the same Base ID and seconds, the Type 2 ID having zero nanoseconds, are NOT the same value.

For this reason, any entity issuing timestamped IDs SHOULD issue all IDs in the same Type.

Types 3 to 15 and every extended Type are reserved. A new Type is added only by a change to this specification
(Section 11).

### 4.3. Field encoding

Each Field is a fixed-width bit string, most significant bit first, written 5 bits to a character. The Base ID and the
nanoseconds fill their characters exactly. The seconds Field holds 64 bits in 13 characters and so has one pad bit on
the left, which MUST be zero; a parser MUST reject an ID in which it is not.

| Field | Bits | Characters | Pad bits |
| --- | --- | --- | --- |
| Base ID | 130 | 26 | 0 |
| Seconds, sign bit flipped | 64 | 13 | 1 |
| Nanoseconds | 30 | 6 | 0 |

The Canonical text of a Base ID is its value written in base 32, so its first _k_ characters are exactly its top 5*k*
bits, and a Block is a plain string Prefix of the Base ID Field. The nanoseconds take 30 bits, the fewest which hold
999,999,999.

### 4.4. Binary form

For binary storage, one byte for each character of the Type header holding its value from 0 to 31, then
the Base ID as 17 bytes with the top six bits zero, the seconds as 8 bytes and the nanoseconds as 4 bytes with the
top two bits zero, all most significant byte first: 18, 26 and 30 bytes for Types 0, 1 and 2. Binary IDs sort in the
same order as canonical text.

## 5. Timestamps

### 5.1. Representation

A timestamp is a signed 64-bit count of seconds since 1970-01-01T00:00:00Z, Unix time in UTC, and for Type 2 an
unsigned count of nanoseconds. It spans about 292 billion years on either side of 1970.

- **Seconds** are a signed 64-bit integer _s_, stored as the unsigned value _s_ XOR 0x8000000000000000, that is with
  the sign bit flipped, so that times before 1970 sort before times after it. A parser flips the bit back.
- **Nanoseconds** are an unsigned count from 0 to 999,999,999, always counted forward from the seconds value, as in
  Rust's `Duration` and `SystemTime`. Half a second before 1970 is _s_ = −1, nanoseconds = 500,000,000. A count of
  1,000,000,000 or more is invalid.
- **Leap seconds** are not represented, because Unix time does not represent them: a system clock may repeat or step
  back a second when one occurs. This is the system clock's behavior and not something the ID scheme adds; an
  application which cares about it deals with it as it would with any clock correction.
- A Timestamped ID names its Base ID's entity at that instant, for example sensor X's reading at time _t_. It is a
  different ID from the Type 0 Base ID and needs no Allocation of its own.

### 5.2. Uniqueness

Any entity which issues IDs which must be unique MAY consider using the last value plus one nanosecond
if the clock is not later than the last ID issued for this Base ID.

## 6. The address space

### 6.1. Blocks

A Block is any Prefix of 1 to 26 characters; a Prefix of all 26 characters is a single ID. A Block of _k_ characters
holds 2^(130 − 5*k*) IDs, so that each further character divides the size by 32. A need which falls between two powers
of 32 is met with several adjacent Blocks, preferably consecutive siblings under one parent.

A Block's size is written, after IPv6, as a slash and the number of fixed bits, five per character: a Block of one
character is a /5, `1J7` is a /15, `0D` is a /10, and a single ID is a /130. The notation names a size, not a Block;
a Block itself is named by its Prefix.

A **Global ID** is a Base ID in the part of the address space which the Registry allocates: the first characters `1`
to `9` and `A` to `G` (Section 6.4). Its uniqueness rests on allocation, not on chance. The Registry grants a Block to
one Holder and never grants an overlapping Block to another, so Global IDs issued by different Holders cannot collide.
Every Global ID is traceable to the Holder of the longest allocated Block which contains it (Section 9.2), an
Allocation is permanent, and the Registry is public, so a Global ID is safe in anything shared between organisations. A
Private ID (Section 6.2) is unique only with high probability, and only among the Deployments which happen to meet.

_Recommended policy:_ global Allocations start under `1`, and `2` and above are left untouched until `1` is well used.
Within a parent, Blocks are allocated sparsely, with siblings spaced apart, so that a Holder can later be given the
adjacent Block when it needs to grow.

### 6.2. Private ranges

A Deployment takes its own /45: the character `Z` followed by 8 random characters, 40 random bits. It needs no
registration, and in practice it does not collide with another Deployment's. This is IPv6's unique local address scheme
(RFC 4193), and it avoids the IPv4 problem of every network sharing `10.0.0.0/8` and clashing when two merge.

```
Z MXZ23N2C ...................
| 40 random bits  | 85 bits for the Deployment |
```

- **Creating one.** The Deployment takes 40 bits from a cryptographically secure random source, writes them as 8
  characters and puts `Z` in front. It MUST NOT derive them from a time, a host name or a MAC address. It does this once
  and keeps the Prefix in its configuration.
- **Within the /45** the Deployment has 2^85 IDs and allocates them as it likes. _Recommended:_ it keeps its own
  Registry file in the format of Section 7, so that the same tools work.
- **Chance of collision.** About *n*² / 2^41 for _n_ Deployments: about 5 in 10 million for 1,000, and about 1 in 20,000
  for 10,000.
- **Merging.** Two private spaces combine without renumbering. Comparing the two 9-character Prefixes is the only check
  needed.
- **Optional notice.** A Deployment which expects to interoperate MAY list its Prefix in the global Registry with the
  status `private-notice`. That grants nothing; it lets continuous integration catch the rare clash early.
- **Private IDs stay private.** They are never renumbered into global space. An object which later needs a global
  identity is given a Global ID as well, and the application records the mapping.

Only the Deployment which owns a private Prefix can check its IDs fully. Anyone else can confirm only that an ID is
private.

### 6.3. Short IDs

A Short ID is a Base ID whose Short form has six characters or fewer: the values 1 to 32^6 − 1, about a thousand
million of them, all within the reserved `0` range. They are the IDs people will remember, type and say, and they are
reserved for assignment by this specification, as IANA assigns special-purpose addresses. A Node MUST NOT issue one.

Because a Short ID is read by people, two rules keep it from spelling what it should not:

- A Short form is always written with its hyphens (Section 3.2), so that no group of more than three characters is read
  as a word.
- Before the first Short ID is assigned, an Exclusion list MUST be chosen: the groups of one to three characters which
  no Short ID may contain. A candidate is checked by writing its Short form, reading `0` as `O`, `1` as `I` and `3` as
  `E` in each group, and matching every group against the list; a candidate with a listed group is not assigned. The
  list covers the vulgar and offensive words and initialisms of the major languages, and the numbers with such a
  meaning; it is kept with the Registry, and a group once listed stays listed. An issuer of Global or Private IDs MAY
  apply the same list to the groups of the IDs it issues, at a cost of well under one percent of its Block.

### 6.4. Layout

The first character of a Base ID, its top 5 bits, says what kind of ID it is, so that any ID is classified without a
lookup. This mirrors IPv6, in which `2000::/3` is global and `fd00::/8` is private.

| First character | Purpose | Assigned by |
| --- | --- | --- |
| `0` | Reserved: the Null ID, Short IDs, and `0D` for documentation and tests | This specification |
| `1` to `9`, `A` to `G` (values 1 to 15) | **Global IDs** | The Registry |
| `H` to `X` (values 16 to 29) | Unassigned, kept for the future | Nobody |
| `Y` (value 30) | Reserved for a future centrally assigned private range | Nobody yet |
| `Z` (value 31) | **Private IDs**, self-assigned | Each Deployment |

The Block `0D` is for documentation, tests and examples, and is never valid in production. Short IDs are the
subject of Section 6.3. The range under `Y` corresponds to IPv6's `fc00::/8`. An ID in an unassigned or reserved range
is invalid, except where the range's purpose allows it: the Null ID as a sentinel, `0D` in tests, and a Short ID once
this specification has assigned it.

## 7. The Registry

### 7.1. The Registry file

The central Registry is one JSON file, `registry/allocations.json`, in a GitHub repository. A merged pull request is an
Allocation, and the git history is the audit trail. Anything else that is needed, such as a validator's lookup table,
is generated from this file.

```json
{
  "version": 1,
  "allocations": [
    { "prefix": "1", "holder": "ids@skingle.org", "name": "Skingle registry", "status": "allocated",
      "allocated": "2026-12-03", "note": "First global /5, held by the registry for delegation" },
    { "prefix": "1K", "holder": "ingest-01@skingle.org", "name": "Ingest node 1", "status": "allocated",
      "allocated": "2026-12-03" },
    { "prefix": "1K7", "holder": "sensors-eu@example.org", "name": "EU sensor fleet", "status": "allocated",
      "allocated": "2026-12-03", "note": "Sub-allocated by ingest-01@skingle.org" },
    { "prefix": "ZMXZ23N2C", "holder": "ids@skingle.org", "status": "private-notice", "allocated": "2026-12-03" }
  ]
}
```

| Field | Required | Meaning |
| --- | --- | --- |
| `prefix` | yes | The Canonical characters of the Block, 1 to 26 of them |
| `holder` | yes | The Holder's email address |
| `name` | no | A display name for the Holder |
| `status` | yes | `allocated`, `reserved`, `retired` or `private-notice`, see below |
| `allocated` | yes | The date of the Allocation, as `YYYY-MM-DD` |
| `retired` | if retired | The date it stopped issuing |
| `registry` | no | The URL of a delegated Registry file holding this Block's Sub-allocations, for later use |
| `note` | no | Free text |

A `reserved` Block is held for a Holder which is not yet issuing from it; a `retired` Block issues no new IDs; a
`private-notice` entry is a Deployment's notice of its private Prefix (Section 6.2).

A Holder is an email address because that is all the Registry needs: a name which is unique among Holders, a way to
reach the Holder, and a way to prove, when a request is made, that the requester is the Holder (Section 7.3). Anyone
with an address can hold a Block. An organisation SHOULD use a role address under its own domain, such as
`bruce-id@example.com`, rather than a person's: the file is public, and a Block must not be orphaned when a person
leaves.

### 7.2. Invariants

CI MUST check that:

1. Every `prefix` uses only Canonical characters and is 1 to 26 characters long.
2. `allocated`, `reserved` and `retired` entries start with `1` to `G`. `private-notice` entries are exactly 9
   characters starting with `Z`. Nothing starts with `0` or `H` to `Y`.
3. No two entries have the same `prefix`. Two Blocks are either nested or disjoint, so this is the only clash possible.
4. **Nesting is delegation.** If one entry's Prefix extends another's, the closest enclosing entry is `allocated`, and
   the inner entry is a Sub-allocation made by that entry's Holder. Nothing is nested under a `reserved` or `retired`
   Block.
5. **The file is append-only** compared with `main`: no entry is removed; `prefix` and `allocated` never change;
   `holder` changes only as Section 7.3 allows; and `status` goes only from `reserved` to `allocated` or from
   `allocated` to `retired`. A retired Block is never reallocated, because the IDs issued from it remain valid
   indefinitely.
6. Every `holder` is a syntactically valid email address with its domain in lower case, the entries are sorted by
   `prefix`, and the file is formatted as the repository's formatter writes it, so that diffs stay readable.

### 7.3. Process

- **Requesting a Block** is opening a pull request which adds an entry. CI runs the invariants, the maintainer
  verifies the request, and approves it through CODEOWNERS. `main` is protected: the CI check and a review are
  required, and force-pushes are not allowed.
- **Verification.** Before a request is merged, the Registry maintainer confirms that the requester controls the
  `holder` address, for example by sending a one-time code to it which the requester returns in the pull request.
  Every request which touches a Holder's Blocks, a Sub-allocation, a change of status or a change of address, is
  verified in the same way against the current address. This specification requires the proof, not the mechanism,
  which MAY be automated later.
- **Changing the address.** `holder` changes only on a verified request from the current address. Where that address
  no longer works, the maintainer MAY change it at their discretion, with a `note`. A Block whose Holder cannot be
  reached is merely dormant: its IDs stay valid, and it is never reallocated.
- **Sub-allocation.** A Holder sub-allocates within its own Block by pull request in the same way. A Holder with heavy
  traffic MAY later be given a Registry file of its own, named in the `registry` field.
- **Consumers** pin the Registry to a commit or a signed tag and refresh on a schedule. A validator SHOULD be able to
  report which Registry version it used. A Node which applies the ownership check of Section 9.2 to incoming records
  holds its own copy, obtained with its configuration, so that the check needs no network.
- **Existing Nodes.** Each Node of the existing system is given a Block now, sized for the volume it will issue in its
  lifetime. These Allocations are permanent.

### 7.4. Publication

The Registry file is the only publication, and its GitHub repository the only distribution. Because a Block is a plain
string Prefix, the Registry would map directly onto a DNS reverse tree, one character per label under a reversed name,
should wider distribution ever be wanted, and no ID would change. Nothing is published that way now.

## 8. Issuing IDs

A Node issues Base IDs only from Blocks it holds, and MUST never issue the same Base ID twice, including after a crash
or a restore from backup.

- **A counter** (_recommended_). The Node keeps a persisted high-water mark for each Block. It reserves IDs in batches,
  for example 1,000: it writes the new mark durably before handing out any ID of the batch, then issues from memory.
  After a crash it starts from the persisted mark, and the unused rest of the batch is skipped.
- **Restore from backup.** A restored mark may be stale. On restore the Node MUST jump the mark forward by a safe
  margin, or switch to a fresh Sub-allocation, before issuing again.
- **Random within the Block** is allowed only for a large Block: a Node MAY pick IDs uniformly at random only if the
  Block has at least 100 free bits, a Prefix of 6 characters or fewer. The chance of collision is then negligible
  without any state, at the cost of dense, ordered IDs.
- **Exhaustion.** A Node requests a new Block when half of the current one is used, not when it is full.
- **Timestamped IDs** need no Allocation. The issuer applies the uniqueness rule of Section 5.2 to the Base ID it
  stamps. A sensor's Base ID typically comes from the Block of the Node which registered the sensor.
- A Node MUST NOT issue the Null ID, a Short ID, an ID in `0D` outside tests, or an ID from a `reserved` or `retired`
  Block.

## 9. Validation

Validation answers two questions: is this a well-formed Bruce ID, and which Holder was entitled to issue it? It runs
in two stages, so that the first can be done anywhere with no data.

### 9.1. Stage 1: syntax, without a lookup

1. Parse the string (Section 3.4), which rejects every malformed ID in any form.
2. Classify the range by the Base ID's first character: null, documentation, global, unassigned, reserved private or
   private. Reject the unassigned and reserved ranges; reject the Null ID, `0D` outside tests, and a Short ID which
   this specification has not assigned.
3. Write the Canonical form. That is the value to store and compare.

### 9.2. Stage 2: ownership, for Global IDs

1. Find the longest Registry Prefix which is a Prefix of the Base ID. At most 26 set lookups are needed, from the full
   Base ID down to its first character.
2. If there is none, the ID is in global space but was never allocated, and is invalid.
3. Otherwise return the matching entry: Holder, Block, status and the Registry version used. An ID from a `retired`
   Block is valid, having been issued before retirement. A `reserved` Block should have issued no IDs, which the
   validator reports.
4. For a Private ID only its own Deployment can run this stage, against its own Registry file. Everyone else reports
   "private, prefix `ZXXXXXXXX`".

This stage is not only a diagnostic. A store which accepts records from other Nodes applies it to every new record as
it arrives, and accepts the record only if the issuer holds the Block its ID lies in; otherwise a Node could flood the
store with IDs which collide with records that exist or that another Node will issue. Section 10 states the rule for
bruce-db.

### 9.3. What validation does not prove

Validation shows which Holder could have issued an ID, not that the Holder did, nor that a given object belongs with
it. Anyone can copy an ID. Where that matters, the object carries a checksum or an authenticator alongside its ID.

## 10. Use in bruce-db

bruce-db identifies every Entity, among them Domains, Principals, Security Contexts, Nodes and Objects, by a Bruce ID
in place of the hash it used before. Each bruce-db Node holds a Block and issues IDs from it as Section 8 describes; a
Deployment with no Registry of its own uses a private range (Section 6.2). Which Type each kind of Entity uses, and
which Entities are named by Timestamped IDs, for example a meter's reading at a half hour, are stated in the documents
which define those Entities. A Bruce ID carries nothing of what it identifies, so bruce-db keeps whatever checksum or
authenticator a record needs beside the ID, never within it.

A bruce-db Node accepts a record from another Node only if three checks pass: the writer is authenticated; the
record's Security Context allows the writer to write it; and, for a new record, the ID lies in a Block held by the Node
which issued it, found in the receiving Node's copy of the Registry (Section 9.2). The third check is what makes
allocated IDs worth their Registry: a compromised Node can poison only its own Blocks. Because replication relays
records, the third check is made against the issuer, not the sender; how a receiver knows the issuer of a relayed
record is for the documents on authenticity and replication.

## 11. Open decisions

Implementation can proceed on the defaults below. Each is to be confirmed before the first global Allocation, because
Allocations are permanent.

- [ ] **Global Block sizes for the existing Nodes.** Default: one 3-character Block, /15 with 2^113 IDs, for each Node
      under `1`, spaced sparsely.
- [ ] **Binary form.** Adopt the 18-, 26- and 30-byte layout of Section 4.4, or store Canonical text only.
- [ ] **Type registry.** Where Types 3 to 15 are defined. Default: a section of this specification, changed only by pull
      request.
- [ ] **The Exclusion list** (Section 6.3): its contents, who maintains it, and whether Nodes apply it to the IDs they
      issue.
- [ ] **Verification mechanism.** The maintainer sends the one-time code by hand at first; whether and when a GitHub
      Action does it.
- [ ] **Lenient parsing.** Keep parsing strict, with no aliasing of `O`, `I` or `L` to digits, as specified, or
      accept common misreadings from human input.
- [ ] **Which Entities of bruce-db take which Type**, and which use a private range: Section 10 defers this to the
      documents which define them.

## Appendix A. Test vectors

These vectors were produced by a small reference implementation written while the scheme was drafted. An
implementation MUST reproduce them exactly. The Base ID used throughout is, in hexadecimal,
`0x313800000000000000000000000000a8`; its Canonical text starts `1J7`, so it lies in Block `1J7`.

| Case | Input | Canonical | Length |
| --- | --- | --- | --- |
| Type 0 | the Base ID | `01J700000000000000000000058` | 27 |
| Type 1 | s = 1796303885 (2026-12-03T13:18:05Z) | `11J7000000000000000000000588000001NJ2V0D` | 40 |
| Type 2 | the same s, ns = 123456789 | `21J7000000000000000000000588000001NJ2V0D3NQL8N` | 46 |
| Type 1, the epoch | s = 0 | `11J7000000000000000000000588000000000000` | 40 |
| Type 2, before 1970 | s = −1, ns = 500000000 | `21J7000000000000000000000587ZZZZZZZZZZZZFWTS80` | 46 |
| Type 1, year 1 | s = −62135596800 | `11J7000000000000000000000587ZZZZY646W280` | 40 |
| The Null ID | 0 | `000000000000000000000000000` | 27 |
| Private | Prefix `ZMXZ23N2C`, low bit 1 | `0ZMXZ23N2C00000000000000001` | 27 |
| Extended header | Type 16 / Type 1000 | `HH` / `JZ8` | |

The Short forms of some of the same IDs:

| Canonical | Short |
| --- | --- |
| `01J700000000000000000000058` | `1J-700-000-000-000-000-000-000-058` |
| `0ZMXZ23N2C00000000000000001` | `ZM-XZ2-3N2-C00-000-000-000-000-001` |
| `000000000000000000000000123` | `123` |
| `000000000000000000012345678` | `12-345-678` |
| `000000000000000000000000000` | `0` |

Property tests SHOULD check that the Canonical form preserves order: for random IDs, sorting the Canonical strings gives
the same order as sorting by Type, Base ID, seconds and nanoseconds, negative seconds included. They SHOULD also check
that both forms written for a random ID parse back to it, with and without the Short form's hyphens, and that the
parser rejects a non-zero pad bit, a non-minimal header, a nanosecond count of 10^9 or more, and a character outside
the Alphabet.
