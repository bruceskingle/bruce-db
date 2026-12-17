# A worked example: a chat message between two Domains

This document walks one user story through bruce-db and shows the JSON at each step, so that the shapes of
[record-types.md](record-types.md) can be seen whole and in use. It is an illustration, not a specification. Every
message and record is shown pretty-printed, although on the wire and in the store each is one line of compact JSON,
which is all records.md Section 2.5 asks of a signed text; this example keeps members in the order the schema declares
them. Every member of every object is shown. Only the bytes of a signature, a tag and a Shard's data are abbreviated
with …, since they hold no structure and cannot be real without keys; every Content Hash is real, the Type 5 ID of the
SHA-512 digest of the bytes it names, which a reader can recompute from the text shown. Each message to or from a Client
or a compliance function carries `__typename` first, naming its type in record-types.md Section 7. Terms in capitals are
defined in the [glossary](glossary.md).

## 1. The story

Alice and Bob use a chat application, each in a Domain of their own. Alice's Domain, AA, holds a /115 Block, the IDs
`Z-J70-000-000` to `Z-J70-000-ZZZ`, from which its single Trusted Node issues. It lies in the Test Block of
[bruce-id.md] Section 6.3, as every ID in this example does except Bob's; a real AA would hold a Global Block allocated
through the Registry. Type 0 IDs are written in their Short form, for reading, except in the storage keys `hashKey` and
`sortKey` and in URLs, where the Canonical form a store or a path keeps is shown (bruce-id.md Section 3.3). Bob's
Domain, BB, never asked for an Allocation and uses the private range `ZMXZ23N2C`, chosen by its 40 random bits. The chat
between them is a Sequence in a Security Context of Alice's Domain, of which Bob's Principal is a member with Read and
Write. The Security Context is a clear one, so that the messages can be read here; an encrypted one would differ only in
its payloads, which would be Base64 ciphertext with a key period and a nonce beside them (records.md Section 3.1). The
two Domains have a Peering covering that Security Context, with Shared Secret on its hops, carried as two Shards through
two cloud relays run by different providers. Alice's Domain requires a compliance check on everything written into
shared Security Contexts.

| Who or what | ID |
| --- | --- |
| Domain AA, Alice's | `Z-J70-000-000` |
| Alice, a user Principal and AA's founding Owner | `Z-J70-000-001` |
| AA's Trusted Node, a system Principal | `Z-J70-000-002` |
| AA's Root Security Context | `Z-J70-000-003` |
| Alice's phone, one of her Devices, a Client with no store of its own | `Z-J70-000-004` |
| AA's compliance function, a system Principal | `Z-J70-000-005` |
| The chat's Security Context, a clear one | `Z-J70-000-006` |
| The chat's Sequence | `Z-J70-000-007` |
| The current signing Key on Alice's phone, one of Alice's Keys | `Z-J70-000-008` |
| AA's Peering record for BB, a Compound ID of AA and BB | `80000000000000000ZJ70000000ZMXZ23N2C00000000000000001` |
| The chat application's message schema | `Z-J70-000-00B` |
| The compliance function's signing Key | `Z-J70-000-00D` |
| AA's Trusted Node's signing Key | `Z-J70-000-00F` |
| AA's pool record | `Z-J70-000-00H` |
| AA's oversight Security Context | `Z-J70-000-00M` |
| Domain BB, Bob's | `ZM-XZ2-3N2-C00-000-000-000-000-001` |
| Bob, a user Principal | `ZM-XZ2-3N2-C00-000-000-000-000-002` |
| BB's Trusted Node | `ZM-XZ2-3N2-C00-000-000-000-000-003` |
| BB's Root Security Context | `ZM-XZ2-3N2-C00-000-000-000-000-009` |
| BB's Peering record for AA, a Compound ID of BB and AA | `8ZMXZ23N2C000000000000000010000000000000000ZJ70000000` |
| BB's oversight Security Context | `ZM-XZ2-3N2-C00-000-000-000-000-005` |
| BB's pool record | `ZM-XZ2-3N2-C00-000-000-000-000-006` |
| BB's Trusted Node's signing Key | `ZM-XZ2-3N2-C00-000-000-000-000-008` |

Alice types "Hi Bob, are you free at 3?" on her phone.

## 2. The Client composes and submits

The application on Alice's phone writes the message as the chat application's own JSON, with its schema's ID, and that
text is the payload, carried as a string exactly as written (records.md Section 3.1):

```json
{"schema":"Z-J70-000-00B","text":"Hi Bob, are you free at 3?"}
```

Around it the application composes the submission, a `Submission` (record-types.md Section 3.1), as one line of compact
JSON. Alice is present and typing, so the phone signs the text's bytes with the Key it holds as one of her Devices,
which is Alice's own and never leaves the phone, and names itself as Actor for the audit trail only; no Delegation is
involved (domains.md Section 3.4, protection.md Section 4.5). The signature scheme and the hash are those of the
Security Context's CipherSuite, so no record names an algorithm. The submission text is:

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

The submission carries no Object ID because a chat message is a new Object and this is its first Version; the Trusted
Node will assign one. A reply or an edit would carry the Object ID it belongs to and the Version ID it was made from as
its Predecessor. The application names the submission by its Content Hash, the Type 5 ID of the SHA-512 digest of the
text's 282 bytes: the bytes of the text itself, the value of the `submission` string, never of the escaped form in which
the message below shows it. It sends a `Submit` message to AA's Trusted Node: the text, the signature beside it, and the
hash. This is the first signature envelope: the signed text is the `submission` member, a string, and the signature over
it stands beside it, never inside it. There is no Version ID yet.

```json
{
  "__typename": "Submit",
  "contentHash": "510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD",
  "submission": "{\"sequence\":\"Z-J70-000-007\",\"securityContext\":\"Z-J70-000-006\",\"author\":\"Z-J70-000-001\",\"actor\":\"Z-J70-000-004\",\"predecessors\":[],\"versionTime\":\"2026-12-04T09:15:30Z\",\"contentType\":\"application/json\",\"payload\":\"{\\\"schema\\\":\\\"Z-J70-000-00B\\\",\\\"text\\\":\\\"Hi Bob, are you free at 3?\\\"}\"}",
  "signature": {
    "key": "Z-J70-000-008",
    "value": "Lk3fWq9pZr…"
  }
}
```

## 3. The Trusted Node checks and refers

AA's Trusted Node checks that the submission text parses as a `Submission` and holds no line break, that the Content
Hash it computes from the text's bytes is the one the phone sent, so that both have hashed the same bytes, that Alice
has Write in the Security Context, and that the signature verifies against the text's bytes and Alice's current Key
(perimeters.md Section 4.1). The Domain requires a compliance check for this Security Context, so the Node sends the
compliance function, a Principal with Read in the Security Context through an Edge from AA's oversight Security Context,
a `ReviewRequest`: the submission exactly as submitted, with the Domain and the Security Context named.

```json
{
  "__typename": "ReviewRequest",
  "contentHash": "510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD",
  "domain": "Z-J70-000-000",
  "securityContext": "Z-J70-000-006",
  "submission": "{\"sequence\":\"Z-J70-000-007\",\"securityContext\":\"Z-J70-000-006\",\"author\":\"Z-J70-000-001\",\"actor\":\"Z-J70-000-004\",\"predecessors\":[],\"versionTime\":\"2026-12-04T09:15:30Z\",\"contentType\":\"application/json\",\"payload\":\"{\\\"schema\\\":\\\"Z-J70-000-00B\\\",\\\"text\\\":\\\"Hi Bob, are you free at 3?\\\"}\"}",
  "signature": {
    "key": "Z-J70-000-008",
    "value": "Lk3fWq9pZr…"
  }
}
```

The compliance function reads the payload, decides, and composes a `ReviewStatement` naming the submission by its
Content Hash, itself as reviewer, and its decision. That statement is the second signature envelope: the function signs
its bytes with its own Key, so that the approval is the reviewer's own statement and not the Node's report of it, and
answers with a `Reviewed` carrying its `Review`, the statement text with the signature beside it. The statement text is:

```json
{
  "contentHash": "510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD",
  "reviewer": "Z-J70-000-005",
  "decision": "ACCEPT"
}
```

The `Reviewed` message, carrying the Review:

```json
{
  "__typename": "Reviewed",
  "contentHash": "510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD",
  "review": {
    "statement": "{\"contentHash\":\"510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD\",\"reviewer\":\"Z-J70-000-005\",\"decision\":\"ACCEPT\"}",
    "signature": {
      "key": "Z-J70-000-00D",
      "value": "Tq8wNc2vHd…"
    }
  }
}
```

Had it refused, the statement would have carried `REJECT` and a reason, and the Trusted Node would have answered the
phone with a `Rejected` naming the same Content Hash, and written nothing:

```json
{
  "contentHash": "510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD",
  "reviewer": "Z-J70-000-005",
  "decision": "REJECT",
  "reason": "Contains a card number"
}
```

```json
{
  "__typename": "Rejected",
  "contentHash": "510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD",
  "reason": "Contains a card number"
}
```

## 4. The Trusted Node admits and answers

The Node allocates a Version ID, a Type 1 ID whose Base ID is the Node's own, `Z-J70-000-002`, and whose Index is the
next the Node has not used, and makes it the Object ID too, since this is an Object's first Version. It then
composes its `NotaryStatement`: the identifiers it assigned, the submission's Content Hash, which binds the statement to
the submission's bytes, and what it admitted, a write by Alice carrying the reviewer's `Review` exactly as the reviewer
signed it, text and signature. This is the third signature envelope, and it contains the second: the Review's statement
is a string inside the Notary's statement, so that anyone holding the two Keys can check both from the bytes as carried.
The statement text is:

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

The Node signs the statement's bytes with its own Key, which makes the `Notarisation`, admits the record in one
transaction, and answers the phone with an `Accepted`, naming the submission by its Content Hash and giving back the
identifiers and the Notarisation. The statement is one string, so the Review's statement within it is escaped twice.

```json
{
  "__typename": "Accepted",
  "contentHash": "510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD",
  "absoluteId": "10000000000000000ZJ7000000200000000000000000000000CR7",
  "objectId": "10000000000000000ZJ7000000200000000000000000000000CR7",
  "notarisation": {
    "statement": "{\"notary\":\"Z-J70-000-002\",\"domain\":\"Z-J70-000-000\",\"time\":\"2026-12-04T09:15:31.204Z\",\"absoluteId\":\"10000000000000000ZJ7000000200000000000000000000000CR7\",\"objectId\":\"10000000000000000ZJ7000000200000000000000000000000CR7\",\"contentHash\":\"510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD\",\"admitted\":{\"kind\":\"WRITE\",\"author\":\"Z-J70-000-001\",\"review\":{\"statement\":\"{\\\"contentHash\\\":\\\"510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD\\\",\\\"reviewer\\\":\\\"Z-J70-000-005\\\",\\\"decision\\\":\\\"ACCEPT\\\"}\",\"signature\":{\"key\":\"Z-J70-000-00D\",\"value\":\"Tq8wNc2vHd…\"}}}}",
    "signature": {
      "key": "Z-J70-000-00F",
      "value": "9hR2Km5xBt…"
    }
  }
}
```

The record as stored in AA, a `StoredRecord` (record-types.md Section 3.5). The value is the submission text, Alice's
signature and the assigned identifiers, and never changes; the metadata is the store's, and grows. All three envelopes
are in it: the submission signed by Alice, in the value; the Notary's statement signed by the Node, in the metadata; and
within that statement the reviewer's statement signed by the compliance function.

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

That is the end of the story within Alice's Domain. The phone shows the message as sent.

## 5. The Peering

Both Domains hold a record of the Peering, a `Peering` (record-types.md Section 4.7), each in its own Root Security
Context, each administered by its own Owner. AA's says what it sends and under what terms; BB's says what it accepts,
and names the oversight Security Context whose Read Membership in the chat BB required before it would peer. Every
record is signed by its Author and every Notarisation by its Notary whatever the Peering; this Peering adds Shared
Secret on its hops as well, by naming a pool: the two Trusted Nodes hold that pool of pre-shared key material, exchanged
when Alice and Bob met, which the records reference but never contain (peering.md Section 4). A Peering which named no
pool would tag nothing, and one whose `sharding` were 1, 1 and 1 would send the record whole over a single route; two
individuals who trust the signatures alone would peer so.

AA's record:

```json
{
  "domain": "Z-J70-000-000",
  "peer": "ZM-XZ2-3N2-C00-000-000-000-000-001",
  "securityContexts": [
    "Z-J70-000-006"
  ],
  "direction": "BOTH",
  "pool": "Z-J70-000-00H",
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

BB's record:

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

The Security Contexts named are the roots of what is exchanged: every Security Context reachable from the chat along
Edges is covered too, as it stands from time to time.

## 6. The record leaves Alice's Domain

The relays are Replicas with Replicate and nothing else: each receives one Shard of every record in the Peering's Lane
and serves it by Cursor to whoever authenticates under the Peering. AA's Trusted Node splits the stored record, value
and metadata together, 1701 bytes as one line, into two Shards with fresh randomness, so that either relay alone holds
nothing but noise, composes each Shard's text, signs it with its Key and tags it with a Wegman-Carter code from the
pool. Shard 1's text, a `ShardBody` (record-types.md Section 7):

```json
{
  "peering": "80000000000000000ZJ70000000ZMXZ23N2C00000000000000001",
  "sequence": 1042,
  "absoluteId": "10000000000000000ZJ7000000200000000000000000000000CR7",
  "index": 1,
  "n": 2,
  "k": 2,
  "t": 1,
  "length": 1701,
  "randomness": "INFORMATION_THEORETIC",
  "data": "Xc81Rm3kPq…"
}
```

The `Shard` as written to the first relay, the text as a SignedText with the Node's signature and the hop's tag beside
it:

```json
{
  "shard": "{\"peering\":\"80000000000000000ZJ70000000ZMXZ23N2C00000000000000001\",\"sequence\":1042,\"absoluteId\":\"10000000000000000ZJ7000000200000000000000000000000CR7\",\"index\":1,\"n\":2,\"k\":2,\"t\":1,\"length\":1701,\"randomness\":\"INFORMATION_THEORETIC\",\"data\":\"Xc81Rm3kPq…\"}",
  "signature": {
    "key": "Z-J70-000-00F",
    "value": "Yk4pRw9tCm…"
  },
  "tag": {
    "pool": "Z-J70-000-00H",
    "poolOffset": 204800,
    "value": "Ue7kDw2sLm…"
  }
}
```

Shard 2 is the same with `"index": 2` and the randomness itself as its data, signed, and tagged from the next pool
offset. The record is in the clear in AA, so the Shards are what protects it on the relays; had the Security Context
been an encrypted one the relays would have held Shards of ciphertext, protected twice.

## 7. Bob's Domain pulls, checks and notarises

BB's Trusted Node pulls each relay from its Cursor for the Peering's Lane with a `Changes` message:

```json
{
  "peering": "8ZMXZ23N2C000000000000000010000000000000000ZJ70000000",
  "after": 1041,
  "limit": 100
}
```

Each relay answers with the Shards after that sequence number. Once BB's Node holds both Shards of 1042 it verifies each
Shard's signature against AA's Node's Key and each tag against the pool, reconstructs the record, and checks
(perimeters.md Section 4.2): that the Peering covers the record's Security Context; that BB's oversight Security Context
holds Read there; that AA's Notarisation verifies against AA's Node's Key, as the Dossier BB follows gives it; that the
record's texts parse and hold no line break; that the Base ID of the Version ID lies in a Block held by the Node which
AA's Notarisation says issued it, AA's Block; and that the Author is a member of the Security Context with Write, as the
copy of the Security Context's Memberships BB has received under the same Peering says. It then composes its own
`NotaryStatement`, confirming the identifiers AA assigned and carrying AA's Notary's signature as its `previous`, so
that the chain is by value:

```json
{
  "notary": "ZM-XZ2-3N2-C00-000-000-000-000-003",
  "domain": "ZM-XZ2-3N2-C00-000-000-000-000-001",
  "time": "2026-12-04T09:15:40.017Z",
  "absoluteId": "10000000000000000ZJ7000000200000000000000000000000CR7",
  "objectId": "10000000000000000ZJ7000000200000000000000000000000CR7",
  "contentHash": "510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD",
  "admitted": {
    "kind": "TRANSFER",
    "peering": "8ZMXZ23N2C000000000000000010000000000000000ZJ70000000",
    "from": "Z-J70-000-000",
    "routes": [
      1,
      2
    ]
  },
  "previous": "9hR2Km5xBt…"
}
```

BB's Node signs the statement with its own Key, as every Notary signs; the tag which authenticated the hop has done its
work and is not kept. The record as stored in BB: the value is identical to AA's, byte for byte, the hash key still
names AA, the Domain of origin, so BB's Nodes tell their own records from copies of Alice's at a glance, and the
metadata is BB's own, with both Notarisations.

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
    "nodeId": "ZM-XZ2-3N2-C00-000-000-000-000-003",
    "notarisations": [
      {
        "statement": "{\"notary\":\"Z-J70-000-002\",\"domain\":\"Z-J70-000-000\",\"time\":\"2026-12-04T09:15:31.204Z\",\"absoluteId\":\"10000000000000000ZJ7000000200000000000000000000000CR7\",\"objectId\":\"10000000000000000ZJ7000000200000000000000000000000CR7\",\"contentHash\":\"510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD\",\"admitted\":{\"kind\":\"WRITE\",\"author\":\"Z-J70-000-001\",\"review\":{\"statement\":\"{\\\"contentHash\\\":\\\"510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD\\\",\\\"reviewer\\\":\\\"Z-J70-000-005\\\",\\\"decision\\\":\\\"ACCEPT\\\"}\",\"signature\":{\"key\":\"Z-J70-000-00D\",\"value\":\"Tq8wNc2vHd…\"}}}}",
        "signature": {
          "key": "Z-J70-000-00F",
          "value": "9hR2Km5xBt…"
        }
      },
      {
        "statement": "{\"notary\":\"ZM-XZ2-3N2-C00-000-000-000-000-003\",\"domain\":\"ZM-XZ2-3N2-C00-000-000-000-000-001\",\"time\":\"2026-12-04T09:15:40.017Z\",\"absoluteId\":\"10000000000000000ZJ7000000200000000000000000000000CR7\",\"objectId\":\"10000000000000000ZJ7000000200000000000000000000000CR7\",\"contentHash\":\"510CC0WJLFVN4PHK3YNQJX56YJFB5VYJMKXPNHLC4BWYT79T6Z7D34LXR4BMYXHCSVQJSW09ZRKQJ4ZVZFVFQXKWC377JP6P96J829CD\",\"admitted\":{\"kind\":\"TRANSFER\",\"peering\":\"8ZMXZ23N2C000000000000000010000000000000000ZJ70000000\",\"from\":\"Z-J70-000-000\",\"routes\":[1,2]},\"previous\":\"9hR2Km5xBt…\"}",
        "signature": {
          "key": "ZM-XZ2-3N2-C00-000-000-000-000-008",
          "value": "Vb4nJs7yQe…"
        }
      }
    ]
  }
}
```

Bob's application, a Client of BB's Trusted Node, is served the record as a Read member of the Security Context, parses
the submission text for its payload, and shows "Hi Bob, are you free at 3?". Bob's reply is the same story with the
Domains exchanged: his Client submits to BB's Trusted Node, which allocates a Version ID under its own private Base
ID, notarises, and writes Shards to the relays; AA's Node pulls, checks and notarises again, and Alice's phone is served
the reply.

## 8. What the example leaves open

- **Direct pull.** With a single route and no Sharding, BB's Node could pull from AA's Node directly, with only the
  Wegman-Carter tag on each record; the Peering's `routes` would name AA's endpoint. Two individuals sharing a chat
  would prefer it. How two Domains behind home routers find and reach each other is peering.md Section 12's.
- **The compliance exchange**: whether the compliance function is called synchronously, as shown, or follows a
  Sequence of pending submissions as a decider does an Owned Sequence.

[bruce-id.md]: https://github.com/bruceskingle/bruce-id/blob/main/docs/bruce-id.md
