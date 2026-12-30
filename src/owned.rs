//! Owned Sequences (records.md Section 7): Sequences only their Owning Principal writes, whose Versions one Trusted
//! Node, the sequencer, admits in order, each at the next position, so that a write is transactional: two deciders
//! which read the same head cannot both write after it. Their first use is the Domain's sub-Blocks (domains.md Section
//! 2.2), the history of which Node holds which sub-Block.

use std::collections::BTreeSet;

use anyhow::Context;
use bruce_graphql::bruce_id::BruceId;

use crate::record::{hash_key, read};
use crate::records::{Item, Record, SubBlockGrant, SubBlockStatus};
use crate::storage::{FileStorage, Flow};

/// How many digits a position has in a sort key, so that positions sort as they count.
const POSITION_DIGITS: usize = 20;

/// The characters of a Canonical ID, in order, of which a Prefix is made.
pub(crate) const CANONICAL: &[u8; 32] = b"0123456789ABCDFGHJKLMNPQRSTVWXYZ";

/// The sort key of the Version at a position in an Owned Sequence: the position, from 1, in digits enough that the
/// keys sort as the positions count.
pub fn position_key(position: u64) -> String {
    format!("{position:0POSITION_DIGITS$}")
}

/// The position a stored sort key, `<position>/<ID>`, or a Version's own sort key, gives, if it is one.
pub fn position(sort_key: &str) -> Option<u64> {
    let digits = sort_key.split('/').next()?;
    (digits.len() == POSITION_DIGITS && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

/// Every Version of an Owned Sequence the store holds, in the order of their positions.
pub fn versions(storage: &FileStorage, sequence: &BruceId) -> anyhow::Result<Vec<(u64, Item)>> {
    let mut versions = Vec::new();
    storage.query(
        &hash_key(storage.domain(), "data", sequence),
        "".."\u{10FFFF}",
        &mut |item| {
            if let Some(position) = position(item.sort_key()) {
                versions.push((position, item));
            }
            Ok(Flow::Continue)
        },
    )?;
    Ok(versions)
}

/// The position of an Owned Sequence's head, 0 for a Sequence with no Version yet.
pub fn head(storage: &FileStorage, sequence: &BruceId) -> anyhow::Result<u64> {
    Ok(versions(storage, sequence)?.last().map_or(0, |(position, _)| *position))
}

/// The decisions in the Domain's sub-Blocks, in order.
pub fn grants(storage: &FileStorage, sub_blocks: &BruceId) -> anyhow::Result<Vec<(Item, SubBlockGrant)>> {
    versions(storage, sub_blocks)?
        .into_iter()
        .map(|(_, item)| {
            let Record::Object(object) = read::<Record>(item.value().submission())? else {
                anyhow::bail!("{} is not an Object's Version", item.value().id());
            };
            let grant = serde_json::from_str(object.payload())
                .with_context(|| format!("{} is not a sub-Block grant", item.value().id()))?;
            Ok((item, grant))
        })
        .collect()
}

/// The sub-Blocks granted and not withdrawn, by Prefix, with the Node each is granted to, in the order granted.
pub fn held(grants: &[(Item, SubBlockGrant)]) -> Vec<(String, BruceId)> {
    let mut held: Vec<(String, BruceId)> = Vec::new();
    for (_, grant) in grants {
        held.retain(|(prefix, _)| prefix != grant.sub_block());
        if *grant.status() == SubBlockStatus::Granted {
            held.push((grant.sub_block().clone(), *grant.node()));
        }
    }
    held
}

/// Whether two Prefixes overlap: one lies within the other.
pub fn overlap(a: &str, b: &str) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// The first Prefix of `length` characters in the Domain's Blocks which overlaps none held, if one is free. A Block's
/// first sub-Block, its Prefix followed by zeros, holds the Block's own IDs, the Domain's, its Root SC's and so on
/// (domains.md Section 2.2), and is never granted.
pub fn next_free(blocks: &[String], held: &[String], length: usize) -> Option<String> {
    for block in blocks {
        let Some(digits) = length.checked_sub(block.len()).filter(|digits| *digits > 0) else {
            continue;
        };
        let count = 32u128.checked_pow(digits as u32)?;
        for n in 1..count {
            let mut suffix = vec![b'0'; digits];
            let mut rest = n;
            for place in suffix.iter_mut().rev() {
                *place = CANONICAL[(rest % 32) as usize];
                rest /= 32;
            }
            let candidate = format!("{block}{}", String::from_utf8_lossy(&suffix));
            if !held.iter().any(|prefix| overlap(prefix, &candidate)) {
                return Some(candidate);
            }
        }
    }
    None
}

/// The sub-Blocks the Node given holds, in the order they were granted.
pub fn of_node(held: &[(String, BruceId)], node: &BruceId) -> Vec<String> {
    held.iter()
        .filter(|(_, holder)| holder == node)
        .map(|(prefix, _)| prefix.clone())
        .collect()
}

/// The Proposals not yet answered, by Version ID: those no decision cites.
pub fn unanswered(proposals: &[Item], grants: &[(Item, SubBlockGrant)]) -> Vec<Item> {
    let answered: BTreeSet<BruceId> = grants
        .iter()
        .filter_map(|(_, grant)| grant.proposal().copied())
        .collect();
    proposals
        .iter()
        .filter(|proposal| !answered.contains(proposal.value().id()))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_sort_as_they_count() {
        assert!(position_key(9) < position_key(10));
        assert_eq!(position(&format!("{}/Z-J70-000-001", position_key(42))), Some(42));
        assert_eq!(position("-"), None);
    }

    #[test]
    fn the_next_free_sub_block_skips_the_blocks_own_and_those_held() {
        let blocks = vec!["0000000000000000ZJ70".to_string()];
        let held = vec!["0000000000000000ZJ7001".to_string()];
        assert_eq!(
            next_free(&blocks, &held, 22).as_deref(),
            Some("0000000000000000ZJ7002"),
            "never 00, which holds the Block's own IDs"
        );
        let held = vec![
            "0000000000000000ZJ7001".to_string(),
            "0000000000000000ZJ7002".to_string(),
        ];
        assert_eq!(next_free(&blocks, &held, 22).as_deref(), Some("0000000000000000ZJ7003"));
        // A wider one held covers every narrower one within it.
        let held = vec!["0000000000000000ZJ700".to_string()];
        assert_eq!(next_free(&blocks, &held, 22).as_deref(), Some("0000000000000000ZJ7010"));
    }
}
