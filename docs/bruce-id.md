# Bruce IDs

## 1. Introduction

### 1.1. Purpose and scope

A Bruce ID is an identifier allocated from a hierarchical address space modelled on IPv6. A Base ID is 130 bits, written
as 26 characters of 5 bits. A Suffix of 130 further bits gives the holder of a Base ID an address space of its own below
it. An optional timestamp identifies an entity at a moment, for time series data. IDs are written in a base-32 alphabet
of the digits and the capital letters other than `E`, `I`, `O` and `U`, so that they are readable and hard to confuse
when spoken, with no upper and lower case, no `I` and `1` and no `O` and `0`, sort correctly as plain text, spell few
words, and are legal in a file name, a URL and a DNS label without escaping. A shorter Base64 form, which sorts too but
is case-sensitive, is defined for transport and for stores where case is safe. Hash IDs, Types 4 to 7, hold
a cryptographic digest in place of a Base ID, to name content by what it is.

This document specifies the alphabet, the text forms and how they are parsed, the structure of an ID, timestamps, the
address space, the registry through which blocks of the space are allocated, how a node issues IDs, and how an ID is
validated. It does not specify what an ID identifies: that is for the documents which define the things identified,
see Section 10.

### 1.2. Conventions

The key words MUST, MUST NOT, REQUIRED, SHALL, SHOULD, SHOULD NOT, RECOMMENDED, MAY and OPTIONAL are to be interpreted
as described in RFC 2119 and RFC 8174 when, and only when, they appear in capitals.

A word with a capital letter is a term defined in the Terminology section and is used only in that sense. A
paragraph marked _recommended_ describes a choice which an implementer MAY change; everything else is normative.

### 1.3. Why identifiers are allocated

bruce-db initially identified every record by the SHA-256 hash of a JSON object describing it. As part of an effort to
mitigate the effect of AI fuelled advances which invalidate the computational assumptions underpinning cryptographic
algorithms, these IDs have been replaced with an allocated scheme. This avoids the possibility that a future discovery
renders hash values reversible.

bruce-id uses IPv6 is a model. It offers hierarchical delegation of prefixes and private ranges with random prefixes
(RFC 4193). A Base ID keeps these ideas at a size of 130 bits, 26 characters of 5 bits, so that each prefix is a
whole number of characters.

A timestamped ID puts the Base ID first, so that one entity's records sort together in
time order. This suits a time series from a sensor, and a store such as DynamoDB in which the Base ID is the
partition key and the time the sort key. UUIDv7 puts the time first because it serves a different purpose, new rows

A block, once allocated, is never reclaimed or reused.

An allocated ID says nothing about the content of what it identifies. Where an object must be shown to belong with
its ID, a checksum or an authenticator is kept alongside it; that is outside this specification.

## 2. Terminology

- **Bruce ID**, or **ID**: any identifier of this specification.
- **Base ID**: the 130-bit value which identifies an entity, written as 26 characters, without a timestamp.
- **Type**: the kind of an ID, which determines which fields it has. The initial Types are 0 to 8 (Section 4.2).
- **Type header**: the first one or more characters of an ID, which encode its Type.
- **Field**: one fixed-width part of an ID: the Base ID, the Suffix, the seconds, the nanoseconds, a digest, or the
  second Base ID of a Compound ID.
- **Suffix**: a second 130-bit Field, following the Base ID in a Type 1 ID, which the holder of the Base ID allocates.
- **Compound ID**: a Type 8 ID, two Base IDs, naming a thing which is identified by the pair, such as a membership by
  the group and the member (Section 4.2).
- **Alphabet**: the 32 characters in which an ID is written (Section 3.1).
- **Canonical form**: the fixed-width text of an ID in the Alphabet, from which the Short form is defined (Section
  3.2).
- **Base64 form**: the shorter fixed-width text of an ID, 6 bits to a character, which sorts too but is
  case-sensitive (Section 3.2).
- **Short form**: a Type 0 ID's Canonical form with its leading zeros removed and a hyphen before every third
  character from the right.
- **Class**: of a Base ID, the number of characters in its Short form, its leading zeros removed: a Class _N_ ID has
  _N_ significant characters, from Class 0, the Null ID alone, to Class 26. Classes 1 to 9 are reserved for personal
  IDs, assigned by this specification, and the Class 10 range `1-XXX-XXX-XXX` for its own entities (Section 6.3).
- **Personal ID**: an ID of Class 1 to 9, reserved for a number for every person, written only with the 28 characters
  which spell no word, the alphabet without `A`, `0`, `1` and `3` (Section 6.3).
- **Write**: to produce the text of an ID in one of its forms. **Parse**: to read text in any form back to the ID.
- **Prefix**: the first _k_ characters of a Base ID in canonical form, which are exactly its top 5*k* bits.
- **Block**: the set of Base IDs which share a Prefix; its size is written /5*k* for _k_ characters (Section 6.1).
- **Global ID**: a Base ID in the part of the address space allocated through the Registry.
- **Private ID**: a Base ID in the part of the address space which a Deployment assigns to itself.
- **Null ID**: the Base ID of all zero bits, meaning "no ID"; never issued.
- **Test Block**: the Class 10 range `Z-000-000-000` to `Z-ZZZ-ZZZ-ZZZ`, for documentation, tests and examples, never
  valid in production (Section 6.3).
- **Registry**: the bruce-db Domain which records which Blocks are allocated to which Holders, first kept in a GitHub
  repository.
- **Holder**: whoever holds a Block: the Owners of the Domain at the Block's first ID, reached by the Registry through
  the contact address recorded for the Block.
- **Allocation**: an entry in the Registry granting a Block to a Holder, permanently.
- **Sub-allocation**: an Allocation of a Block within a Block its Holder holds, to another Holder.
- **Reservation**: the larger Block held around an Allocation for the same Holder, within which the Block may widen.
- **Deployment**: an installation which assigns itself a private range of the address space.
- **Node**: an actor which issues IDs from Blocks it holds.
- **Timestamped ID**: an ID of Type 2 or 3, identifying its Base ID's entity at an instant.

## 3. Text forms

### 3.1. The alphabet

The Alphabet has 32 characters: the ten digits and the 22 capital letters other than `E`, `I`, `O` and `U`. In order of
value they are:

```
0123456789ABCDFGHJKLMNPQRSTVWXYZ
```

| Values   | Characters        |
| -------- | ----------------- |
| 0 to 9   | `0` to `9`        |
| 10 to 15 | `A B C D F G`     |
| 16 to 23 | `H J K L M N P Q` |
| 24 to 31 | `R S T V W X Y Z` |

The characters are in ASCII order, so that a character's value increases with its code, and IDs of one length sort as
text exactly as their values sort. `I` and `O` are left out because they are confused with `1` and `0`, and `E` and `U`
so that an ID spells few words; `A` is kept so that the Alphabet is letters and digits only, legal everywhere without a
substitute. Section 6.3 says how the words which `A` and the digits still allow are kept out of the IDs people read.

### 3.2. The forms

An ID is a value: a Type and its Fields (Section 4). It is written as text in one of three forms, and a parser
(Section 3.4) reads any of them back to the same value.

- The **Canonical form** is fixed-width: every character of every Field is written, leading zeros included, there are
  no hyphens or spaces, and letters are upper case. The Short form is defined from it, and it is the form for any
  place where case may be lost (Section 3.3).
- The **Short form** exists for a Type 0 ID only: the Canonical form with every leading `0` removed, the Type header
  among them, since it is itself a `0`, and a hyphen before every third remaining character counted from the right:
  `1-234`, `123-456`, `12-345-678-9BC`. At least one character remains, so the Short form of the Null ID is `0`. An
  ID of any other Type has no Short form and never begins with `0`, so a string of fewer than 27 characters is always a
  Short form.
  An ID with its leading zeros removed MUST be written with its hyphens; the parser accepts it without them, but no
  implementation writes it so. The Short form is for people: logs, user interfaces, documentation and debugging.
- The **Base64 form** is fixed-width like the Canonical form, but written 6 bits to a character in the 64 characters of
  the URL-safe Base64 alphabet of RFC 4648, Section 5, taken in ASCII order rather than RFC 4648's, so that this form
  sorts as the values do (Section 3.3), with no `=` padding, and with a Type header of its own (Section 4.1) which
  always begins with `E`, `I`, `O` or `U`. Those four letters are left out of the Alphabet in either case, so no string
  in the Canonical or Short form begins with one, and the first character alone says which form a string is in. The
  order is the one Firebase gave its push IDs: a general Base64 routine reads this form only when given this alphabet,
  and the standard alphabet's `+` and `/` are not accepted. The Base64 form is about a sixth shorter than the Canonical
  form, for URLs, JSON and other transport, and for a store in which case is safe.

The Base64 alphabet, in order of value, is `-`, the digits, the capital letters, `_` and the small letters:

```
-0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ_abcdefghijklmnopqrstuvwxyz
```

Zero is `-`, so an ID with few significant bits is written mostly in hyphens: the Null ID is `E` and 22 hyphens.

| Canonical                     | Short                                |
| ----------------------------- | ------------------------------------ |
| `000000000000000000000000123` | `123`                                |
| `000000000000000000123456789` | `123-456-789`                        |
| `00000000000000000ZJ70000058` | `Z-J70-000-058`                      |
| `0ZMXZ23N2C00000000000000001` | `ZM-XZ2-3N2-C00-000-000-000-000-001` |

### 3.3. Sorting and storage

The Canonical, Base64 and binary forms all sort. Each is fixed-width within a Type, its characters or bytes are in order
of value and its Fields are written most significant first, so that IDs of one Type sort, character by character,
exactly as their values do, and the three forms give the same order. The Type header sorts in Type order in each, so a
set of mixed Types sorts by Type first. The Short form does not sort: its leading zeros are removed, so it is
variable-width, and as text `1-000` comes before `123`. It is for people (Section 3.2), and it is never stored, compared
or sorted. Nor is it short for an ordinary ID: a Base ID with no leading zeros is 27 characters in the Canonical form
and 34 in the Short form with its hyphens.

An ID MAY be persisted in any of the fixed-width forms: Canonical, Base64 (Section 3.2) or binary (Section 4.4). Within
one context, a store, a table, a file or an index, every ID SHOULD be held in the same form, so that the context sorts
and one ID is never held under two spellings; an ID which arrives in another form is converted on the way in. The
Canonical form MUST be used where case may be lost, such as a file name on a case-insensitive file system or a DNS
label, because the Base64 form is case-sensitive and two IDs could become one there.

Sorting as text means by character code, as `memcmp`, the C locale, SQLite's `BINARY` collation and DynamoDB's sort keys
compare. A collation which folds case or follows the rules of a language does not sort the Base64 form. A Block is a
string Prefix of the Canonical form of a Base ID only: its 5-bit Prefix falls neither on the 6-bit characters of the
Base64 form nor, in general, on the bytes of the binary form.

### 3.4. Parsing

A parser reads a string in any form and recovers the ID. It first looks at the first character, before anything else,
because the steps for the Canonical and Short forms would corrupt the Base64 form: Base64 uses `-` as a character, and
its case matters.

If the first character is `E`, `I`, `O` or `U`, in upper case, the string is in the Base64 form:

1. Reject any character outside the Base64 alphabet of Section 3.2, among them `+`, `/` and `=`.
2. Read the Type header (Section 4.1), and reject it if it is not minimal or the Type is unknown.
3. Require exactly the length the Type demands (Section 4.2), and read each Field (Section 4.3), rejecting a non-zero
   pad bit or a nanosecond count of 1,000,000,000 or more.

Otherwise the string is in the Canonical or the Short form:

1. Remove every `-`.
2. Fold to upper case, because a case-insensitive file system or name service may return an ID in lower case.
3. Reject any character outside the Alphabet. `E`, `I`, `O` and `U` are rejected, and `O` is not read as `0` nor `I` as
   `1` in the manner of Crockford's base 32.
4. If fewer than 27 characters remain, pad on the left with `0` to 27 characters: the string was a Short form.
5. Read the Type header (Section 4.1), and reject it if it is not minimal or the Type is unknown.
6. Require exactly the length the Type demands (Section 4.2), and read each Field (Section 4.3), rejecting a non-zero
   pad bit or a nanosecond count of 1,000,000,000 or more.

A lower-case `e`, `i`, `o` or `u` at the start is invalid in every form. Whitespace is not part of any form: a parser
rejects it, and a caller which reads IDs from a file trims it first. Whatever the parser's caller stores or compares,
it writes at once in the one form that context keeps (Section 3.3), so that one ID is never held under two spellings.

### 3.5. Implementations

An implementation MUST provide the parser of Section 3.4 and methods which write the Canonical, Short and Base64 forms
of Section 3.2. Its tests MUST show that every form it writes, for every Type, parses back to the ID it was written
from, and that the Canonical and Base64 forms preserve order (Appendix A).

## 4. Structure

In the Canonical and Base64 forms an ID is a Type header followed by fixed-width Fields. The Type determines which
Fields follow, so that every ID of one Type has one length in each form.

### 4.1. The Type header

A Type is a number from 0 to 2^80 − 1. In the Canonical form, the first character has a value _v_ from 0 to 31:

- If _v_ < 16, the top bit clear, the Type is _v_ and the header is this one character.
- If _v_ ≥ 16, the top bit set, the low four bits give _n_ = _v_ − 16, and the next _n_ + 1 characters, from 1 to 16 of
  them, hold the Type number, most significant first. Types up to 80 bits are therefore possible.

A header MUST be minimal: Types 0 to 15 use the one-character form only, and an extended header uses the fewest
characters which hold the Type, with no leading `0`. A parser MUST reject a header which is not minimal, so that each
ID has exactly one spelling. Type 16 is written `HH` and Type 1000 is written `JZ8`.

In the Base64 form, the first character is one of four letters which are not in the Alphabet, and the characters
after it are digits of the Base64 alphabet (Section 3.2), each a value from 0 to 63, most significant first:

| First character | Characters after it                                                        | Types            |
| --------------- | -------------------------------------------------------------------------- | ---------------- |
| `E`             | none                                                                       | 0                |
| `I`             | one, the Type plus one                                                     | 1 to 62          |
| `O`             | two, the Type                                                              | 63 to 4095       |
| `U`             | one giving _n_, from 2 to 13, then _n_ + 1, from 3 to 14, holding the Type | 4096 to 2^80 − 1 |

After `I` the one character holds the Type plus one, so that `I-` and `I0` are unused and the character is the Canonical
header of the same Type for Types 1 to 13, `1` to `9` and `A` to `D`: Type 1 is `1` in the Canonical form and `I1` in
the Base64 form. Were the character to hold the Type itself, Type 1 would be `I0`, one off its Canonical header, which
invites confusion.

The Base64 header MUST be minimal in the same way: Type 0 is only `E`, never `I0`; `I` is used for Types 1 to 62 only,
`O` for 63 to 4095 only, and `U` with the fewest characters which hold the Type, with no leading `-`. A parser MUST
reject a Type of 2^80 or more, which 14 characters could hold. Type 1 is written `I1`, Type 16 `IG`, Type 1000 `OEc` and
Type 4096 `U10--`. The four letters and the digits after them are in ASCII order, so the header of a higher Type sorts
after that of a lower one.

### 4.2. The initial Types

| Type                             | Header    | Fields after the header       | Canonical | Base64 |
| -------------------------------- | --------- | ----------------------------- | --------- | ------ |
| 0, a Base ID                     | `0`, `E`  | Base ID                       | 27        | 23     |
| 1, a Base ID with a Suffix       | `1`, `I1` | Base ID, Suffix               | 53        | 46     |
| 2, timestamped to the second     | `2`, `I2` | Base ID, seconds              | 40        | 35     |
| 3, timestamped to the nanosecond | `3`, `I3` | Base ID, seconds, nanoseconds | 46        | 40     |
| 4, a SHA-256 digest              | `4`, `I4` | Digest of 256 bits            | 53        | 45     |
| 5, a SHA-512 digest              | `5`, `I5` | Digest of 512 bits            | 104       | 88     |
| 6, a SHA3-256 digest             | `6`, `I6` | Digest of 256 bits            | 53        | 45     |
| 7, a SHA3-512 digest             | `7`, `I7` | Digest of 512 bits            | 104       | 88     |
| 8, a compound of two Base IDs    | `8`, `I8` | first Base ID, second Base ID | 53        | 46     |

The lengths are in characters, the header included.

A Type 1 ID is a Base ID followed by a **Suffix**: 130 further bits which the holder of the Base ID, or of a Block
containing it, allocates as it sees fit, an address space of its own under every Base ID. The Base ID Field of a Type 1
ID is subject to allocation as any Base ID is; the Suffix needs no Allocation beyond it (Section 8). A Type 1 ID is for
the things a holder makes in quantity, such as a database's records, so that its Block is spent only on the things it
names once.

Types 4 to 7 are **Hash IDs**: the digest, of SHA-2 (FIPS 180-4) or SHA-3 (FIPS 202), is the whole of the ID, and there
is no Base ID. Each Type is one function with one output size, so that each has one length; another function or size is
another Type. A Hash ID's uniqueness rests on the function's collision resistance alone, so it is used only to name
content (Section 1.3).

A Type 8 ID is a **Compound ID**: two Base IDs, the first followed by the second, naming a thing which is identified by
the pair of entities and has no identity apart from them, such as a membership by the group and the member, or an
agreement between two parties by the two. Anyone who knows the two entities constructs the same ID without
coordination, as with a timestamped ID, and reads the two back from it, as a hash would not allow. The order of the two
Base IDs is part of the value: the pair (A, B) and the pair (B, A) are different IDs, so a relation and its reverse,
or each party's record of one agreement, have IDs of their own. A Compound ID needs no Allocation beyond that of its two
Base IDs, and a reader checks it by checking them (Section 9). It is a distinct Type rather than a Type 1 whose Suffix
is the second Base ID so that it can never coincide with an ID a holder allocated under the first.

Two IDs of different Types are distinct values, however alike their internal structure may appear. A Type 2 ID and a
Type 3 ID with the same Base ID and seconds, the Type 3 ID having zero nanoseconds, are NOT the same value.

For this reason, any entity issuing timestamped IDs SHOULD issue all IDs in the same Type.

Every Type not in the table, 9 to 15 and every extended Type from 16 up, is reserved. A new Type is added only by a
change to this specification (Section 11).

### 4.3. Field encoding

Each Field is a fixed-width bit string, most significant bit first, written 5 bits to a character in the Canonical form
and 6 bits to a character in the Base64 form. Each Field is written on its own, in the fewest characters which hold
it. Where its bits do not fill those characters, the pad bits are on the left and MUST be zero; a parser MUST reject an
ID in which they are not. A digest is read as a number, its first byte most significant.

| Field                     | Bits | Canonical characters | Pad bits | Base64 characters | Pad bits |
| ------------------------- | ---- | -------------------- | -------- | ----------------- | -------- |
| Base ID                   | 130  | 26                   | 0        | 22                | 2        |
| Suffix                    | 130  | 26                   | 0        | 22                | 2        |
| Seconds, sign bit flipped | 64   | 13                   | 1        | 11                | 2        |
| Nanoseconds               | 30   | 6                    | 0        | 5                 | 0        |
| Digest of 256 bits        | 256  | 52                   | 4        | 43                | 2        |
| Digest of 512 bits        | 512  | 103                  | 3        | 86                | 4        |

The Canonical text of a Base ID is its value written in base 32, so its first _k_ characters are exactly its top 5*k*
bits, and a Block is a plain string Prefix of the Base ID Field. The nanoseconds take 30 bits, the fewest which hold
999,999,999.

### 4.4. Binary form

For binary storage, one byte for each character of the Type header holding its value from 0 to 31, then the Base ID as
17 bytes with the top six bits zero, the Suffix as 17 bytes likewise, the seconds as 8 bytes and the nanoseconds as 4
bytes with the top two bits zero, all most significant byte first: 18, 35, 26 and 30 bytes for Types 0, 1, 2 and 3, and
35 for Type 8, whose second Base ID is written as the first is. A Hash ID is its header byte followed by the digest as
the function gives it: 33 bytes for Types 4 and 6, and 65 for Types 5 and 7. Binary IDs sort in the same order as
canonical text.

## 5. Timestamps

### 5.1. Representation

A timestamp is a signed 64-bit count of seconds since 1970-01-01T00:00:00Z, Unix time in UTC, and for Type 3 an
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
holds 2^(130 − 5*k*) IDs, so that each further character divides the size by 32. A need which grows is met by widening
a Block within the Reservation held around it (Section 7.2), never by a second Block while the first can grow.

A Block's size is written, after IPv6, as a slash and the number of fixed bits, five per character: a Block of one
character is a /5, `1J7` is a /15, the Test Block is a /85, and a single ID is a /130. The notation names a size, not a
Block; a Block itself is named by its Prefix.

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
  status `PRIVATE_NOTICE`. That grants nothing; it lets continuous integration catch the rare clash early.
- **Private IDs stay private.** They are never renumbered into global space. An object which later needs a global
  identity is given a Global ID as well, and the application records the mapping.

Only the Deployment which owns a private Prefix can check its IDs fully. Anyone else can confirm only that an ID is
private.

### 6.3. Classes, and the IDs this specification assigns

The **Class** of a Base ID is the number of characters in its Short form once the leading zeros are removed: a Class _N_
ID has _N_ significant characters and a value from 32^(_N_ − 1) to 32^_N_ − 1. The Null ID alone is Class 0, and a Class
10 ID is written `1-000-000-000` to `Z-ZZZ-ZZZ-ZZZ`. Every ID of Class 25 or less lies in the reserved `0` range of
Section 6.4, since its first Canonical character after the Type header is `0`.

An ID of **Class 1 to 9**, the values 1 to 32^9 − 1, is one people will remember, type and say: nine characters at most,
written `ZZZ-ZZZ-ZZZ`. These IDs are reserved for assignment by this specification, as IANA assigns special-purpose
addresses, and a Node MUST NOT issue one. They are kept for **Personal IDs**, a number for every person, to be assigned
by whatever authorities come to do it under a process this specification does not yet define. The space is sized for
everyone who has ever lived and everyone who will be born in the next hundred years. The Population Reference Bureau
estimates that about 117 billion people (1.17 × 10^11) had been born by 2022; the United Nations' World Population
Prospects 2024 puts the living at 8.2 billion and projects a peak near 10.3 billion in the mid-2080s, with births
running at roughly 130 million a year, so a century adds some 13 billion more: about 130 billion IDs in all, 1.3 ×
10^11. Class 9 holds 32^9, about 3.5 × 10^13, 270 times that, and 28^9, about 1.1 × 10^13, 81 times, once the
28-character rule below is applied. Class 8, 32^8 or 1.1 × 10^12, would hold them eight times over, and Class 7, 32^7 or
3.4 × 10^10, would not hold even those who have already lived. The surplus pays for structure, such as a leading
character for the issuing authority, which leaves each of 28 authorities 28^8 IDs, about 3.8 × 10^11, three times
everyone who has ever lived.

The **Class 10 range `1-000-000-000` to `1-ZZZ-ZZZ-ZZZ`**, the /85 Block whose Prefix is sixteen `0`s then `1`, 2^45
IDs, is assigned to the entities of this specification itself. Its start, `1-000-000-000` to `1-000-00Z-ZZZ`, is kept
for IDs this specification assigns one by one: `1-000-000-000` to `1-000-000-ZZZ` for the Registry Domain's fixed
entities (Section 7.1), the Domain `1-000-000-000`, its first Owner `1-000-000-001` and its Root SC `1-000-000-002`;
`1-000-001-000` to `1-000-001-ZZZ` for the Policies bruce-db publishes ([domains.md](domains.md) Section 5), the first
being `1-000-001-000`; `1-000-002-000` to `1-000-002-ZZZ` for the CipherSuites bruce-db publishes
([protection.md](protection.md) Section 3), Suite 1 being `1-000-002-001`; and `1-000-003-000` to `1-000-00Z-ZZZ` kept
for assignments to come. Everything else the Registry names, its other Security Contexts, its Node, Devices and Keys,
its Bindings, is issued in order from `1-000-010-000` by the Registry's Node, whose sub-Block is `1-000-01X-XXX`, 2^20
IDs, as Section 8 describes, so that the Registry spends no Global Block on itself and its IDs are short. The rest of
the range is unassigned until this specification assigns it.

The **Test Block**, the Class 10 range `Z-000-000-000` to `Z-ZZZ-ZZZ-ZZZ`, the /85 Block whose Prefix is sixteen `0`s
then `Z`, 2^45 IDs, is for documentation, tests and examples, as IPv6 uses `2001:db8::/32`. An ID in it is never valid
in production, so an example can never be mistaken for a real ID, and a test can issue from it freely. Section 6.4 lists
these assignments in order.

Because an ID of Class 9 or less, or of this specification's Class 10 range, is read by people, two rules keep it from
spelling what it should not:

- A Short form is always written with its hyphens (Section 3.2), so that no group of more than three characters is read
  as a word.
- A Personal ID is written only with the 28 characters `2456789BCDFGHJKLMNPQRSTVWXYZ`: the alphabet without its one
  vowel, `A`, and without the three digits read as vowels, `0` as O, `1` as I and `3` as E, so that no group of a
  Personal ID spells a pronounceable word in any language written in the Latin alphabet. The rule is on what the
  authorities issue, not on the form of an ID: a Personal ID with an excluded character is never assigned, and a Node
  checking an ID does not test for it. It costs a quarter of the space, 28^9 of 32^9 IDs, which Section 6.3 shows is
  still 81 times the need.

### 6.4. Layout

The first character of a Base ID, its top 5 bits, says what kind of ID it is, so that any ID is classified without a
lookup. A Hash ID has no Base ID, so it is in no range and no Block, and nothing in this section or Sections 7 and 8
applies to it. This mirrors IPv6, in which `2000::/3` is global and `fd00::/8` is private.

| First character                         | Purpose                                                | Assigned by        |
| --------------------------------------- | ------------------------------------------------------ | ------------------ |
| `0`                                     | Reserved: assigned by Class, see the table below       | This specification |
| `1` to `9`, `A` to `G` (values 1 to 15) | **Global IDs**                                         | The Registry       |
| `H` to `X` (values 16 to 29)            | Unassigned, kept for the future                        | Nobody             |
| `Y` (value 30)                          | Reserved for a future centrally assigned private range | Nobody yet         |
| `Z` (value 31)                          | **Private IDs**, self-assigned                         | Each Deployment    |

Within the `0` range this specification assigns Blocks by Class (Section 6.3), in ascending Class, and within a Class
from the two ends: the lowest Prefix, under `1`, for the things of this specification itself, and the highest, under
`Z`, for documentation and tests. The assignments so far:

| Class     | Short form                         | Block                        | Purpose                                                |
| --------- | ---------------------------------- | ---------------------------- | ------------------------------------------------------ |
| 0         | `0`                                | a single ID                  | The Null ID, a sentinel                                |
| 1 to 9    | `1` to `ZZZ-ZZZ-ZZZ`               | the values 1 to 32^9 − 1     | Reserved: personal IDs, one for every person           |
| 10        | `1-000-000-000` to `1-ZZZ-ZZZ-ZZZ` | /85, sixteen `0`s then `1`   | The entities of this specification, laid out below     |
| 10        | `1-000-000-000` to `1-000-00Z-ZZZ` | /110                         | Assigned one by one by this specification, below       |
| 10        | `1-000-000-000` to `1-000-000-ZZZ` | /115                         | The Registry Domain, its first Owner and its Root SC   |
| 10        | `1-000-001-000` to `1-000-001-ZZZ` | /115                         | The Policies bruce-db publishes                        |
| 10        | `1-000-002-000` to `1-000-002-ZZZ` | /115                         | The CipherSuites bruce-db publishes                    |
| 10        | `1-000-010-000` to `1-000-01Z-ZZZ` | /110                         | The Registry's Node: everything else it names, in order |
| 10        | `Z-000-000-000` to `Z-ZZZ-ZZZ-ZZZ` | /85, sixteen `0`s then `Z`   | The Test Block: documentation and tests                |
| any other |                                    |                              | Reserved and unassigned                                |

The range under `Y` corresponds to IPv6's `fc00::/8`. An ID in an unassigned or reserved range is invalid, except where
the range's purpose allows it: the Null ID as a sentinel, the Test Block in tests, and an ID of Class 9 or less, or of
the Class 10 range under `1`, once this specification has assigned it.

## 7. The Registry

### 7.1. The Registry Domain

The Registry is a bruce-db Domain, founded like any other, which allocates the Global range (Section 6.4). Its own
entities have IDs in the Class 10 range laid out in Section 6.3: the Domain is `1-000-000-000`, its first Owner
`1-000-000-001` and its Root SC `1-000-000-002`, and everything else it names, its other Security Contexts, its Node,
its first Owner's Device and Keys, its Recovery Key and its Bindings, is issued in order from `1-000-010-000`, so that
the Registry spends no Global Block on itself; its Versions and Sequences have Type 1 IDs under its Node's Base ID, as
every Node's do (Section 10). Its
records are the System Entities bruce-db already has, so that a Registry Node can serve them, anyone can replicate them,
and the first way of operating it, a git repository (Section 7.5), is a change of hosting away from a Node of its own.
It has two Security Contexts:

- **The Allocations SC**, in the clear and replicable by anyone, holding the Allocations, the Block to Holder mapping
  which every Node's ownership check (Section 9.2) reads, and the Policies bruce-db publishes.
- **The Contacts SC**, encrypted, readable by the Registry's Owners, holding for each Block the email address through
  which its Holder is reached, and the record of each verification. An address is never written in the clear anywhere in
  the Registry. Trial Registries, made in local files and never published or committed while the founding code is
  written, keep the Contacts SC in the clear; the real Registry MUST NOT be founded until encryption is built, so that
  its Contacts SC is encrypted from its first record.

A Holder has no Principal in the Registry. The Holder of a Block is the Owners of the Domain at the Block's first ID, by
the convention of Section 6.3 and [domains.md](domains.md) Section 2.2, which exists once the Block does, and the
Registry reaches it through the address in the Contacts SC. Its records are:

- **An Allocation** is a Version in the Allocations Sequence, an Owned Sequence whose Owning Principal is the Registry's
  first Owner. A widening (Section 7.2) is a new Version of the same Allocation with the old as its Predecessor, so the
  history of a Block is its Versions. Each Version says who decided it, `issuedBy`, and under which Policy, `policy`.
- **A request** asks for a new Block, a widening, a Sub-allocation, a retirement, a transfer or a change of address,
  made as Section 7.5 describes; it is not a record until it is decided. **A decision** is the Allocation Version
  itself, or a record rejecting the request with the reason, written by the Principal who decided.
- **The CipherSuites** bruce-db publishes, with IDs in `1-000-002-000` to `1-000-002-ZZZ` (protection.md Section 3):
  Suite 1 is `1-000-002-001` and Suite 3 `1-000-002-003`, `1-000-002-002` being kept, and every Security Context names
  its suite by one of these IDs or by a suite published in its own Domain.
- **The Policies** bruce-db publishes for every Domain, with IDs in `1-000-001-000` to `1-000-001-ZZZ` (domains.md
  Section 5). The first, `1-000-001-000`, is Discretion, "at the discretion of the Domain's Owners", and the Registry's
  own Binding of it names its first Owner as the one who decides Allocations, so that `issuedBy` is `1-000-000-001`
  until a process takes over; then the Binding names the process's System Principal, and the Allocation record does not
  change.

An Allocation's payload:

```json
{
  "blockPrefix": "1J700000000000000000000",
  "reservation": "1J700000000000000000",
  "name": "Alice's household",
  "status": "ALLOCATED",
  "allocated": "2026-12-05",
  "issuedBy": "1-000-000-001",
  "policy": "1-000-001-000"
}
```

Type 0 IDs in these documents' examples are written in the Short form, for reading; a store holds one fixed-width form
(Section 3.3).

| Field         | Required   | Meaning                                                                                  |
| ------------- | ---------- | ---------------------------------------------------------------------------------------- |
| `blockPrefix` | yes        | The Canonical characters of the Block, 1 to 26 of them                                   |
| `reservation` | yes        | The Prefix of the Reservation the Block may widen within; equal to `blockPrefix` if none |
| `name`        | no         | A display name for the Block's Holder                                                    |
| `status`      | yes        | `ALLOCATED`, `RESERVED`, `RETIRED` or `PRIVATE_NOTICE`, see below                        |
| `allocated`   | yes        | The date of the Allocation, as `YYYY-MM-DD`                                              |
| `retired`     | if retired | The date it stopped issuing                                                              |
| `issuedBy`    | yes        | The Principal whose decision this Version records                                        |
| `policy`      | yes        | The Policy under which it was decided, one of `1-000-001-000` to `1-000-001-ZZZ`                 |
| `note`        | no         | Free text                                                                                |

A `RESERVED` Block is held for a Holder which is not yet issuing from it; a `RETIRED` Block issues no new IDs; a
`PRIVATE_NOTICE` entry is a Deployment's notice of its private Prefix (Section 6.2), with no Reservation.

A Block's contact is an email address because that is all the Registry needs: a way to reach the Holder, and a way to
prove, when a request is made, that the requester is the Holder. Anyone with an address can hold a Block. An
organisation SHOULD use a role address under its own domain, such as `bruce-id@example.com`, rather than a person's, so
that a Block is not orphaned when a person leaves. The address is not public (Section 7.5); a Holder who wants to be
reachable publishes a contact in its Domain's record, by choice.

### 7.2. Sizes, Reservations and widening

The unit of allocation is a Block placed at the bottom of a larger **Reservation** held for the same Holder, in which
nothing else is ever placed, so that the Block can grow without a second Block: sparse allocation, as the IPv6
registries practise it. The _recommended_ default for a Domain is a /115, three free characters and 32,768 Base IDs,
at the bottom of a /100 Reservation, six free characters; a Holder which shows a larger need is given a larger Block
and Reservation at the start.

A Block is **widened** by shortening its Prefix within its Reservation, a /115 becoming a /110, then a /105, then the
whole /100. Because the Block was placed at the bottom of the Reservation, the Prefix of each wider Block is a Prefix of
the narrower one's, so every ID the Holder has ever issued lies in the one widened Block, the ownership check looks up
one Prefix, and the Registry holds one Allocation whose Versions record the widenings. A Holder asks to widen when half
of its Block is used (Section 8), not when it is full. Only when a Reservation is used up is a Holder given a second
Block, in a Reservation of its own, which is the one case of a Holder with two; Reservations are sized so that it is
rare. Since a Domain spends Base IDs only on the Entities it names once, never on its records
([records.md](records.md) Section 2.1), a /100 Reservation holds 2^30 Entities.

### 7.3. Invariants

The Registry's Trusted Node MUST refuse, and a Replica's CI MUST report, any state in which:

1. A `blockPrefix` uses a character outside the Alphabet or is not 1 to 26 characters long, or a `reservation` is not a
   Prefix of its `blockPrefix` or equal to it.
2. An `ALLOCATED`, `RESERVED` or `RETIRED` Block does not start with `1` to `G`, or a `PRIVATE_NOTICE` entry is not
   exactly 9 characters starting with `Z`. Nothing starts with `0` or `H` to `Y`.
3. Two current Allocations have the same `blockPrefix`, or a Block lies within another Holder's Reservation. Two Blocks
   are either nested or disjoint, so these are the only clashes possible.
4. **Nesting is not delegation.** If one Block's Prefix extends another's, the closest enclosing Block is `ALLOCATED`
   and the inner one was sub-allocated by that Block's Holder; otherwise the nesting is invalid. Nothing is nested under
   a `RESERVED` or `RETIRED` Block.
5. **History is not append-only.** No Version is removed; `blockPrefix` changes only by shortening within the same
   `reservation`; `allocated` never changes; the contact changes only as Section 7.4 allows; and `status` goes only from
   `RESERVED` to `ALLOCATED` or from `ALLOCATED` to `RETIRED`. A retired Block is never reallocated, because the IDs
   issued from it remain valid indefinitely.
6. An `issuedBy` is not a Principal whom the Registry's Binding of the Version's `policy` allows to decide, a `policy`
   is not one of the Registry's Policies, or a record does not parse as its type.

### 7.4. Process

- **Requesting** is a pull request (Section 7.5) which states the change wanted, a new Block, a widening, a
  Sub-allocation, a retirement, a transfer or a change of address, and for a new Block the contact address. The Trusted
  Node checks the invariants, sends a one-time code to the address, the Block's recorded address for an existing Block,
  and requires it back before the request is decided. This specification requires the proof; the mechanism MAY change.
- **Deciding** is the Principal whom the Registry's Binding of the Policy names writing the Allocation Version, or the
  rejection, as `issuedBy`. The checks are automatic; the decision is a person's, which is the supervision the Registry
  keeps while it is small, and MAY pass to a process under a Policy of its own later.
- **The contact** goes in the Contacts SC with the Allocation and changes only by a verified request from the current
  address. Where that address no longer works, an Owner of the Registry MAY change it at their discretion, with a note
  in the Contacts SC. A Block whose Holder cannot be reached is merely dormant: its IDs stay valid, and it is never
  reallocated.
- **Sub-allocation.** A Holder sub-allocates within its own Block by a request in the same way, giving the contact
  address for the new Block, whose Holder is the Domain at its first ID.
- **Consumers** replicate the Allocations SC, pin the version they use, refresh on a schedule, and refresh at once on
  meeting an ID in a Global range they do not know (Section 9.2). A Node which applies the ownership check holds its own
  copy, obtained with its configuration, so that the check needs no network.
- **Existing Nodes.** Each Node of the existing system is given a Block now, under Section 7.2's default. These
  Allocations are permanent.

### 7.5. Publication: a git repository first

The Registry Domain's first store is a GitHub repository holding the Domain's file store, JSON lines, a file per
Sequence, committed. A request is a pull request adding the Allocation Version, or the Contacts SC record, it asks for.
A GitHub Action is the Trusted Node's compliance function: it checks the records' form and the invariants of Section
7.3, and sends and checks the one-time code. The deciding Principal merging the pull request is the decision and the
admission; `main` is protected, with the check and a review required and no force-pushes. Everyone else pulls the
repository, by clone or by its raw file URLs, which is a Replicate-only copy with no authority: exactly what the
ownership check needs. A flat `registry/allocations.json`, generated from the Allocations SC on each merge, is kept for
tools which want one file.

Two consequences of git's permanent history: the Contacts SC is encrypted from the first commit, since an address once
committed in the clear can never be withdrawn; and the Registry's Owners keep a Replica outside GitHub from the start,
if only a clone on an Owner's machine, so that the Registry does not depend on one operator.

When the Registry outgrows a repository, a Registry Node serves the same Sequences from the same records, git becomes
one Replica among others or is dropped, and nothing any Node has stored about an Allocation changes. Because a Block is
a plain string Prefix, the Allocations would also map onto a DNS reverse tree should wider distribution ever be wanted;
nothing is published that way now.

## 8. Issuing IDs

A Node issues Base IDs only from Blocks it holds, and MUST never issue the same Base ID twice, including after a crash
or a restore from backup. Within a Domain, a Node holds a sub-Block of the Domain's Block, recorded in its Node record
([domains.md](domains.md) Section 2.2); a Domain with one Node MAY give it the whole Block.

- **A counter** (_recommended_) for Base IDs. The Node keeps a high-water mark for each Block it issues from, as a
  record in its own Security Context, so that the mark replicates and survives a rebuild of the store. It reserves IDs
  in batches, for example 1,000: it writes the new mark before handing out any ID of the batch, then issues from memory.
  After a crash it starts from the persisted mark, and the unused rest of the batch is skipped.
- **Restore from backup.** A restored mark may be stale. On restore the Node MUST jump the mark forward by a safe
  margin, or ask its Domain for a fresh sub-Block, before issuing again.
- **Random within the Block** is allowed only for a large Block: a Node MAY pick IDs uniformly at random only if the
  Block has at least 100 free bits, a Prefix of 6 characters or fewer. The chance of collision is then negligible
  without any state, at the cost of dense, ordered IDs.
- **Exhaustion.** A Node asks its Domain for more when half of its sub-Block is used, and a Domain asks the Registry to
  widen when half of its Block is used, not when either is full. How a Node asks, and how a Domain tells its peers, is
  domains.md Section 2.2.
- **Type 1 IDs.** The Suffix is issued under a Base ID the Node holds, or one in a Block it holds, and needs no
  Allocation beyond the Base ID's. A bruce-db Node forms it from two numbers its store already persists: the store's
  generation, which changes on a restore from backup, followed by the record's sequence number, so that Suffixes are
  unique under the Node's Base ID without any further mark and sort in write order within a generation.
- **Timestamped IDs** need no Allocation. The issuer applies the uniqueness rule of Section 5.2 to the Base ID it
  stamps. A sensor's Base ID typically comes from the Block of the Node which registered the sensor.
- A Node MUST NOT issue the Null ID, an ID of Class 1 to 9, an ID of the Class 10 range under `1` unless it is the
  Registry's Node,
  an ID in the Test Block outside tests, or an ID from a `RESERVED` or `RETIRED` Block, nor from a Block or sub-Block
  before the record granting it has been admitted to its Domain.

## 9. Validation

Validation answers two questions: is this a well-formed Bruce ID, and which Holder was entitled to issue it? It runs
in two stages, so that the first can be done anywhere with no data.

### 9.1. Stage 1: syntax, without a lookup

1. Parse the string (Section 3.4), which rejects every malformed ID in any form.
2. For a Hash ID, stop: it is well-formed, and only the content it names can show more (Section 9.3). Otherwise
   classify the range by the Base ID's first character and, in the `0` range, its Class: null, test, global, unassigned,
   reserved private or private; for a Compound ID, classify each of its two Base IDs, and reject the ID if either is
   rejected. Reject the unassigned and reserved ranges; reject the Null ID, the Test Block outside
   tests, and an ID of Class 9 or less, or of the Class 10 range under `1`, which this specification has not assigned.
3. Write the form the context keeps (Section 3.3). That is the value to store and compare.

### 9.2. Stage 2: ownership

1. Take the Base ID: the whole of a Type 0 ID, or the Base ID Field of a Type 1, 2 or 3 ID.
2. For a Global ID, find the longest Registry Prefix which is a Prefix of the Base ID. At most 26 set lookups are
   needed, from the full Base ID down to its first character. If there is none, the ID is in global space but was never
   allocated, and is invalid; otherwise return the matching Allocation: Holder, Block, status and the Registry version
   used. An ID from a `RETIRED` Block is valid, having been issued before retirement. A `RESERVED` Block should have
   issued no IDs, which the validator reports.
3. For a Private ID, the Registry says nothing. A Node checks it against the Prefixes its own Domain and its peer
   Domains have declared to it, and reports "private, prefix `ZXXXXXXXX`" for one it does not know.

This stage is not only a diagnostic. A store which accepts records from other Nodes applies it to every new record as
it arrives, and accepts the record only if the issuer holds the Block its ID lies in; otherwise a Node could flood the
store with IDs which collide with records that exist or that another Node will issue. A Node meeting an ID in a range
it does not know, from a Domain it does know, SHOULD hold the record, refresh its copy of the Registry and of that
Domain's declared Blocks, and decide on what it then finds, since a declaration can arrive after the first record
issued under it. Section 10 states the rule for bruce-db.

### 9.3. What validation does not prove

Validation shows which Holder could have issued an ID, not that the Holder did, nor that a given object belongs with
it. Anyone can copy an ID. Where that matters, the object carries a checksum or an authenticator alongside its ID.

A Hash ID has no Holder: anyone can compute one. What shows that content belongs with a Hash ID is the digest itself,
which anyone holding the content recomputes and compares.

## 10. Use in bruce-db

bruce-db identifies every Entity, among them Domains, Principals, Security Contexts, Nodes and Objects, by a Bruce ID
in place of the hash it used before. Each bruce-db Domain holds a Block, Global or Private, and sub-allocates it to its
Nodes, which issue IDs from their sub-Blocks as Section 8 describes. Which Type each kind of Entity uses, and which
Entities are named by Timestamped IDs, for example a meter's reading at a half hour, are stated in the documents which
define those Entities. An Entity is never named by a Hash ID (Section 1.3). An allocated ID carries nothing of what it
identifies, so bruce-db keeps whatever checksum or authenticator a record needs beside the ID, never within it. A thing
which is identified by two Entities, such as a Membership by its Security Context and its member, is named by the
Compound ID of the two (records.md Section 2.2), so that every Node constructs the same name for it.

| Entity | Type | Issued by |
| --- | --- | --- |
| A Domain | 0 | the first ID of its Block, at Founding |
| A Principal, user or system | 0 | a Node of its Domain; the founding Owner is the Block's second ID |
| A Security Context | 0 | a Node of its Domain; the Root SC is the Block's third ID |
| A Key, a Device | 0 | a Node of its Domain |
| A Policy, a CipherSuite, a Binding | 0 | the publisher; bruce-db's in Section 6.3's ranges |
| A Version, its Absolute ID | 1 | the admitting Node: its Base ID, and a Suffix of its store's generation and Journal number |
| A Sequence | 1 | its Descriptor's Absolute ID |
| A Blob | 1 | the Absolute ID allocated when it is stored |
| A made Object | 1 | its first Version's Absolute ID |
| An observed Object | 2 or 3 | the observed Entity's Base ID and the time observed |
| A Membership, an Edge, a Delegation, a Node's record, a Peering, a SecurityContextMemberKey | 8 | constructed from its two Entities |
| A Content Hash | 5 | the hash of the bytes it names, Suite 1's and Suite 3's |

A bruce-db Node accepts a record from another Domain only if three checks pass: the writer is authenticated; the
record's Security Context allows the writer to write it; and, for a new record, the Base ID of its Absolute ID lies in
a Block the issuing Domain holds, as that Domain has declared to the receiver and, for a Global Block, as the receiver's
copy of the Registry confirms (Section 9.2). Which Node within the issuing Domain issued it is that Domain's own
affair, checked by its Perimeter and vouched for by its Notarisation. The third check is what makes allocated IDs worth
their Registry: a compromised Domain can poison only its own Blocks. Because replication relays records, the third check
is made against the issuer, not the sender; how a receiver knows the issuer of a relayed record is the Notarisation
chain of records.md Section 4. For content named by a Hash ID, which no Node issues, the third check is instead that
the receiver recomputes the digest of the content and it equals the ID, so that no Node can put content under a name
which is not its own.

## 11. Open decisions

Implementation can proceed on the defaults below. Each is to be confirmed before the first global Allocation, because
Allocations are permanent.

- [x] **Global Blocks for the existing Nodes.** Decided 10 December 2026: Section 7.2's /115 in a /100 Reservation for
      each Domain, under `1`, its Nodes taking sub-Blocks of it.
- [x] **The Registry's own bootstrap.** Decided 10 December 2026: the Registry Domain is `1-000-000-000` and its first
      Owner `1-000-000-001`, the specification's author, who decides Allocations under `1-000-001-000` (Section 7.1);
      its Replica outside GitHub is, at first, a clone on the first Owner's computer; a process takes over deciding
      only when a Binding names it, with no change to any Allocation; the IDs it names are laid out in Section 6.3.
- [x] **Binary form.** Decided 10 December 2026: stores hold IDs as text only, the Canonical form (records.md
      Section 8). The 18-, 35-, 26-, 30-, 33- and 65-byte layouts of Section 4.4 stay specified, to be revisited only
      if a store's records move to a binary format (backends.md Section 11).
- [x] **Type registry.** Decided 10 December 2026: Types 9 to 15 are defined in a section of this specification,
      changed only by pull request.
- [ ] **Verification mechanism.** Deferred: whether the GitHub Action sends the one-time code from the first day, or a
      maintainer does by hand until the Action is trusted.
- [x] **Lenient parsing.** Decided 10 December 2026: parsing is strict everywhere, with no aliasing of `O`, `I` or `L`
      to digits, in human input as in stored IDs.
- [x] **Which Entities of bruce-db take which Type.** Decided 10 December 2026: Section 10's table.
- [ ] **The Contacts SC in trials** is in the clear (Section 7.1); encryption MUST be built before the real Registry is
      founded.

## Appendix A. Test vectors

These vectors were produced by small reference implementations written while the scheme was drafted. An
implementation MUST reproduce them exactly. The Base ID used throughout is, in hexadecimal, `0x3f138000000a8`; its Short
form is `Z-J70-000-058`, so it lies in the Test Block (Section 6.3). The seconds value 1796303885 is
2026-12-03T13:18:05Z.

| Case                | Input                      | Canonical                                               | Length |
| ------------------- | -------------------------- | ------------------------------------------------------- | ------ |
| Type 0              | the Base ID                | `00000000000000000ZJ70000058`                           | 27     |
| Type 1              | Suffix = 1                 | `10000000000000000ZJ7000005800000000000000000000000001` | 53     |
| Type 2              | s = 1796303885             | `20000000000000000ZJ700000588000001NJ2V0D`              | 40     |
| Type 3              | the same s, ns = 123456789 | `30000000000000000ZJ700000588000001NJ2V0D3NQL8N`        | 46     |
| Type 2, the epoch   | s = 0                      | `20000000000000000ZJ700000588000000000000`              | 40     |
| Type 3, before 1970 | s = −1, ns = 500000000     | `30000000000000000ZJ700000587ZZZZZZZZZZZZFWTS80`        | 46     |
| Type 2, year 1      | s = −62135596800           | `20000000000000000ZJ700000587ZZZZY646W280`              | 40     |
| Type 8              | second Base `Z-J70-000-001` | `80000000000000000ZJ700000580000000000000000ZJ70000001` | 53     |
| The Null ID         | 0                          | `000000000000000000000000000`                           | 27     |
| Private             | Prefix `ZMXZ23N2C`, low 1  | `0ZMXZ23N2C00000000000000001`                           | 27     |
| Extended header     | Type 16 / Type 1000        | `HH` / `JZ8`                                            |        |

The Short forms of some of the same IDs:

| Canonical                     | Short                                |
| ----------------------------- | ------------------------------------ |
| `00000000000000000ZJ70000058` | `Z-J70-000-058`                      |
| `0ZMXZ23N2C00000000000000001` | `ZM-XZ2-3N2-C00-000-000-000-000-001` |
| `000000000000000000000000123` | `123`                                |
| `000000000000000000012345678` | `12-345-678`                         |
| `000000000000000000000000000` | `0`                                  |

The Base64 forms of the same IDs:

| Case                | Base64                                           | Length |
| ------------------- | ------------------------------------------------ | ------ |
| Type 0              | `E-------------2wIV---1c`                        | 23     |
| Type 1              | `I1-------------2wIV---1c---------------------0` | 46     |
| Type 2              | `I2-------------2wIV---1c7----0f3LkC`            | 35     |
| Type 3              | `I3-------------2wIV---1c7----0f3LkC6LwoK`       | 40     |
| Type 2, the epoch   | `I2-------------2wIV---1c7----------`            | 35     |
| Type 3, before 1970 | `I3-------------2wIV---1c6zzzzzzzzzzSnLJ-`       | 40     |
| Type 2, year 1      | `I2-------------2wIV---1c6zzzz57QVZ-`            | 35     |
| Type 8              | `I8-------------2wIV---1c-------------2wIV----0` | 46     |
| The Null ID         | `E----------------------`                        | 23     |
| Private             | `EEovwFuXN-------------0`                        | 23     |

The Base64 headers of Types 16, 1000, 4095, 4096 and 2^80 − 1 are `IG`, `OEc`, `Ozz`, `U10--` and
`UC2zzzzzzzzzzzzz`.

Hash IDs of the three bytes `abc`, the test input of FIPS 180-4 and FIPS 202, in the Canonical and then the Base64
form:

```text
Type 4, SHA-256 (digest ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad)
41FLR2TZRY0FGX90M2H6YBPQ248XH0DHT75HQGAFB847ZC7S005DD
I4Ads4fyE-RzeFJ4-r_qi7XDk-q5Y_WSubAFFzq6m-0Lh

Type 5, SHA-512
53FTYDD1KDHQNFPC85SMLBJ084RJ5SQT9T4TKZN21AGFXSKBAQ9SM8CKL4N2FLY1N0VBMG13MGZFQGA59N226S1WX072N6P99YKMS94Z
I52SfnLWZq4uigl0Roai733l3iQuIcadUe79bivaHpMIaX5HaHcbIw5cCfcw7uEyuvp4IJFYO2nc2XePmJy_I9HU

Type 6, SHA3-256
60FMRBPLMZRJ5P825R5SDDG9S1GC5BW46WGMXA9DMDGZ28M8M659K
I62eNMPSEsXLm04kMALjIZAq4MkWiEdpHLoPzsZJGFlJm

Type 7, SHA3-512
72VN318B39BJD2KPKG6S4KVB15Q0JXJ1H9T49XRDJ17NT0K0T9RKW4712VMJKAQLS4D7XJBP8ZJS6H2Q6H5MSX08TPKPB4QR4X7FRMZH
I71rJNJA5_RLX_PInO8APk_i1ENWVbG3xkq7Ipo1FC8lAW2W4iZO9jE85bv4SZUYZo0MC-hBx-YKdLLHy1SDv4Ek
```

The same SHA-256 digest in RFC 4648's order of the URL-safe alphabet is `IELp4Fr-PAc_qQUFA3l2uIiOwA2Gjlhd6nLQQ_2HyABWt`,
and in the standard alphabet `IELp4Fr+PAc/qQUFA3l2uIiOwA2Gjlhd6nLQQ/2HyABWt`. Both are rejected: the first names Type
14, which is reserved, and the second holds `+` and `/`. Neither is read as the Type 4 ID.

Property tests SHOULD check that the Canonical and Base64 forms preserve order: for random IDs, sorting the strings of
either form gives the same order as sorting by Type, Base ID, second Base ID, seconds and nanoseconds, negative seconds
included. They SHOULD also check that every form written for a random ID parse back to it, with and without the Short
form's hyphens, and that the parser rejects a non-zero pad bit, a non-minimal header in either form, a Base64 Type of
2^80 or more, a nanosecond count of 10^9 or more, a character outside the form's alphabet, `+`, `/` and `=` among them,
and a leading lower-case `e`, `i`, `o` or `u`.
