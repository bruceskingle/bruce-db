The documentation is divided into small documents, each on one subject, so that each can be read and checked on its
own. They replaced foundations.md, the architecture as first written, which was removed on 18 December 2026 once
they covered it; it is in the repository's history, where the documents' "Changes from foundations.md" sections can be
checked against it.

| Document                         | Subject                                                                          |
| -------------------------------- | -------------------------------------------------------------------------------- |
| [overview.md](overview.md)       | This document: what bruce-db is and what it is for.                              |
| [bruce-id.md]                    | Bruce IDs, in the bruce-id repository: the identifier scheme, its forms, Types and address space. |
| [records.md](records.md)         | Records and Versions: identifiers, SignedText, sort key, signing time and expiry, Notarisation, Sequences, keys and storage. |
| [example-chat.md](example-chat.md) | A worked example: a chat message from one Domain to another, with its messages. |
| [chat-app.md](chat-app.md)       | The `chat` example: how its messages travel between machines, a star today, and a mesh. |
| [domains.md](domains.md)         | Domains, Principals and Security Contexts: Rules, Permissions, Edges, Policies.  |
| [perimeters.md](perimeters.md)   | Perimeters and Ingestion: how a record enters a Domain, and what checks it.        |
| [peering.md](peering.md)         | Peering between Domains: Cards, exported Principals and pools, routes, the Peering SC.         |
| [exceptions.md](exceptions.md)   | Exceptions: a Client's refused work, contention, and faults such as an ID issued twice. |
| [registry.md](registry.md)       | The Registry: Global Blocks allocated by a bruce-db Domain, its records, process and publication. |
| [protection.md](protection.md)   | Protection: CipherSuites, Keys, signatures, encrypted SCs, their SC Keys, expiry and deletion, pools and tags, Sharding. |
| [replication.md](replication.md) | Replication: the Journal and its feed, Cursors, Lanes, Full Copies, tiering.    |
| [backends.md](backends.md)       | Backends: the operations, keys, the file store and its Journal, DynamoDB, formats. |
| [record-types.md](record-types.md) | The schema of bruce-db's own records, in GraphQL, with an example of each.     |
| [example-smart-home.md](example-smart-home.md) | A Smart Home node's readings per day, and the life of a 32 GB card. |
| [design.md](design.md)           | The earlier design, superseded by the documents above wherever they cover it.    |
| [applications/](applications/README.md) | Application ideas, written up to test the design, e.g. a family tree. |
| [glossary.md](glossary.md)       | The terms in capitals, one line each, Compound ID and SignedText among them.      |
| [ChangeLog.md](ChangeLog.md)     | What changed in each release.                                                    |

design.md is kept for checking against, and is not changed.

A document's Appendix keeps the analyses its design rests on: the facts found, the sums done and the alternatives
weighed, so that a reader sees why the design is as it is, and a later change knows what it would be undoing. The
sections of the document proper say what the design is; its Appendix says why. An analysis is added when a design
question is settled by looking something up or working something out, rather than by preference alone, and ends with a
statement, in bold, of the constraint it places on the design. A finding which proves wrong is corrected there, with
the correction dated, not deleted.

[bruce-id.md]: https://github.com/bruceskingle/bruce-id/blob/main/docs/bruce-id.md
