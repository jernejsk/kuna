//! (kuna) Entry into an ARCompact instruction at a zero-overhead loop's end.
//!
//! `lp` sets LP_START and LP_END. When an instruction runs on into LP_END, the
//! core counts LP_COUNT down and goes back to LP_START unless it reached zero.
//! The language states the test as the first operations of the instruction at
//! LP_END. A branch to LP_END makes no test: gcc lets the path that skips the
//! loop, whose LP_COUNT holds anything, join there. So a branch or a jump table
//! row enters the instruction behind the test, and only the instruction laid out
//! before it, a skip inside that instruction included, runs the test.

use kuna_num::opcodes::OpCode;
use kuna_num::pcoderaw::VarnodeData;

use crate::architecture::Architecture;
use crate::context::OpId;
use crate::funcdata::Funcdata;

/// The loop counter of a language whose instructions begin with the test.
pub(crate) fn counter(arch: &Architecture) -> Option<VarnodeData> {
    arch.archid.starts_with("ARCompact:").then(|| arch.translate().get_register_data("lp_count").ok()).flatten()
}

/// The branch back that ends the loop test beginning at `first`, the first
/// operation of an instruction. No instruction of its own both writes the
/// counter first and branches.
pub(crate) fn branch_back(data: &Funcdata, first: OpId, counter: &VarnodeData) -> Option<OpId> {
    let is_counter = |vn| {
        data.vbank().get(vn).is_some_and(|v| {
            v.get_size() as u32 == counter.size
                && v.get_offset() == counter.offset
                && counter.space.as_ref().is_some_and(|space| space.get_index() == v.get_space().get_index())
        })
    };
    let op = data.obank().get(first)?;
    if !matches!(op.code(), OpCode::CPUI_INT_ADD | OpCode::CPUI_INT_SUB)
        || !op.get_out().is_some_and(is_counter)
        || !op.get_in(0).is_some_and(is_counter)
    {
        return None;
    }
    let mut at = first;
    for _ in 0..2 {
        at = data.obank().dead_next(at)?;
        let op = data.obank().get(at)?;
        if op.is_instruction_start() {
            return None;
        }
        if op.code() == OpCode::CPUI_CBRANCH {
            return Some(at);
        }
    }
    None
}
