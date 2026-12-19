//! bruce-db's own indexes (domains.md Section 6): the Sequences in which the Domain's System Entities are kept and
//! found.
//!
//! Each index belongs to an SC or a Principal, its owner, and is named by the Compound ID (Type 8) of the owner and the
//! well-known ID of the kind of index, which bruce-db publishes in the Registry's range `1-000-003-000` to
//! `1-000-003-ZZZ`. Any Node constructs an index's Sequence ID with no lookup, an index needs no Descriptor, and the
//! signed submission names exactly which index a record is in, so that no Node can move a record into another.

use bruce_graphql::bruce_id::BruceId;

/// The indexes' well-known IDs, in the order of [`Index::ALL`], as constants, so that a mistyped one stops the build.
const ID: [BruceId; 17] = [
    BruceId::from_literal("1-000-003-000"),
    BruceId::from_literal("1-000-003-001"),
    BruceId::from_literal("1-000-003-002"),
    BruceId::from_literal("1-000-003-003"),
    BruceId::from_literal("1-000-003-004"),
    BruceId::from_literal("1-000-003-005"),
    BruceId::from_literal("1-000-003-006"),
    BruceId::from_literal("1-000-003-007"),
    BruceId::from_literal("1-000-003-008"),
    BruceId::from_literal("1-000-003-009"),
    BruceId::from_literal("1-000-003-00A"),
    BruceId::from_literal("1-000-003-00B"),
    BruceId::from_literal("1-000-003-00C"),
    BruceId::from_literal("1-000-003-00D"),
    BruceId::from_literal("1-000-003-00F"),
    BruceId::from_literal("1-000-003-00G"),
    BruceId::from_literal("1-000-003-00H"),
];

/// The kinds of index, each with its well-known ID, the hash key Kind its records are stored under, and what owns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Index {
    /// The Domain's record, at sort key `-`, owned by the Root SC.
    DomainRecord,
    /// The Domain's SCs, by the SC's ID, owned by the Directory SC.
    DomainSecurityContexts,
    /// The Domain's Principals, by the Principal's ID, owned by the Directory SC.
    DomainPrincipals,
    /// The Domain's Nodes, by the Node's Principal, owned by the Directory SC.
    DomainNodes,
    /// The Domain's Bindings, by the Binding's ID, owned by the Directory SC.
    DomainBindings,
    /// The Domain's Peerings, by the peer Domain's ID, owned by the Directory SC.
    DomainPeerings,
    /// The Principals of other Domains whose public records the Domain holds, by the Principal's ID, owned by the
    /// Directory SC.
    ForeignPrincipals,
    /// An SC's record, at sort key `-`, owned by the SC.
    SecurityContextRecord,
    /// An SC's member keys, by the member's ID, owned by the SC.
    SecurityContextMemberKeys,
    /// An SC's Memberships, by the member's ID, its history kept, owned by the SC.
    SecurityContextMemberships,
    /// An SC's Sequences, by the Sequence's ID, owned by the SC.
    SecurityContextSequences,
    /// An SC's destruction Log, by the period, owned by the SC.
    DestructionLog,
    /// A Principal's public records, in the Public SC: its record at sort key `-`, and its Keys and Devices by their
    /// IDs, owned by the Principal (domains.md Section 3.3).
    PrincipalRecord,
    /// A Principal's Memberships, the reverse entries, by the SC's ID, owned by the Principal.
    PrincipalMemberships,
    /// A Principal's Delegations, by the Actor's ID, owned by the Principal.
    PrincipalDelegations,
    /// An SC's directory, its Attestations themselves, by the IDs of the Principal each is about and of its issuer, and
    /// the issuer's label, owned by the SC (domains.md Section 3.6).
    SecurityContextDirectory,
    /// A Node's high-water marks of the IDs it issues, by the Prefix of the Block each is of, in the Node's own SC,
    /// owned by the Node (bruce-id.md Section 8).
    NodeIdMarks,
}

impl Index {
    /// Every kind of index, in the order of their IDs.
    pub const ALL: [Index; 17] = [
        Index::DomainRecord,
        Index::DomainSecurityContexts,
        Index::DomainPrincipals,
        Index::DomainNodes,
        Index::DomainBindings,
        Index::DomainPeerings,
        Index::ForeignPrincipals,
        Index::SecurityContextRecord,
        Index::SecurityContextMemberKeys,
        Index::SecurityContextMemberships,
        Index::SecurityContextSequences,
        Index::DestructionLog,
        Index::PrincipalRecord,
        Index::PrincipalMemberships,
        Index::PrincipalDelegations,
        Index::SecurityContextDirectory,
        Index::NodeIdMarks,
    ];

    /// The well-known ID of this kind of index.
    pub const fn id(self) -> BruceId {
        match self {
            Index::DomainRecord => ID[0],
            Index::DomainSecurityContexts => ID[1],
            Index::DomainPrincipals => ID[2],
            Index::DomainNodes => ID[3],
            Index::DomainBindings => ID[4],
            Index::DomainPeerings => ID[5],
            Index::ForeignPrincipals => ID[6],
            Index::SecurityContextRecord => ID[7],
            Index::SecurityContextMemberKeys => ID[8],
            Index::SecurityContextMemberships => ID[9],
            Index::SecurityContextSequences => ID[10],
            Index::DestructionLog => ID[11],
            Index::PrincipalRecord => ID[12],
            Index::PrincipalMemberships => ID[13],
            Index::PrincipalDelegations => ID[14],
            Index::SecurityContextDirectory => ID[15],
            Index::NodeIdMarks => ID[16],
        }
    }

    /// The hash key Kind its records are stored under (records.md Section 8): `principal` for a Principal's own
    /// indexes, `directory` for an SC's directory, and `security` for the Domain's and the SCs' others.
    pub const fn kind(self) -> &'static str {
        match self {
            Index::PrincipalRecord | Index::PrincipalMemberships | Index::PrincipalDelegations | Index::NodeIdMarks => {
                "principal"
            }
            Index::SecurityContextDirectory => "directory",
            _ => "security",
        }
    }

    /// The index's name, for people, as domains.md Section 6 gives it.
    pub const fn name(self) -> &'static str {
        match self {
            Index::DomainRecord => "The Domain's record",
            Index::DomainSecurityContexts => "The Domain's SCs",
            Index::DomainPrincipals => "The Domain's Principals",
            Index::DomainNodes => "The Domain's Nodes",
            Index::DomainBindings => "The Domain's Bindings",
            Index::DomainPeerings => "The Domain's Peerings",
            Index::ForeignPrincipals => "Foreign Principals",
            Index::SecurityContextRecord => "The SC's record",
            Index::SecurityContextMemberKeys => "The SC's member keys",
            Index::SecurityContextMemberships => "The SC's Memberships",
            Index::SecurityContextSequences => "The SC's Sequences",
            Index::DestructionLog => "The SC's destruction Log",
            Index::PrincipalRecord => "The Principal's public records",
            Index::PrincipalMemberships => "The Principal's Memberships",
            Index::PrincipalDelegations => "The Principal's Delegations",
            Index::SecurityContextDirectory => "The SC's directory",
            Index::NodeIdMarks => "The Node's ID marks",
        }
    }

    /// The kind of index with this well-known ID, if it is one.
    pub fn from_id(id: &BruceId) -> Option<Index> {
        Index::ALL.into_iter().find(|index| index.id() == *id)
    }

    /// The index and owner a Sequence ID names, if it is one of bruce-db's indexes.
    pub fn of_sequence(sequence: &BruceId) -> Option<(Index, BruceId)> {
        let (first, second) = sequence.compound()?;
        Some((Index::from_id(&BruceId::new_base(second))?, BruceId::new_base(first)))
    }

    /// The Sequence ID of this index of the owner given, an SC's or a Principal's ID, which must be a Base ID.
    pub fn sequence(self, owner: &BruceId) -> anyhow::Result<BruceId> {
        let (Some(first), Some(second)) = (owner.as_base(), self.id().as_base()) else {
            anyhow::bail!("{owner} is not a Base ID, so it owns no index");
        };
        Ok(BruceId::new_compound(first, second))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_index_has_its_own_id_and_an_index_names_its_owner() {
        let ids: std::collections::HashSet<BruceId> = Index::ALL.iter().map(|index| index.id()).collect();
        assert_eq!(ids.len(), Index::ALL.len());
        let sc = BruceId::from_literal("Z-J70-000-002");
        let Some((first, second)) = Index::SecurityContextMemberships.sequence(&sc).unwrap().compound() else {
            panic!("an index is named by a Compound ID");
        };
        assert_eq!(BruceId::new_base(first), sc);
        assert_eq!(BruceId::new_base(second), Index::SecurityContextMemberships.id());
    }
}
