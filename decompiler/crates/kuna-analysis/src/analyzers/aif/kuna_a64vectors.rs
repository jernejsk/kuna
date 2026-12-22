//! (kuna `ptrentry`) The slots of an AArch64 exception vector table (P1
//! code/data partition).
//!
//! `msr vbar_elN, xR` installs a table of 16 handlers, each a routine of up to
//! 0x80 bytes at a multiple of 0x80 from the 2 KiB-aligned base. The processor
//! enters every slot, but code names only the base, so slots 1 to 15 were in no
//! function. Startup code often forms the base once and then branches on the
//! exception level (`adr x0, vectors; mrs x1, CurrentEL; ..; msr vbar_el2, x0`),
//! so the register is followed from the instruction that forms the address along
//! every branch until something else writes it.
//!
//! A bare-metal image that never enters a lower exception level may keep only
//! the first 8 slots and put other code after them, so the table ends at the
//! first slot that the code before it runs into.

use std::collections::{BTreeMap, BTreeSet};

use crate::listing::{Insn, Listing};

/// The alignment `VBAR_ELn` requires of the table.
const TABLE_ALIGN: u64 = 0x800;
const SLOTS: u64 = 16;
const SLOT_SIZE: u64 = 0x80;
/// How many instructions one base is followed for.
const MAX_STEPS: usize = 256;

/// The slot addresses of the tables that `sites` (`address -> the instructions
/// that form it`) names and the code after them installs. `runs_on` tells
/// whether the instruction at an address continues into the next one.
pub(super) fn vector_slots(
    listing: &Listing,
    sites: &BTreeMap<u64, Vec<u64>>,
    mut runs_on: impl FnMut(u64) -> bool,
) -> Vec<u64> {
    sites
        .iter()
        .filter(|(&base, takers)| base % TABLE_ALIGN == 0 && takers.iter().any(|&at| installed(listing, at)))
        .flat_map(|(&base, _)| {
            let slots = (0..SLOTS).map(|slot| base + slot * SLOT_SIZE);
            slots.take_while(|&slot| slot == base || !runs_on(slot - 4)).collect::<Vec<_>>()
        })
        .collect()
}

/// Whether the register the instruction at `taker` writes reaches a
/// `msr vbar_elN` unchanged.
fn installed(listing: &Listing, taker: u64) -> bool {
    let Some(first) = listing.instruction_at(taker) else { return false };
    let Some(reg) = operands(first).next().filter(|reg| reg.starts_with('x')) else { return false };
    let mut seen = BTreeSet::new();
    let mut work = Vec::from_iter(first.fall_through);
    while let Some(at) = work.pop() {
        if seen.len() >= MAX_STEPS || !seen.insert(at) {
            continue;
        }
        let Some(insn) = listing.instruction_at(at) else { continue };
        let mnemonic = insn.mnemonic.as_str().to_ascii_lowercase();
        let mut ops = operands(insn);
        if mnemonic == "msr" {
            if ops.next().is_some_and(|sys| sys.to_ascii_lowercase().starts_with("vbar_el")) && ops.next() == Some(reg) {
                return true;
            }
        } else if insn.flow.is_call || writes(&mnemonic, ops, reg) {
            continue;
        }
        work.extend(insn.fall_through);
        work.extend(&insn.flows[insn.call_count as usize..]);
    }
    false
}

fn operands(insn: &Insn) -> impl Iterator<Item = &str> {
    insn.operands.split(',').map(str::trim)
}

/// Whether the instruction names `reg` (`xN`, or its `wN` half) as a
/// destination: the first operand of anything but a store, compare or branch,
/// or the second of a load pair.
fn writes<'a>(mnemonic: &str, mut ops: impl Iterator<Item = &'a str>, reg: &str) -> bool {
    let is_reg = |op: Option<&str>| op.is_some_and(|op| op == reg || op.strip_prefix('w').is_some_and(|n| n == &reg[1..]));
    let reads = ["st", "cb", "tb", "cmp", "cmn", "tst", "ccm"].iter().any(|p| mnemonic.starts_with(p));
    let first = is_reg(ops.next());
    !reads && first || mnemonic.starts_with("ld") && mnemonic.contains('p') && is_reg(ops.next())
}

#[cfg(test)]
mod tests {
    use super::writes;

    #[test]
    fn destinations_end_the_search() {
        let writes = |mnemonic: &str, ops: &str| writes(mnemonic, ops.split(',').map(str::trim), "x0");
        assert!(writes("mov", "x0, #0x33ff"));
        assert!(writes("mov", "w0, w1"));
        assert!(writes("ldp", "x1, x0, [sp]"));
        assert!(!writes("mov", "x1, x0"));
        assert!(!writes("mov", "x10, x1"));
        assert!(!writes("cmp", "x0, #0x8"));
        assert!(!writes("str", "x0, [sp]"));
        assert!(!writes("ldr", "x1, [x0]"));
    }
}
