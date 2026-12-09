The documentation is being divided into small documents, each on one subject, so that each can be read and checked on
its own. [foundations.md](foundations.md), the architecture as first written, is kept as a work in progress and as the
master against which the smaller documents are checked for gaps, until they cover it. Where a smaller document and
foundations.md differ, the smaller document is the newer and is authoritative.

| Document                         | Subject                                                                          |
| -------------------------------- | -------------------------------------------------------------------------------- |
| [overview.md](overview.md)       | This document: what bruce-db is and what it is for.                              |
| [bruce-id.md](bruce-id.md)       | Bruce IDs: the identifier scheme, allocated from a hierarchical address space.   |
| [records.md](records.md)         | Records and Versions: identifiers, Version Time, Notarisation, Sequences.        |
| [example-chat.md](example-chat.md) | A worked example: a chat message from one Domain to another, with its messages. |
| [domains.md](domains.md)         | Domains, Principals and Security Contexts: Rules, Permissions, Edges, Policies.  |
| [perimeters.md](perimeters.md)   | Perimeters and Ingestion: how a record enters a Domain, and what checks it.        |
| [peering.md](peering.md)         | Peering between Domains: Cards, Dossiers and pools, routes, the Peering SC.         |
| [record-types.md](record-types.md) | The schema of bruce-db's own records, in GraphQL, with an example of each.     |
| [example-smart-home.md](example-smart-home.md) | A Smart Home node's readings per day, and the life of a 32 GB card. |
| [foundations.md](foundations.md) | The architecture, a work in progress, from identity to Replication and Sharding. |
| [design.md](design.md)           | The detail: file formats, the DynamoDB table and the order of work.              |
| [ChangeLog.md](ChangeLog.md)     | What changed in each release.                                                    |

Documents to come, each taking its subject from foundations.md:
Protection, Public Key and Shared Secret; Replication; the backends.
