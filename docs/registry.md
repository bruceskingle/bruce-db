# The Registry: Global Blocks, kept as a bruce-db Domain

## 1. Introduction

### 1.1. Purpose and scope

The Bruce ID specification, [bruce-id.md](https://github.com/bruceskingle/bruce-id/blob/main/docs/bruce-id.md) in the
bruce-id repository, defines the IDs, their address space and what an Allocation of a Global Block records; it leaves to
this document how the Registry which makes Allocations is run. This document specifies the Registry as a bruce-db
Domain: its Security Contexts and records, how a request is made and decided, how its records are published, and the IDs
it gives itself. Sections of bruce-id.md are cited by number, as "bruce-id.md Section 7.3".

### 1.2. Conventions

MUST, MUST NOT, SHOULD and MAY are used as in RFC 2119. Terms in capitals are defined in the [glossary](glossary.md),
or in bruce-id.md's own Terminology. "SC" means Security Context.

## 2. The Registry Domain

The Registry is a bruce-db Domain, founded like any other, which allocates the Global range (bruce-id.md Section 6.4).
Its own entities have IDs in the Class 10 range laid out in bruce-id.md Section 6.3: the Domain is `1-000-000-000`, its
first Owner `1-000-000-001`, its Root SC `1-000-000-002`, its Public SC `1-000-000-003` and its Root SC's Domain
Exceptions Sequence `1-000-000-004`, its first Owner's own SC `1-000-000-005`, its Directory, Nodes and Exceptions SCs
`1-000-000-006` to `1-000-000-008`, the Exceptions SC's Domain Exceptions Sequence `1-000-000-009`, its sub-Blocks
`1-000-000-00A` and their Proposals `1-000-000-00B`, and everything else it names, its
other Security Contexts, its Node, its first Owner's Device and Keys, its Recovery Key and its Bindings, is issued in
order from `1-000-010-000`, so that the Registry spends no Global Block on itself; its Versions and Sequences have Type
1 IDs under its Node's Base ID, as every Node's do ([records.md](records.md) Section 2.6). Its records are the System
Entities bruce-db already has, so that a Registry Node can serve them, anyone can replicate them, and the first way of
operating it, a git repository (Section 4), is a change of hosting away from a Node of its own. It has two Security
Contexts:

- **The Allocations SC**, in the clear and replicable by anyone, holding the Allocations, the Block to Holder mapping
  which every Node's ownership check (bruce-id.md Section 9.2) reads, and the Policies and CipherSuites bruce-db
  publishes.
- **The Contacts SC**, encrypted, readable by the Registry's Owners, holding for each Block the email address through
  which its Holder is reached, and the record of each verification. An address is never written in the clear anywhere
  in the Registry. Trial Registries, made in local files and never published or committed while the founding code is
  written, keep the Contacts SC in the clear; the real Registry MUST NOT be founded until encryption is built, so that
  its Contacts SC is encrypted from its first record.

A Holder has no Principal in the Registry. The Holder of a Block is the Owners of the Domain at the Block's first ID, by
the convention of bruce-id.md Section 6.3 and [domains.md](domains.md) Section 2.2, which exists once the Block does,
and the Registry reaches it through the address in the Contacts SC. Its records are:

- **An Allocation** is a Version in the Allocations Sequence, an Owned Sequence whose Owning Principal is the Registry's
  first Owner, with the payload bruce-id.md Section 7.1 gives and one field of the Registry's own, `policy`, the Policy
  the Version cites as the basis of the decision ([domains.md](domains.md) Section 5), one of `1-000-001-000` to
  `1-000-001-ZZZ`. Who decided is the Version's Author: the first Owner, or a process acting under a Delegation from
  them. A widening (bruce-id.md Section 7.2) is a new Version of the same Allocation with the old as its Predecessor,
  so the history of a Block is its Versions.
- **A request** asks for a new Block, a widening, a Sub-allocation, a retirement, a transfer or a change of address,
  made as Section 4 describes; it is not a record until it is decided. **A decision** is the Allocation Version itself,
  or a record rejecting the request with the reason, written by the Principal who decided.
- **The CipherSuites** bruce-db publishes, with IDs in `1-000-002-000` to `1-000-002-ZZZ`
  ([protection.md](protection.md) Section 3): Suite 1 is `1-000-002-001` and Suite 3 `1-000-002-003`, `1-000-002-002`
  being kept, and every Security Context names its suite by one of these IDs or by a suite published in its own
  Domain.
- **The Policies** bruce-db publishes for every Domain, with IDs in `1-000-001-000` to `1-000-001-ZZZ`
  ([domains.md](domains.md) Section 5). The first, `1-000-001-000`, is Owner's Decision, a label, which Allocations
  cite while the first Owner decides them. A process which takes over later writes under a Delegation from the first
  Owner and cites a Policy published for it; no earlier Allocation changes.

An Allocation's payload as the Registry stores it, the fields of bruce-id.md Section 7.1 and its own `policy`:

```json
{
  "blockPrefix": "1J700000000000000000000",
  "reservation": "1J700000000000000000",
  "name": "Alice's household",
  "status": "ALLOCATED",
  "allocated": "2026-12-05",
  "policy": "1-000-001-000"
}
```

Beside bruce-id.md Section 7.3's invariants, the Registry MUST refuse, and a Replica's CI MUST report, a `policy` which
is not one of the Registry's Policies, or a record which does not parse as its type. That only the first Owner, or a
process acting for them, writes an Allocation is the Owned Sequence's own check.

A Block's contact is an email address because that is all the Registry needs: a way to reach the Holder, and a way to
prove, when a request is made, that the requester is the Holder. Anyone with an address can hold a Block. An
organisation SHOULD use a role address under its own domain, such as `bruce-id@example.com`, rather than a person's, so
that a Block is not orphaned when a person leaves. The address is not public (Section 4); a Holder who wants to be
reachable publishes a contact in its Domain's record, by choice.

## 3. Process

- **Requesting** is a pull request (Section 4) which states the change wanted, a new Block, a widening, a
  Sub-allocation, a retirement, a transfer or a change of address, and for a new Block the contact address. The Trusted
  Node checks the invariants, sends a one-time code to the address, the Block's recorded address for an existing Block,
  and requires it back before the request is decided. This document requires the proof; the mechanism MAY change.
- **Deciding** is the first Owner writing the Allocation Version, or the rejection, as its Author. The checks are
  automatic; the decision is a person's, which is the supervision the Registry keeps while it is small, and MAY pass
  later to a process acting under a Delegation from the first Owner and citing a Policy of its own.
- **The contact** goes in the Contacts SC with the Allocation and changes only by a verified request from the current
  address. Where that address no longer works, an Owner of the Registry MAY change it at their discretion, with a note
  in the Contacts SC. A Block whose Holder cannot be reached is merely dormant: its IDs stay valid, and it is never
  reallocated.
- **Sub-allocation.** A Holder sub-allocates within its own Block by a request in the same way, giving the contact
  address for the new Block, whose Holder is the Domain at its first ID.
- **Consumers** replicate the Allocations SC, pin the version they use, refresh on a schedule, and refresh at once on
  meeting an ID in a Global range they do not know (bruce-id.md Section 9.2). A Node which applies the ownership check
  holds its own copy, obtained with its configuration, so that the check needs no network.
- **Existing Nodes.** Each Domain of the existing system is given a Block, under bruce-id.md Section 7.2's default, its
  Nodes taking sub-Blocks of it. These Allocations are permanent.

## 4. Publication: a git repository first

The Registry Domain's first store is a GitHub repository holding the Domain's file store, JSON lines, a file per
Sequence, committed. A request is a pull request adding the Allocation Version, or the Contacts SC record, it asks for.
A GitHub Action is the Trusted Node's compliance function: it checks the records' form and the invariants of
bruce-id.md Section 7.3 and Section 2 above, and sends and checks the one-time code. The deciding Principal merging the
pull request is the decision and the admission; `main` is protected, with the check and a review required and no
force-pushes. Everyone else pulls the repository, by clone or by its raw file URLs, which is a Replicate-only copy with
no authority: exactly what the ownership check needs. A flat `registry/allocations.json`, generated from the
Allocations SC on each merge, is kept for tools which want one file.

Two consequences of git's permanent history: the Contacts SC is encrypted from the first commit, since an address once
committed in the clear can never be withdrawn; and the Registry's Owners keep a Replica outside GitHub from the start,
at first a clone on the first Owner's computer, so that the Registry does not depend on one operator.

When the Registry outgrows a repository, a Registry Node serves the same Sequences from the same records, git becomes
one Replica among others or is dropped, and nothing any Node has stored about an Allocation changes. Because a Block is
a plain string Prefix, the Allocations would also map onto a DNS reverse tree should wider distribution ever be wanted;
nothing is published that way now.

## 5. Changes from bruce-id.md

This document was Sections 7.1, 7.4 and 7.5 of bruce-id.md, and its sixth invariant, until 10 December 2026, when the
specification moved to the bruce-id repository and kept only what every user of the IDs needs.

## 6. Open decisions

- [x] **The Registry's own bootstrap.** Decided 10 December 2026: the Registry Domain is `1-000-000-000` and its first
      Owner `1-000-000-001`, the specification's author, who decides Allocations, citing `1-000-001-000`; its Replica
      outside GitHub is, at first, a clone on the first Owner's computer; a process takes over deciding only under a
      Delegation from the first Owner, with no change to any Allocation (amended 11 December 2026, when the Discretion
      Policy and `issuedBy` were dropped); the IDs it names are laid out in bruce-id.md Section 6.3.
- [ ] **Verification mechanism.** Deferred: whether the GitHub Action sends the one-time code from the first day, or a
      maintainer does by hand until the Action is trusted.
- [ ] **The Contacts SC in trials** is in the clear (Section 2); encryption MUST be built before the real Registry is
      founded.
- [ ] **The flat file's shape**, `registry/allocations.json`, and the repository's name.
