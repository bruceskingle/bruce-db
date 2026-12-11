# Bruce's Database: Overview

## 1. Introduction

bruce-db is a highly distributed object store. There is one single logical database, Records have IDs which are globally
unique, so any two subsets of the database can safely be merged, and the database can safely store data for all applications
of all users.

A bruce-db Store is a partial copy of the overall database, and an individual enterprise or user may have multiple Stores
containing complete or partial copies of the subset of the overall database in which they are interested.

A replication mechanism allows separate Stores to maintain up to date replicas of all or part of each other.

The overall architecture of bruce-db is highly distributed and massively scalable and there are some aspects of eventual
consistency in the design to support that scale, but individual Records can be owned by specific entities in the system
in order to allow for transactional updates and resource allocation scenarios.

Every Record in the database has a unique ID referred to as its Absolute ID. These IDs are never reused and the content
referred to by that ID is never updated. An mutable resource is represented as a sequence of Record Versions, each of
which is immutable and has its own Absolute ID. The Absolute ID of the initial version of a mutable resource is referred
to as the Base ID of the resource. bruce-db can store a Sequence of Records efficiently and can query the first and last
members of that Sequence quickly. Where a Sequence consists of the various Versions of a mutable resource, the latest
Record Version represents the current state of that resource. The distributed nature of the database results in an
eventual consistency model for the database in ths regard.

When updating a mutable resource (creating a new Record Version of some existing Record) the new Record contains both the
Base ID and the Absolute ID of the Record from which is was created (modified from). This means that a scenario in
which two concurrent updates of the same resource can be detected and resolved (eventually).

A Sequence may also be formed from a list of references to or copies of some collection of Records, and this mechanism
allows bruce-db to support arbitrary application collections.

## 2. Implementations

Massive scalability is a design objective and
bruce-db is intended to be implemented in a number of contexts including:

- As a library in an embedded system such as an ESP32 SoC with storage on an SD Card
- As a library in an application running on a workstation such as a Windows, Mac or Linux computer with file system storage
- As a shared service on a local or networked computer servicing one or more applications
- As a cloud managed service running on a cloud service provider using (for example)
  - DynamoDB and S3 on AWS
  - Firestore and Cloud Storage on Google Cloud Platform

## 3. Security Architecture

bruce-db provides security at two levels, and a Domain chooses which to rely on.

**Public Key** security is the familiar kind: a Record is signed by its author and MAY be encrypted for the members of
its Security Context, and it stays signed and encrypted wherever it is stored, inside its own Domain as much as
anywhere else. It rests on the computational assumptions of modern cryptography, that a cipher cannot be broken nor a
signature forged by computation alone.

**Shared Secret** security is an additional layer, placed on the hops a Record makes which nobody is trusted with: the
transfer between two Domains, and storage with a cloud provider. Authenticity comes from Wegman-Carter message
authentication under key material the two parties share in advance, and privacy from Sharding, which splits a Record
among several routes or providers so that fewer than a chosen number of them, in collusion, learn nothing of it. Its
guarantees hold against unlimited computation, because they rest on no computational assumption. The layer is put on by
a Trusted Node as a Record leaves and taken off by a Trusted Node as it arrives; inside the receiving Domain the Record
is as it would have been had it never crossed. The key material must be exchanged between the parties out of band, or
by sharded messages.

Nothing in the structure of bruce-db depends on cryptography. Identifiers are allocated, never derived by hashing, so
that no identifier is a function of a secret or of content, and the database stays consistent whatever becomes of any
cipher. Every Domain has a Perimeter, formed by its Trusted Nodes, through which every Record enters once and is
notarised; a Record which passes through several Domains carries a chain of Notarisations, one from each Perimeter it
crossed.

Access control is managed via `Security Contexts` (`SC`), each of which represents a unit of sharing. Users are granted
access to data by making them a member of the `SC` containing that data. Every `Record` is contained within exactly one
`SC` and any user who is a member of an `SC` has whatever level of access their membership provides to all data within
that `SC`.

## 4. ID allocation and bruce-id

Central to this approach is a mechanism to allocate globally unique IDs in a highly distributed asynchronous way. The ID system
is defined by bruce-id which defines a 130 bit primary ID address space, with optional suffixes for timestamps to identify time
series type data. The allocation of these addresses is managed by delegation of ID blocks (in a similar way to the allocation of IPv6
addresses). The mechanisms for allocating and distributing these allocations is a central part of the overall design of bruce-db.

## 5. Trust Boundaries and Domains

A `Domain` is a part of the overall database which has an owner or group of `Owners`, who are sovereign within their `Domain`.
The `Owners` have absolute control over the data within their `Domain` and who can access, change or delete that data.

A `Principal` is an actor in the system and may represent a User (a `User Principal`) or some system component (a `System Principal`). Each `Principal` is part of exactly one `Domain` and is owned by that `Domain`, but a `Principal`
belonging to another `Domain` (a `Foreign Principal`) may be granted access to data within a `Domain`.

Every `Domain` has a `Root Security Context` and membership of the `Root Security Context` implies the same permission in
every other `Security Context` in that `Domain`. An `Owner` is a `Principal` with the `Admin` permission in the
`Domain's` `Root Security Context`.
