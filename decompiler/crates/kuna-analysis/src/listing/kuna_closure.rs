//! (kuna `closure`) The inventory's closure: a function any source lists is
//! walked, so the functions it calls, and the functions it tail-jumps to, are
//! listed too.
//!
//! The Listing walk makes a function at each CALL target of its seeds. An entry
//! that another source found (the gap walk, a pointer table, a load-time
//! oracle) used to be listed without being a seed, so its callees were listed
//! only if something else reached them. `passes::close_inventory` makes every
//! such entry a seed and repeats with the tail-call targets of the grown walk
//! until a round adds nothing.

use std::collections::BTreeSet;

use super::Listing;

/// Rounds of the fixed point. Each round resumes the walk once; the rounds
/// after the first only add tail-call targets, which a real call graph runs out
/// of in two or three.
pub const MAX_ROUNDS: usize = 8;

/// The `roots` the walk has not started from: inside an executable range and
/// not already a seed, sorted and deduplicated.
pub fn unwalked(listing: &Listing, seeds: &[u64], roots: Vec<u64>) -> Vec<u64> {
    let seeded: BTreeSet<u64> = seeds.iter().copied().collect();
    let exec = listing.exec_ranges();
    let mut out: Vec<u64> = roots
        .into_iter()
        .filter(|root| !seeded.contains(root) && exec.iter().any(|&(lo, hi)| (lo..hi).contains(root)))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}
