//! (kuna) A call's result that heritage cut into three pieces or more is one result.
//!
//! `idiv %cx; mov %al, (m)` writes `ax` and `al` of a register that a call's result stands in
//! elsewhere, and heritage gives each call an `al`, an `ah` and an upper half. The result is
//! built from one piece or two (`buildOutputFromTrials`), so each piece became a variable that
//! nothing sets: `CONCAT22(v11,CONCAT11(v7,v3))`.
//!
//! The pieces are cut out of one whole before the result is chosen.

use kuna_base::types::int4;
use kuna_num::opcodes::OpCode;

use crate::context::{OpId, VarnodeId};
use crate::fspec::FuncCallSpecs;
use crate::funcdata::Funcdata;

/// Join the pieces in front of `fc`'s call that fill the low end of its result register.
pub fn join_pieces(fc: &FuncCallSpecs, data: &mut Funcdata) {
    if !fc.proto().has_model() {
        return;
    }
    let call = fc.get_op();
    // The place of each piece that is a trial, with its INDIRECT.
    let mut pieces: Vec<(u64, int4, OpId, VarnodeId)> = Vec::new();
    let mut register = None;
    let mut before = data.op_previous_op(call);
    while let Some(id) = before {
        let Some(op) = data.obank().get(id).filter(|op| op.code() == OpCode::CPUI_INDIRECT) else { break };
        before = data.op_previous_op(id);
        let Some((out, vn)) = op.get_out().filter(|_| op.is_indirect_creation()).and_then(|out| Some((out, data.vbank().get(out)?))) else { continue };
        let end = vn.get_offset() + vn.get_size() as u64;
        // The first general register: `rax`.
        let Some(entry) = fc.proto().model().output().get_entry().iter().find(|entry| entry.get_type() == crate::dtype::type_class::TYPECLASS_GENERAL) else { return };
        let base = entry.get_base();
        if vn.get_addr().is_big_endian() || entry.get_space().get_index() != vn.get_space().get_index()
            || vn.get_offset() < base || end > base + entry.get_size() as u64
        {
            continue;
        }
        if vn.get_offset() == base {
            register = Some(vn.get_addr().clone());
        }
        pieces.push((vn.get_offset(), vn.get_size(), id, out));
    }
    let Some(at) = register.filter(|_| pieces.len() > 2) else { return };
    pieces.sort_unstable_by_key(|piece| piece.0);
    let mut end = at.get_offset();
    for &(offset, size, ..) in &pieces {
        if offset != end {
            return;
        }
        end += size as u64;
    }
    let size = (end - at.get_offset()) as int4;
    if !matches!(size, 4 | 8) {
        return;
    }
    let created = data.new_indirect_creation(call, &at, size, true);
    let Some(whole) = data.obank().get(created).and_then(|op| op.get_out()) else { return };
    let pc = data.obank().get(call).map(|op| op.get_addr().clone());
    let Some(pc) = pc else { return };
    for (offset, _, piece, out) in pieces {
        data.op_unset_output(piece);
        data.op_destroy(piece);
        let cut = data.new_op(2, pc.clone());
        data.op_set_opcode(cut, crate::typeop::seam_type_op_for(OpCode::CPUI_SUBPIECE));
        let low = data.new_constant(4, offset - at.get_offset());
        let set = data.op_set_input(cut, whole, 0).and_then(|()| data.op_set_input(cut, low, 1)).and_then(|()| data.op_set_output(cut, out));
        debug_assert!(set.is_ok());
        data.op_insert_after(cut, call);
    }
}
