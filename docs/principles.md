# Principles

The terms in capitals are defined in Section 5.

1. **There is one database.** Every record has an identifier allocated from a single hierarchical address space, so
   that two records made anywhere, by anyone, never collide, and every identifier traces back to the Node entitled to
   issue it. Logically there is a single universal database, and every store is a partial copy of it.
2. **A Version is an immutable value with an immutable identifier.** Changing a record makes a new Version; the old one
   remains what it was. All Versions of one Object share a second identifier, so that "the latest" has a name.
3. **Validity is decided per Domain.** Who may read or write what is answered only by the Domain's own trusted Nodes,
   from the Domain's own security records.
4. **Security Contexts are the whole of access control.** Every Object is in exactly one Security Context. Sharing with
   another person, another application or another organisation is adding a member.
5. **A Principal is an actor, not an application.** A person is a user Principal; a device or an installation of an
   application is a system Principal, which acts for a user by delegation or for itself.
6. **Every Domain has a Perimeter.** A record enters a Domain once, through one of the Domain's trusted Nodes, which
   checks who sent it and what they may do, and stamps it with its own time. Everything after that is copying between
   Nodes which trust one another, or Shards held by Nodes which are trusted with nothing.
7. **Replication is pulling from a cursor.** A Node asks a peer for everything after the last change it saw, and stores
   what it receives. At scale the feed is divided into lanes, so that a reader's cost follows what it may see, not the
   size of the world.
8. **Payloads are opaque.** bruce-db acts only on the small set of fields kept beside a payload, never on its content.
9. **Cryptography is assumed broken.** bruce-db assumes that every computational assumption on which cryptography
   rests may be invalidated: that a hash may be inverted or made to collide, a cipher broken and a signature forged, by
   computation alone. Nothing in bruce-db depends on such an assumption. Identifiers are allocated, never derived by
   hashing, so that no identifier is a function of a secret. Privacy rests on the Perimeter, which holds a record only
   on Nodes trusted with it, or on Sharding, which splits a record among Nodes none of which is trusted with it, so that
   fewer than a threshold of them learn nothing of it. A cipher MAY be applied as well, but nothing rests on it.
