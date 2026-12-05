# A worked example: a chat message between two Domains

This document walks one user story through bruce-db and shows the JSON at each step, so that the shapes in
[records.md](records.md) can be seen whole. It is an illustration, not a specification: the field names are a draft for
the Perimeters, Peering and Protection documents to confirm, and every message is shown pretty-printed, although on the
wire and in the store each is in bruce-db's canonical form, one line with no whitespace and its members in a fixed
order. Terms in capitals are defined in the [glossary](glossary.md).

## 1. The story

Alice and Bob use a chat application, each in a Domain of their own. Alice's Domain, AA, holds a /115 Block, the IDs
`Z-J70-000-000` to `Z-J70-000-ZZZ`, from which its single Trusted Node issues. It lies in the Test Block of
[bruce-id.md](bruce-id.md) Section 6.3, as every ID in this example does except Bob's; a real AA would hold a Global
Block allocated through the Registry. Type 0 IDs are written in their Short form, for reading, except in the storage
keys `hashKey` and `sortKey` and in URLs, where the Canonical form a store or a path keeps is shown (bruce-id.md Section
3.3). Bob's Domain, BB, never asked for an Allocation and uses the private range `ZMXZ23N2C`, chosen by its 40 random
bits. The chat between them is a Sequence in a Security Context of Alice's Domain, of which Bob's Principal is a member
with Read and Write. The two Domains have a Peering covering that Security Context, under Shared Secret security,
carried as two Shards through two cloud relays run by different providers. Alice's Domain requires a compliance check on
everything written into shared Security Contexts.

| Who or what | ID |
| --- | --- |
| Domain AA, Alice's | `Z-J70-000-000` |
| Alice, a user Principal and AA's founding Owner | `Z-J70-000-001` |
| AA's Trusted Node, a system Principal | `Z-J70-000-002` |
| Alice's phone, the system Principal which acts for her | `Z-J70-000-004` |
| AA's compliance function, a system Principal | `Z-J70-000-005` |
| The chat's Security Context | `Z-J70-000-006` |
| The chat's Sequence | `Z-J70-000-007` |
| Alice's current signing Key | `Z-J70-000-008` |
| The Security Context's current encryption Key | `Z-J70-000-00C` |
| AA's Peering record for BB | `Z-J70-000-009` |
| The chat application's message schema | `Z-J70-000-00B` |
| Domain BB, Bob's | `ZM-XZ2-3N2-C00-000-000-000-000-001` |
| Bob, a user Principal | `ZM-XZ2-3N2-C00-000-000-000-000-002` |
| BB's Trusted Node | `ZM-XZ2-3N2-C00-000-000-000-000-003` |
| BB's Peering record for AA | `ZM-XZ2-3N2-C00-000-000-000-000-004` |
| BB's oversight Security Context | `ZM-XZ2-3N2-C00-000-000-000-000-005` |

Alice types "Hi Bob, are you free at 3?" on her phone.

## 2. The Client composes and submits

The application on Alice's phone composes the submission. The Security Context is an encrypted one under Public Key
security, so the application writes the message as canonical JSON, encrypts it under the Security Context's current
Key, and signs the whole submission with Alice's Key. The cipher, the signature scheme and the hash are those of
the Security Context's CipherSuite, so no record names an algorithm. It names the submission by its Content Hash, a Hash
ID of the Type the CipherSuite names, here Type 4, the SHA-256 digest of the `submission` member in canonical form, and
sends it to AA's Trusted Node. There is no Absolute ID yet.

```json
{
  "message": "submit",
  "contentHash": "40ZWW5FKFJ3W2GNHP0JAHFR2RAGPQ7F097XQGQK4FP6LFNLX6DVS6",
  "submission": {
    "sequence": "Z-J70-000-007",
    "securityContext": "Z-J70-000-006",
    "author": "Z-J70-000-001",
    "actor": "Z-J70-000-004",
    "predecessors": [],
    "versionTime": "2026-12-04T09:15:30Z",
    "payload": {
      "key": "Z-J70-000-00C",
      "nonce": "q3Zt0b4Qm1k7xY2P",
      "ciphertext": "0bD5…base64 of the encrypted canonical message…"
    },
    "signature": {
      "key": "Z-J70-000-008",
      "value": "Lk3f…base64, over the canonical submission without this member…"
    }
  }
}
```

Had the Security Context been a clear one, the payload would have been the message itself, which the application
had already put in canonical form:

```json
"payload": { "schema": "Z-J70-000-00B", "text": "Hi Bob, are you free at 3?" }
```

The submission carries no Object ID because a chat message is a made Object and this is its first Version; the Trusted
Node will assign one. A reply or an edit would carry the Object ID it belongs to and the Absolute ID it was made from as
its Predecessor.

## 3. The Trusted Node checks and refers

AA's Trusted Node checks that the submission is canonical, that the phone holds a Delegation from Alice, that Alice has
Write in the Security Context, and that the signature verifies against Alice's current Key. The Domain requires a
compliance check for this Security Context, so the Node passes the submission to the compliance function, a Principal
with Read in the Security Context through an Edge from AA's oversight Security Context:

```json
{
  "message": "review",
  "contentHash": "40ZWW5FKFJ3W2GNHP0JAHFR2RAGPQ7F097XQGQK4FP6LFNLX6DVS6",
  "domain": "Z-J70-000-000",
  "securityContext": "Z-J70-000-006",
  "submission": { "…": "as submitted" }
}
```

The compliance function recovers the Key from its own Membership, decrypts the payload, reads it and answers:

```json
{
  "message": "decision",
  "contentHash": "40ZWW5FKFJ3W2GNHP0JAHFR2RAGPQ7F097XQGQK4FP6LFNLX6DVS6",
  "reviewer": "Z-J70-000-005",
  "decision": "accept"
}
```

Had it refused, the decision would have been `"reject"` with a `"reason"`, and the Trusted Node would have answered the
phone with the same reason and written nothing:

```json
{ "message": "rejected", "contentHash": "40ZWW5FK…", "reason": "Contains a card number" }
```

## 4. The Trusted Node admits and answers

The Node allocates an Absolute ID, a Type 1 ID whose Base ID is the Node's own, `…002`, and whose Suffix is the
next the Node has not used, makes it the Object ID too since this is a made Object's first Version, notarises the record
and stores it. Its answer to the phone names the submission by its Content Hash and gives back the identifiers and the
Notarisation:

```json
{
  "message": "accepted",
  "contentHash": "40ZWW5FKFJ3W2GNHP0JAHFR2RAGPQ7F097XQGQK4FP6LFNLX6DVS6",
  "absoluteId": "10000000000000000ZJ7000000200000000000000000000000CR7",
  "objectId": "10000000000000000ZJ7000000200000000000000000000000CR7",
  "notarisation": {
    "notary": "Z-J70-000-002",
    "domain": "Z-J70-000-000",
    "time": "2026-12-04T09:15:31.204Z",
    "admitted": {
      "kind": "write",
      "author": "Z-J70-000-001",
      "compliance": "accept",
      "reviewer": "Z-J70-000-005"
    },
    "assigned": {
      "absoluteId": "10000000000000000ZJ7000000200000000000000000000000CR7",
      "objectId": "10000000000000000ZJ7000000200000000000000000000000CR7"
    },
    "signature": {
      "key": "Z-J70-000-00F",
      "value": "9hR2…over the value and this entry…"
    }
  }
}
```

The record as stored in AA. The value is the submission plus the assigned identifiers, and never changes; the metadata
is the store's, and grows:

```json
{
  "hashKey": "00000000000000000ZJ70000000/data/00000000000000000ZJ70000007",
  "sortKey": "2026-12-04T09:15:30Z/10000000000000000ZJ7000000200000000000000000000000CR7",
  "value": {
    "absoluteId": "10000000000000000ZJ7000000200000000000000000000000CR7",
    "objectId": "10000000000000000ZJ7000000200000000000000000000000CR7",
    "submission": { "…": "exactly as submitted, signature included" }
  },
  "metadata": {
    "contentHash": "40ZWW5FKFJ3W2GNHP0JAHFR2RAGPQ7F097XQGQK4FP6LFNLX6DVS6",
    "nodeId": "Z-J70-000-00G",
    "notarisations": [
      { "…": "the Notarisation above" }
    ]
  }
}
```

That is the end of the story within Alice's Domain. The phone shows the message as sent.

## 5. The Peering

Both Domains hold a record of the Peering, each in its own Root Security Context, each administered by its own Owner.
AA's says what it sends and under what terms; BB's says what it accepts, and names the oversight Security Context whose
Read Membership in the chat BB required before it would peer. The method is Shared Secret: the two Trusted Nodes hold a
pool of pre-shared key material, exchanged when Alice and Bob met, which the records reference but never contain.

```json
{
  "absoluteId": "Z-J70-000-009",
  "kind": "peering",
  "peer": "ZM-XZ2-3N2-C00-000-000-000-000-001",
  "securityContexts": [ "Z-J70-000-006" ],
  "direction": "both",
  "method": { "kind": "shared-secret", "pool": "Z-J70-000-00H", "mac": "wegman-carter-poly1305" },
  "sharding": { "n": 2, "k": 2, "t": 1, "field": "xor" },
  "routes": [
    { "shard": 1, "relay": "https://relay.provider-one.example/00000000000000000ZJ70000000" },
    { "shard": 2, "relay": "https://relay.provider-two.example/00000000000000000ZJ70000000" }
  ]
}
```

```json
{
  "absoluteId": "ZM-XZ2-3N2-C00-000-000-000-000-004",
  "kind": "peering",
  "peer": "Z-J70-000-000",
  "securityContexts": [ "Z-J70-000-006" ],
  "direction": "both",
  "oversight": { "securityContext": "ZM-XZ2-3N2-C00-000-000-000-000-005", "requires": "Read" },
  "method": { "kind": "shared-secret", "pool": "ZM-XZ2-3N2-C00-000-000-000-000-006", "mac": "wegman-carter-poly1305" },
  "sharding": { "n": 2, "k": 2, "t": 1, "field": "xor" },
  "routes": [
    { "shard": 1, "relay": "https://relay.provider-one.example/00000000000000000ZJ70000000" },
    { "shard": 2, "relay": "https://relay.provider-two.example/00000000000000000ZJ70000000" }
  ]
}
```

The Security Contexts named are the roots of what is exchanged: every Security Context reachable from the chat along
Edges is covered too, as it stands from time to time.

## 6. The record leaves Alice's Domain

The relays are Replicas with Replicate and nothing else: each receives one Shard of every record in the Peering's Lane
and serves it by cursor to whoever authenticates under the Peering. AA's Trusted Node splits the stored record, value
and metadata together, into two Shards with fresh randomness, so that either relay alone holds nothing but noise, and
tags each Shard with a Wegman-Carter code from the pool. Shard 1, as written to the first relay:

```json
{
  "message": "shard",
  "peering": "Z-J70-000-009",
  "sequence": 1042,
  "absoluteId": "10000000000000000ZJ7000000200000000000000000000000CR7",
  "index": 1,
  "n": 2,
  "k": 2,
  "t": 1,
  "length": 1418,
  "data": "Xc81…base64, 1418 bytes of the record XORed with fresh randomness…",
  "tag": { "poolOffset": 204800, "value": "Ue7k…base64, 16 bytes…" }
}
```

Shard 2 is the same envelope with `"index": 2` and the randomness itself as its data, tagged from the next pool offset.
The record is encrypted under the Security Context's cipher as well, since it was encrypted at rest in AA, so the relays
see Shards of ciphertext; the Shards would have protected a clear record just as completely.

## 7. Bob's Domain pulls, checks and notarises

BB's Trusted Node pulls each relay from its Cursor for the Peering's Lane:

```json
{ "message": "changes", "peering": "ZM-XZ2-3N2-C00-000-000-000-000-004", "after": 1041, "limit": 100 }
```

Each relay answers with the Shards after that sequence number. Once BB's Node holds both Shards of 1042 it verifies each
tag against the pool, reconstructs the record, and checks: that the Peering covers the record's Security Context; that
BB's oversight Security Context holds Read there; that the record is canonical; that the Base ID of the Absolute ID lies
in a Block held by the Node which AA's Notarisation says issued it, AA's Block; and that the Author is a member of the
Security Context with Write, as the copy of the Security Context's Memberships BB has received under the same Peering
says. It then appends its own Notarisation. Under Shared Secret the tag which authenticated the hop has done its work
and is not kept; the Notarisation is a statement, trusted within BB as all of BB's records are.

The record as stored in BB. The hash key still names AA, the Domain of origin, so BB's Nodes tell their own records from
copies of Alice's at a glance:

```json
{
  "hashKey": "00000000000000000ZJ70000000/data/00000000000000000ZJ70000007",
  "sortKey": "2026-12-04T09:15:30Z/10000000000000000ZJ7000000200000000000000000000000CR7",
  "value": { "…": "identical to the value stored in AA" },
  "metadata": {
    "contentHash": "40ZWW5FKFJ3W2GNHP0JAHFR2RAGPQ7F097XQGQK4FP6LFNLX6DVS6",
    "nodeId": "ZM-XZ2-3N2-C00-000-000-000-000-007",
    "notarisations": [
      { "…": "AA's Notarisation, unchanged" },
      {
        "notary": "ZM-XZ2-3N2-C00-000-000-000-000-003",
        "domain": "ZM-XZ2-3N2-C00-000-000-000-000-001",
        "time": "2026-12-04T09:15:40.017Z",
        "admitted": {
          "kind": "transfer",
          "peering": "ZM-XZ2-3N2-C00-000-000-000-000-004",
          "from": "Z-J70-000-000",
          "routes": [ 1, 2 ]
        },
        "signature": null
      }
    ]
  }
}
```

Bob's application, a Client of BB's Trusted Node, is served the record as a Read member of the Security Context,
recovers the Key from Bob's Membership, decrypts the payload, and shows "Hi Bob, are you free at 3?". Bob's reply is the
same story with the Domains exchanged: his Client submits to BB's Trusted Node, which allocates an Absolute ID under its
own private Base ID, notarises, and writes Shards to the relays; AA's Node pulls, checks and notarises again, and
Alice's phone is served the reply.

## 8. What the example leaves open

- **Direct pull.** With a single route and no Sharding, BB's Node could pull from AA's Node directly, with only the
  Wegman-Carter tag on each record; the Peering's `routes` would name AA's endpoint. Two individuals sharing a chat
  would prefer it. How two Domains behind home routers find and reach each other is a topic of its own for the Peering
  document.
- **Field names and envelopes** are a draft, to be fixed by the Perimeters, Peering and Protection documents, as is
  the canonical form itself (records.md Section 11).
- **The compliance exchange**: whether the compliance function is called synchronously, as shown, or follows a
  Sequence of pending submissions as a decider does an Owned Sequence.
