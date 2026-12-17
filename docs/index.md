The documentation is being divided into small documents, each on one subject, so that each can be read and checked on
its own. [foundations.md](foundations.md), the architecture as first written, is kept as a work in progress and as the
master against which the smaller documents are checked for gaps, until they cover it. Where a smaller document and
foundations.md differ, the smaller document is the newer and is authoritative.

| Document                         | Subject                                                                          |
| -------------------------------- | -------------------------------------------------------------------------------- |
| [overview.md](overview.md)       | This document: what bruce-db is and what it is for.                              |
| [bruce-id.md]                    | Bruce IDs, in the bruce-id repository: the identifier scheme, its forms, Types and address space. |
| [records.md](records.md)         | Records and Versions: identifiers, SignedText, sort key, signing time and expiry, Notarisation, Sequences, keys and storage. |
| [example-chat.md](example-chat.md) | A worked example: a chat message from one Domain to another, with its messages. |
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
| [foundations.md](foundations.md) | The architecture, a work in progress, from identity to Replication and Sharding. |
| [design.md](design.md)           | The earlier design, superseded by the documents above wherever they cover it.    |
| [applications/](applications/README.md) | Application ideas, written up to test the design, e.g. a family tree. |
| [glossary.md](glossary.md)       | The terms in capitals, one line each, Compound ID and SignedText among them.      |
| [ChangeLog.md](ChangeLog.md)     | What changed in each release.                                                    |

Every subject of foundations.md now has a document of its own. design.md and foundations.md are kept for checking
against, and are not changed.

[bruce-id.md]: https://github.com/bruceskingle/bruce-id/blob/main/docs/bruce-id.md
