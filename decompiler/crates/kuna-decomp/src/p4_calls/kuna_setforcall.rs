//! (kuna) A register that is written for a call is an argument of it.
//!
//! ```text
//!   add r1,r1,r1,lsl #2 ; str r1,[r0,#4] ; mov r0,r1 ; b take      p[1] = v; take(v);
//! ```
//!
//! The scoring looks at what else a value is used for, and `v` is stored too, so the
//! call printed as `take()`. The instructions say more: `r0` is written, nothing reads it
//! again, and the call destroys it. No compiler writes a register for nothing. Nor does
//! one move a value out of the way for nothing:
//!
//! ```text
//!   mov r3,r0 ; add r0,r1,r1,lsl #2 ; str r0,[r3,#4] ; b take
//! ```
//!
//! needs `r0` for the call, although the store reads it. The
//! registers are found before heritage ([`registers`]), where the move is still there, and
//! count when the scoring is done, for a callee that is not in the image. One that is can
//! leave the register alone for a later reader (gcc's `-fipa-ra`), and its code answers.

use kuna_base::address::Address;
use kuna_num::opcodes::OpCode;

use crate::context::OpId;
use crate::fspec::FuncCallSpecs;
use crate::funcdata::Funcdata;
use crate::varnode::Varnode;

const MAX_OPS: usize = 64;

/// The argument registers whose last write before `call`, in its block and after any call
/// before it, no other instruction reads, or that held a value moved away for that write.
pub fn registers(data: &Funcdata, call: OpId) -> Vec<Address> {
    let Some(at) = data.obank().get(call).map(|op| op.get_addr().clone()) else { return Vec::new() };
    let Some(proto) = data.get_call_specs_index(call).map(|i| data.get_call_specs(i).proto()).filter(|proto| proto.has_model()) else {
        return Vec::new();
    };
    // Each register, and the instruction that reads it later when there is just one.
    let mut open: Vec<(Address, i32, Option<Address>, bool)> = crate::p4_calls::kuna_passthrough::general_arg_registers(proto.model())
        .into_iter()
        .map(|(register, size)| (register, size, None, false))
        .collect();
    let overlaps = |vn: &Varnode, register: &Address, size: i32| {
        register.get_space().is_some_and(|space| space.get_index() == vn.get_space().get_index())
            && vn.get_offset() < register.get_offset() + size as u64
            && register.get_offset() < vn.get_offset() + vn.get_size() as u64
    };
    let mut set = Vec::new();
    // Written, but read as well: what stood there before may have been moved away.
    let mut taken_over: Vec<(Address, i32, Address)> = Vec::new();
    let mut cur = data.op_previous_op(call);
    for _ in 0..MAX_OPS {
        let Some(op) = cur.and_then(|id| data.obank().get(id)) else { break };
        if matches!(op.code(), OpCode::CPUI_CALL | OpCode::CPUI_CALLIND | OpCode::CPUI_CALLOTHER) || open.is_empty() && taken_over.is_empty() {
            break;
        }
        if let Some(out) = op.get_out().and_then(|vn| data.vbank().get(vn)) {
            let moved = (op.code() == OpCode::CPUI_COPY && out.get_space().get_name() == "register")
                .then(|| data.vbank().get(op.get_in(0)?))
                .flatten();
            taken_over.retain(|(register, size, writer)| {
                // `lea edi,[rsi]` writes `edi` and then all of `rdi`.
                if writer == op.get_addr() {
                    return true;
                }
                if moved.is_some_and(|from| from.get_addr() == register && from.get_size() == *size) && !overlaps(out, register, *size) {
                    set.push(register.clone());
                    return false;
                }
                !overlaps(out, register, *size)
            });
            open.retain(|(register, size, reader, shared)| {
                if !overlaps(out, register, *size) {
                    return true;
                }
                // The flags of an instruction are worked out from what it wrote.
                if !shared && reader.as_ref().is_none_or(|reader| reader == op.get_addr()) && op.get_addr() != &at {
                    set.push(register.clone());
                } else if op.get_addr() != &at {
                    taken_over.push((register.clone(), *size, op.get_addr().clone()));
                }
                false
            });
        }
        for vn in (0..op.num_input()).filter_map(|i| data.vbank().get(op.get_in(i)?)) {
            for (register, size, reader, shared) in &mut open {
                if overlaps(vn, register, *size) {
                    *shared |= reader.as_ref().is_some_and(|reader| reader != op.get_addr());
                    *reader = Some(op.get_addr().clone());
                }
            }
        }
        cur = cur.and_then(|id| data.op_previous_op(id));
    }
    set
}

/// Make the trials of those registers count.
pub fn activate(data: &Funcdata, fc: &mut FuncCallSpecs) {
    let set = data.kuna_set_for_call(fc.get_op()).to_vec();
    if set.is_empty()
        || fc.is_input_locked()
        || fc.is_dotdotdot()
        || !fc.get_entry_address().is_invalid() && data.get_arch().get_load_image_value(fc.get_entry_address(), 1).is_ok()
    {
        return;
    }
    let active = fc.get_active_input();
    for i in 0..active.get_num_trials() {
        let trial = active.get_trial_mut(i);
        if !trial.is_active() && !trial.is_unref() && trial.get_slot() > 0 && set.contains(trial.get_address()) {
            trial.mark_active();
        }
    }
}
