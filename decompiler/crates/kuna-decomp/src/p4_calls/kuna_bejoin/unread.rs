//! (kuna) OpenRISC: a second result register that is written and left unread at a RETURN.
//!
//! gcc leaves almost nothing in `r12` but the low word of a 64-bit result. Of 4200 compiled functions, 393 leave a value in `r12` that nothing reads,
//! and 392 of them return 64 bits. So the register is the evidence, whatever the high word
//! looks like: a carry that a branch chose, a sum in a loop, a sign.
//!
//! The walk is a forward data flow over the instructions from the entry. A comparison (the
//! carry out of the low word) and an arithmetic shift into the first register (the sign) do
//! not count as reads. A call leaves its own value in the register, which says nothing: where
//! paths meet it leaves the word to the other one, `return x ? g() : a * b` with one epilogue.

use std::collections::BTreeMap;

use kuna_base::address::Address;
use kuna_base::space::spacetype;
use kuna_num::opcodes::OpCode;
use kuna_num::pcoderaw::VarnodeData;

use super::{decode, overlaps, Key};
use crate::architecture::Architecture;

const MAX_INSNS: usize = 16_384;

/// Where paths meet, the later of the two counts.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Low {
    /// What the last call left, not read.
    Called,
    /// Written since the last call, and not read.
    Unread,
    Other,
}

/// Does a path from `entry` reach a RETURN with `lo` written and unread on every way there?
pub(super) fn leaves_low_word(arch: &Architecture, hi: &Key, lo: &Key, entry: &Address) -> bool {
    if !arch.archid.starts_with("OpenRISC:") {
        return false;
    }
    let Some(code) = entry.get_space().cloned() else { return false };
    let key = |v: &VarnodeData| Some((v.space.as_ref()?.get_index(), v.offset, v.size));
    let is_const = |v: &VarnodeData| v.space.as_ref().is_some_and(|s| s.get_type() == spacetype::IPTR_CONSTANT);
    let is = |v: &VarnodeData, k: &Key| key(v).is_some_and(|v| overlaps(&v, k));
    let mut at_start: BTreeMap<u64, Low> = BTreeMap::new();
    let mut returns: BTreeMap<u64, Low> = BTreeMap::new();
    let mut todo = vec![(entry.get_offset(), Low::Other)];
    while let Some((at, state)) = todo.pop() {
        let known = at_start.get(&at).copied();
        let mut low = known.map_or(state, |known| known.max(state));
        if known == Some(low) {
            continue;
        }
        if at_start.len() >= MAX_INSNS {
            return false;
        }
        at_start.insert(at, low);
        let Some(insn) = decode(arch, &Address::new(code.clone(), at)) else { continue };
        let mut falls = true;
        for (opc, out, ins) in &insn.ops {
            // A carry is a comparison with an addend, never with a literal.
            let compares = matches!(opc, OpCode::CPUI_INT_LESS | OpCode::CPUI_INT_LESSEQUAL) && ins.iter().all(|v| !is_const(v));
            let signs = *opc == OpCode::CPUI_INT_SRIGHT && out.as_ref().is_some_and(|o| is(o, hi));
            if !compares && !signs && ins.iter().any(|v| is(v, lo)) {
                low = Low::Other;
            }
            match opc {
                OpCode::CPUI_CALL | OpCode::CPUI_CALLIND => low = Low::Called,
                OpCode::CPUI_CALLOTHER => low = Low::Other,
                OpCode::CPUI_RETURN => {
                    returns.insert(at, low);
                    falls = false;
                }
                OpCode::CPUI_BRANCHIND => falls = false,
                OpCode::CPUI_BRANCH | OpCode::CPUI_CBRANCH => {
                    // A branch inside the instruction (`l.cmov`) skips a write at most.
                    if let Some(to) = ins.first().filter(|v| v.space.as_ref().is_some_and(|s| s.get_index() == code.get_index())) {
                        todo.push((to.offset, low));
                        falls &= *opc == OpCode::CPUI_CBRANCH;
                    }
                }
                _ => {}
            }
            if out.as_ref().is_some_and(|o| is(o, lo)) {
                low = Low::Unread;
            }
        }
        if falls {
            todo.push((at + insn.len.max(1), low));
        }
    }
    returns.values().any(|&low| low == Low::Unread)
}
