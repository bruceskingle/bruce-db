The documentation is being divided into small documents, each on one subject, so that each can be read and checked on
its own. [foundations.md](foundations.md), the architecture as first written, is kept as a work in progress and as the
master against which the smaller documents are checked for gaps, until they cover it. Where a smaller document and
foundations.md differ, the smaller document is the newer and is authoritative.

| Document                         | Subject                                                                          |
| -------------------------------- | -------------------------------------------------------------------------------- |
| [overview.md](overview.md)       | This document: what bruce-db is and what it is for.                              |
| [bruce-id.md](bruce-id.md)       | Bruce IDs: the identifier scheme, allocated from a hierarchical address space.   |
| [foundations.md](foundations.md) | The architecture, a work in progress, from identity to Replication and Sharding. |
| [design.md](design.md)           | The detail: file formats, the DynamoDB table and the order of work.              |
| [ChangeLog.md](ChangeLog.md)     | What changed in each release.                                                    |

Documents to come, each taking its subject from foundations.md: records and Versions; Domains, Principals and Security
Contexts; Perimeters and Ingestion; Replication; Sharding; the backends.
