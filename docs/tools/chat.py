"""Builds docs/example-chat.md from real objects, so that every text an envelope carries is exactly the text shown
pretty-printed.

Run it from anywhere with `python3 docs/tools/chat.py`; it overwrites docs/example-chat.md. Edit the example here, never
in the Markdown, since the next run replaces it. `--json PATH` also writes the example's texts as JSON, for
another generator to reuse."""
import hashlib, json, sys, textwrap
from pathlib import Path

A32 = "0123456789ABCDFGHJKLMNPQRSTVWXYZ"
def enc32(v, n):
    out = []
    for _ in range(n):
        out.append(A32[v & 31]); v >>= 5
    assert v == 0
    return "".join(reversed(out))
def canonical(obj) -> str:
    """A text as a composer writes it: compact JSON, one line, members in the schema's order, as the dicts are built."""
    return json.dumps(obj, separators=(",", ":"), ensure_ascii=False)
def pretty(obj) -> str:
    return json.dumps(obj, indent=2, ensure_ascii=False)

AA = "Z-J70-000-000"; ALICE = "Z-J70-000-001"; AA_NODE = "Z-J70-000-002"; AA_ROOT_SC = "Z-J70-000-003"
PHONE = "Z-J70-000-004"
COMPLIANCE = "Z-J70-000-005"; CHAT_SC = "Z-J70-000-006"; CHAT_SEQ = "Z-J70-000-007"; ALICE_KEY = "Z-J70-000-008"
AA_PEERING = "80000000000000000ZJ70000000ZMXZ23N2C00000000000000001"; SCHEMA = "Z-J70-000-00B"; COMPLIANCE_KEY = "Z-J70-000-00D"; AA_NOTARY_KEY = "Z-J70-000-00F"
AA_POOL = "Z-J70-000-00H"; AA_OVERSIGHT = "Z-J70-000-00M"
BB = "ZM-XZ2-3N2-C00-000-000-000-000-001"; BOB = "ZM-XZ2-3N2-C00-000-000-000-000-002"
BB_NODE = "ZM-XZ2-3N2-C00-000-000-000-000-003"
BB_PEERING = "8ZMXZ23N2C000000000000000010000000000000000ZJ70000000"
BB_OVERSIGHT = "ZM-XZ2-3N2-C00-000-000-000-000-005"; BB_POOL = "ZM-XZ2-3N2-C00-000-000-000-000-006"
BB_NOTARY_KEY = "ZM-XZ2-3N2-C00-000-000-000-000-008"
BB_ROOT_SC = "ZM-XZ2-3N2-C00-000-000-000-000-009"
MSG = "10000000000000000ZJ7000000200000000000000000000000CR7"
AA_CANON = "00000000000000000ZJ70000000"; CHAT_SEQ_CANON = "00000000000000000ZJ70000007"
SORT_KEY = "2026-12-04T09:15:30Z"; SIGNED_AT = "2026-12-04T09:15:30.112Z"

# Byte values which cannot be real without keys are abbreviated with an ellipsis; everything else is complete.
ALICE_SIG = "Lk3fWq9pZr…"; COMPLIANCE_SIG = "Tq8wNc2vHd…"; AA_NOTARY_SIG = "9hR2Km5xBt…"; BB_NOTARY_SIG = "Vb4nJs7yQe…"

payload = canonical({"schema": SCHEMA, "text": "Hi Bob, are you free at 3?"})
submission = {
    "__typename": "Object", "id": MSG, "objectId": MSG, "predecessors": [], "sequence": CHAT_SEQ,
    "securityContext": CHAT_SC, "author": ALICE, "actor": PHONE, "sortKey": SORT_KEY, "signedAt": SIGNED_AT,
    "contentType": "application/json", "payload": payload,
}
submission_text = canonical(submission)
alice_signature = {"key": ALICE_KEY, "value": ALICE_SIG}
submit = {"__typename": "Submit", "id": MSG, "submission": submission_text, "signature": alice_signature}
review_request = {"__typename": "ReviewRequest", "id": MSG, "domain": AA, "securityContext": CHAT_SC,
                  "submission": submission_text, "signature": alice_signature}
review_statement = {"id": MSG, "reviewer": COMPLIANCE, "decision": "ACCEPT"}
review_part = {"statement": canonical(review_statement), "signature": {"key": COMPLIANCE_KEY, "value": COMPLIANCE_SIG}}
review = {"__typename": "Reviewed", "id": MSG, "review": review_part}
rejected_statement = {"id": MSG, "reviewer": COMPLIANCE, "decision": "REJECT", "reason": "Contains a card number"}
rejected = {"__typename": "Rejected", "id": MSG, "reason": "Contains a card number"}
aa_statement = {
    "notary": AA_NODE, "domain": AA, "time": "2026-12-04T09:15:31.204Z", "id": MSG, "objectId": MSG,
    "admitted": {"kind": "WRITE", "author": ALICE, "review": review_part},
}
aa_notarisation = {"statement": canonical(aa_statement), "signature": {"key": AA_NOTARY_KEY, "value": AA_NOTARY_SIG}}
accepted = {"__typename": "Accepted", "id": MSG, "notarisation": aa_notarisation}
value = {"id": MSG, "objectId": MSG, "submission": submission_text, "signature": alice_signature}
stored_aa = {
    "hashKey": f"{AA_CANON}/data/{CHAT_SEQ_CANON}", "sortKey": f"{SORT_KEY}/{MSG}", "value": value,
    "metadata": {"nodeId": AA_NODE, "notarisations": [aa_notarisation]},
}
relays = [{"shard": 1, "url": f"https://relay.provider-one.example/{AA_CANON}"},
          {"shard": 2, "url": f"https://relay.provider-two.example/{AA_CANON}"}]
aa_peering = {"domain": AA, "peer": BB, "securityContexts": [CHAT_SC], "direction": "BOTH",
              "pool": AA_POOL, "sharding": {"n": 2, "k": 2, "t": 1}, "routes": relays, "status": "ACTIVE"}
bb_peering = {"domain": BB, "peer": AA, "securityContexts": [CHAT_SC], "direction": "BOTH",
              "oversight": {"securityContext": BB_OVERSIGHT, "requires": "READ"}, "pool": BB_POOL,
              "sharding": {"n": 2, "k": 2, "t": 1}, "routes": relays, "status": "ACTIVE"}
record_length = len(canonical(stored_aa).encode())
shard_body = {"peering": AA_PEERING, "sequence": 1042, "id": MSG, "index": 1, "n": 2, "k": 2, "t": 1,
              "length": record_length, "randomness": "INFORMATION_THEORETIC", "data": "Xc81Rm3kPq…"}
shard1 = {"shard": canonical(shard_body), "signature": {"key": AA_NOTARY_KEY, "value": "Yk4pRw9tCm…"},
          "tag": {"pool": AA_POOL, "poolOffset": 204800, "value": "Ue7kDw2sLm…"}}
changes = {"peering": BB_PEERING, "after": 1041, "limit": 100}
bb_statement = {
    "notary": BB_NODE, "domain": BB, "time": "2026-12-04T09:15:40.017Z", "id": MSG, "objectId": MSG,
    "admitted": {"kind": "TRANSFER", "peering": BB_PEERING, "from": AA, "routes": [1, 2]},
    "previous": AA_NOTARY_SIG,
}
bb_notarisation = {"statement": canonical(bb_statement), "signature": {"key": BB_NOTARY_KEY, "value": BB_NOTARY_SIG}}
stored_bb = dict(stored_aa); stored_bb["metadata"] = {
    "nodeId": BB_NODE, "notarisations": [aa_notarisation, bb_notarisation]}

def P(text):
    return textwrap.fill(" ".join(text.split()), width=120, break_long_words=False, break_on_hyphens=False)
def J(obj, lang="json"):
    return f"```{lang}\n{pretty(obj) if not isinstance(obj, str) else obj}\n```"

ids = [
    ("Domain AA, Alice's", AA), ("Alice, a user Principal and AA's founding Owner", ALICE),
    ("AA's Trusted Node, a system Principal", AA_NODE), ("AA's Root Security Context", AA_ROOT_SC),
    ("Alice's phone, one of her Devices, a Client with no store of its own", PHONE),
    ("AA's compliance function, a system Principal", COMPLIANCE), ("The chat's Security Context, a clear one", CHAT_SC),
    ("The chat's Sequence", CHAT_SEQ), ("The current signing Key on Alice's phone, one of Alice's Keys", ALICE_KEY), ("AA's Peering record for BB, a Compound ID of AA and BB", AA_PEERING),
    ("The chat application's message schema", SCHEMA), ("The compliance function's signing Key", COMPLIANCE_KEY),
    ("AA's Trusted Node's signing Key", AA_NOTARY_KEY),
    ("AA's pool record", AA_POOL), ("AA's oversight Security Context", AA_OVERSIGHT),
    ("Domain BB, Bob's", BB), ("Bob, a user Principal", BOB), ("BB's Trusted Node", BB_NODE),
    ("BB's Root Security Context", BB_ROOT_SC),
    ("BB's Peering record for AA, a Compound ID of BB and AA", BB_PEERING), ("BB's oversight Security Context", BB_OVERSIGHT), ("BB's pool record", BB_POOL),
    ("BB's Trusted Node's signing Key", BB_NOTARY_KEY),
]
table = "| Who or what | ID |\n| --- | --- |\n" + "\n".join(f"| {w} | `{i}` |" for w, i in ids)

doc = f"""# A worked example: a chat message between two Domains

{P('''This document walks one user story through bruce-db and shows the JSON at each step, so that the shapes of
[record-types.md](record-types.md) can be seen whole and in use. It is an illustration, not a specification. Every
message and record is shown pretty-printed, although on the wire and in the store each is one line of compact JSON,
which is all records.md Section 2.5 asks of a signed text; this example keeps members in the order the schema declares
them. Every member of every object is shown. Only the bytes of a signature, a tag
and a Shard's data are abbreviated with …, since they hold no structure and cannot be real without keys. Each message to or from a Client or a compliance function carries `__typename` first, naming its type in
record-types.md Section 7. Terms in capitals are
defined in the [glossary](glossary.md).''')}

## 1. The story

{P(f'''Alice and Bob use a chat application, each in a Domain of their own. Alice's Domain, AA, holds a /115 Block, the IDs
`Z-J70-000-000` to `Z-J70-000-ZZZ`, from which its single Trusted Node issues. It lies in the Test Block of
[bruce-id.md] Section 6.3, as every ID in this example does except Bob's; a real AA would hold a Global
Block allocated through the Registry. Type 0 IDs are written in their Short form, for reading, except in the storage keys
`hashKey` and `sortKey` and in URLs, where the Canonical form a store or a path keeps is shown (bruce-id.md Section 3.3).
Bob's Domain, BB, never asked for an Allocation and uses the private range `ZMXZ23N2C`, chosen by its 40 random bits.
The chat between them is a Sequence in a Security Context of Alice's Domain, of which Bob's Principal is a Foreign
Member with Read and Write, exported to AA by BB (peering.md Section 7). The Security Context is a clear one, so that the messages can be read here; an encrypted one would
differ only in its payloads, which would be Base64 ciphertext with a key period and a nonce beside them (records.md
Section 3.1). The two Domains have a Peering covering that Security Context, with Shared Secret on its hops, carried as
two Shards through two cloud relays run by different providers. Alice's Domain requires a compliance check on everything
written into shared Security Contexts.''')}

{table}

Alice types "Hi Bob, are you free at 3?" on her phone.

## 2. The Client composes and submits

{P(f'''The application on Alice's phone writes the message as the chat application's own JSON, with its schema's ID, and
that text is the payload, carried as a string exactly as written (records.md Section 3.1):''')}

```json
{payload}
```

{P(f'''The phone keeps no store, so it holds no sub-Block: it asked AA's Trusted Node for an ID before composing
(perimeters.md Section 6.2), and was given a Type 1 ID under the Node's own Base ID, `{AA_NODE}`. Around the payload the
application composes the submission, an `Object` (record-types.md Section 3.1), as one line of compact JSON, its
`__typename` first. Alice is present and typing, so the phone signs the text's bytes with the Key it holds as one of her
Devices, which is Alice's own and never leaves the phone, and names itself as Actor for the audit trail only; no
Delegation is involved (domains.md Section 3.4, protection.md Section 4.5). The signature scheme and the hash are those
of the Security Context's CipherSuite, so no record names an algorithm. The submission text is:''')}

{J(submission)}

{P(f'''This is the message's first Version, so its Object ID is its own ID and it names no Predecessor; a reply would be
an Object of its own, and an edit a later Version naming this one as its Predecessor. The signature is over the text's
{len(submission_text.encode())} bytes: the bytes of the text itself, the value of the `submission` string, never of the
escaped form in which the message below shows it. The phone sends a `Submit` message to AA's Trusted Node, naming the
submission by its ID, with the text and the signature beside it. This is the first signature envelope: the signed text
is the `submission` member, a string, and the signature over it stands beside it, never inside it.''')}

{J(submit)}

## 3. The Trusted Node checks and refers

{P(f'''AA's Trusted Node checks that the submission text parses as an `Object` and holds no line break, that its ID is the one
the Node gave the phone, that Alice has Write in the Security Context, and that the signature verifies against the text's bytes and Alice's current Key
(perimeters.md Section 4.1). The Domain requires a compliance check for this Security Context, so the Node sends the compliance
function, a Principal with Read in the Security Context through an Edge from AA's oversight Security Context, a
`ReviewRequest`: the submission exactly as submitted, with the Domain and the Security Context named.''')}

{J(review_request)}

{P(f'''The compliance function reads the payload, decides, and composes a `ReviewStatement` naming the submission by its
ID, itself as reviewer, and its decision. That statement is the second signature envelope: the function countersigns
it, signing the submission's bytes followed by the statement's, each preceded by its length, so that the approval is the
reviewer's own statement about the exact bytes it read and not the Node's report of it (records.md Section 3.1), and
answers with a `Reviewed` carrying its `Review`, the statement text with the signature beside it. The statement
text is:''')}

{J(review_statement)}

The `Reviewed` message, carrying the Review:

{J(review)}

{P(f'''Had it refused, the statement would have carried `REJECT` and a reason, and the Trusted Node would have answered the
phone with a `Rejected` naming the same ID, and written nothing:''')}

{J(rejected_statement)}

{J(rejected)}

## 4. The Trusted Node admits and answers

{P(f'''The Node then composes its `NotaryStatement`: the identifiers it confirms, the ID and the Object ID, and what it
admitted, a write by Alice carrying the reviewer's `Review` exactly as the reviewer
signed it, text and signature. This is the third signature envelope, and it contains the second: the Review's statement
is a string inside the Notary's statement, so that anyone holding the two Keys can check both from the bytes as carried.
The statement text is:''')}

{J(aa_statement)}

{P(f'''The Node countersigns the submission with the statement, with its own Key, which binds the statement to the
submission's bytes and makes the `Notarisation`, admits the record in one transaction, and answers the phone with an
`Accepted`, naming the submission by its ID and giving back the Notarisation. The statement is one string, so the Review's statement within it is escaped twice.''')}

{J(accepted)}

{P(f'''The record as stored in AA, a `Item` (record-types.md Section 3.5). The value is the submission text, Alice's
signature and the identifiers copied from the submission, and never changes; the metadata is the store's, and grows. All three envelopes
are in it: the submission signed by Alice, in the value; the Notary's statement signed by the Node, in the metadata; and
within that statement the reviewer's statement signed by the compliance function.''')}

{J(stored_aa)}

That is the end of the story within Alice's Domain. The phone shows the message as sent.

## 5. The Peering

{P(f'''Both Domains hold a record of the Peering, a `Peering` (record-types.md Section 4.7), each in its own Root Security
Context, each administered by its own Owner. AA's says what it sends and under what terms; BB's says what it accepts,
and names the oversight Security Context whose Read Membership in the chat BB required before it would peer. Every
record is signed by its Author and every Notarisation by its Notary whatever the Peering; this Peering adds Shared
Secret on its hops as well, by naming a pool: the two Trusted Nodes hold that pool of pre-shared key material, exchanged
when Alice and Bob met, which the records reference but never contain (peering.md Section 4). A Peering which named no
pool would tag nothing, and one whose `sharding` were 1, 1 and 1 would send the record whole over a single route; two
individuals who trust the signatures alone would peer so.''')}

AA's record:

{J(aa_peering)}

BB's record:

{J(bb_peering)}

{P('''The Security Contexts named are the roots of what is exchanged: every Security Context reachable from the chat along
Edges is covered too, as it stands from time to time.''')}

## 6. The record leaves Alice's Domain

{P(f'''Bob reads the chat through his own Domain: a Client talks only to its own Domain's Trusted Nodes (domains.md Rule
7), so BB receives the chat's records by Transfer and serves them to Bob. The relays are Replicas with Replicate and
nothing else: each receives one Shard of every record in the Peering's Lane
and serves it by Cursor to whoever authenticates under the Peering. AA's Trusted Node splits the stored record, value and
metadata together, {record_length} bytes as one line, into two Shards with fresh randomness, so that either relay
alone holds nothing but noise, composes each Shard's text, signs it with its Key and tags it with a Wegman-Carter code
from the pool. Shard 1's text, a `ShardBody` (record-types.md Section 7):''')}

{J(shard_body)}

{P('''The `Shard` as written to the first relay, the text as a SignedText with the Node's signature and the hop's tag beside
it:''')}

{J(shard1)}

{P('''Shard 2 is the same with `"index": 2` and the randomness itself as its data, signed, and tagged from the next pool offset.
The record is in the clear in AA, so the Shards are what protects it on the relays; had the Security Context been an
encrypted one the relays would have held Shards of ciphertext, protected twice.''')}

## 7. Bob's Domain pulls, checks and notarises

BB's Trusted Node pulls each relay from its Cursor for the Peering's Lane with a `Changes` message:

{J(changes)}

{P(f'''Each relay answers with the Shards after that sequence number. Once BB's Node holds both Shards of 1042 it verifies each
Shard's signature against AA's Node's Key and each tag against the pool, reconstructs the record, and checks (perimeters.md Section 4.2): that the Peering covers the
record's Security Context; that BB's oversight Security Context holds Read there; that AA's Notarisation verifies
against AA's Node's Key, as the public records of AA's Trusted Nodes which BB receives under the Peering give it; that the record's texts parse and hold no line break; that
the Base ID of
the record's ID lies in a Block held by the Node which AA's Notarisation says issued it, AA's Block; and that the Author
is a member of the Security Context with Write, as the copy of the Security Context's Memberships BB has received under
the same Peering says. It then composes its own `NotaryStatement`, confirming the identifiers AA assigned and carrying
AA's Notary's signature as its `previous`, so that the chain is by value:''')}

{J(bb_statement)}

{P(f'''BB's Node signs the statement with its own Key, as every Notary signs; the tag which authenticated the hop has done
its work and is not kept. The record as stored in BB: the value is identical to AA's, byte for byte, the hash key still
names AA, the owning Domain, whose SC the chat is in, so BB's Nodes tell their own records from copies of Alice's at a glance, and the metadata
is BB's own, with both Notarisations.''')}

{J(stored_bb)}

{P(f'''Bob's application, a Client of BB's Trusted Node, is served the record as a Read member of the Security Context, parses
the submission text for its payload, and shows "Hi Bob, are you free at 3?". Bob's reply goes the other way through his
own Domain: his Client submits it, with an ID under BB's private Base ID, to BB's Trusted Node, which checks it as far as
BB can, that Bob is exported to AA and holds Write by its copy of the chat's Memberships, notarises it, and sends it to AA
by Transfer; AA's Node admits and notarises it, and the record, AA's, under AA's hash key, returns to BB with AA's
Notarisation, until when BB held it as pending (peering.md Section 7.2).''')}

## 8. What the example leaves open

- **Direct pull.** With a single route and no Sharding, BB's Node could pull from AA's Node directly, with only the
  Wegman-Carter tag on each record; the Peering's `routes` would name AA's endpoint. Two individuals sharing a chat
  would prefer it. How two Domains behind home routers find and reach each other is peering.md Section 12's.
- **The compliance exchange**: whether the compliance function is called synchronously, as shown, or follows a
  Sequence of pending submissions as a decider does an Owned Sequence.
"""
# The specification of Bruce IDs is in the bruce-id repository, linked by reference.
doc = doc.rstrip("\n") + "\n\n[bruce-id.md]: https://github.com/bruceskingle/bruce-id/blob/main/docs/bruce-id.md\n"
(Path(__file__).resolve().parent.parent / "example-chat.md").write_text(doc, encoding="utf-8")
if "--json" in sys.argv:
    with open(sys.argv[sys.argv.index("--json") + 1], "w", encoding="utf-8") as out:
        json.dump({"id": MSG, "submission_text": submission_text,
                   "review_statement": canonical(review_statement), "aa_statement": canonical(aa_statement),
                   "record_length": record_length, "stored_aa": stored_aa, "review": review_part,
                   "aa_notarisation": aa_notarisation, "value": value, "submission": submission},
                  out, ensure_ascii=False, indent=1)
print(MSG, record_length, len(submission_text))
