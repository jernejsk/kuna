//! (kuna) Cut an argument to the byte its callee tests.
//!
//! A callee that does `uxtb r1,r1; cmp r1,#0` is recovered with a `bool` parameter. C
//! turns any argument but 0 into 1 for one, and the code looks at the low byte alone:
//! `k(a0 << 8)` passed true where the callee had tested 0. An argument that can hold more
//! than 0 or 1 is truncated before the call, and prints as `k((unsigned char)(a0 << 8))`.

use kuna_num::opcodes::OpCode;

use crate::context::{OpId, VarnodeId};
use crate::dtype::type_metatype;
use crate::funcdata::Funcdata;

/// Truncate the arguments of the finished lists; returns how many were cut.
pub fn cut_to_tested_byte(data: &mut Funcdata) -> i32 {
    let mut cuts: Vec<(usize, OpId, i32, VarnodeId)> = Vec::new();
    for at in 0..data.num_calls() {
        let fc = data.get_call_specs(at);
        let storage = fc.final_input_storage();
        let Some(call) = data.obank().get(fc.get_op()) else { continue };
        if fc.is_input_locked()
            || call.is_dead()
            || call.code() != OpCode::CPUI_CALL
            || call.num_input() as usize != storage.len() + 1
        {
            continue;
        }
        let Some(stated) = data.kuna_protoorder_types(fc.get_entry_address()) else { continue };
        for (slot, ((addr, width), (stated_at, size, ty))) in (1..).zip(storage.iter().zip(&stated.inputs)) {
            let Some(vn) = call.get_in(slot) else { continue };
            let wide = data.vbank().get(vn).is_some_and(|value| value.get_size() > 1 && value.get_nz_mask() > 1);
            // A big-endian register holds the byte at its end.
            let same = addr == stated_at || addr.is_big_endian() && addr.justified_contain(*width, stated_at, *size, false) == 0;
            if wide && *size == 1 && ty.get_metatype() == type_metatype::TYPE_BOOL && same {
                cuts.push((at as usize, fc.get_op(), slot, vn));
            }
        }
    }
    let mut count = 0;
    for (at, op, slot, vn) in cuts {
        let Some(low) = crate::p4_calls::kuna_passthrough::truncate_before(data, vn, 1, op) else { continue };
        if data.op_set_input(op, low, slot).is_err() {
            continue;
        }
        let ninputs = data.obank().get(op).map_or(0, |call| call.num_input());
        let spec = data.get_call_specs_mut(at as _);
        let mut storage = spec.final_input_storage().to_vec();
        let (at, width) = &mut storage[slot as usize - 1];
        if at.is_big_endian() {
            *at = &*at + (*width - 1) as i64;
        }
        *width = 1;
        spec.set_final_input_storage(storage);
        spec.note_trimmed_input(slot, 1, ninputs, true);
        count += 1;
    }
    count
}
