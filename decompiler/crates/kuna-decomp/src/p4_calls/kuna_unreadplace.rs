//! (kuna) A parameter that the callee never reads keeps its place in a call.
//!
//! clang does not set the register of such a parameter: `h(anything, b)` is
//! `mov %ebx,%esi; call h`. What stood in `rdi` was a leftover of the call before, so the
//! first argument was dropped and `b` was printed as the first one, `h(b)`. A gap in front
//! of other registers could drop those as well, `g()`.
//!
//! The callee's recovered list names the places. A register in front of an argument that
//! the caller does pass, and that the callee's whole body never takes, passes a zero.

use kuna_base::address::Address;
use kuna_base::types::int4;

use crate::fspec::FuncCallSpecs;
use crate::funcdata::Funcdata;

/// Give a zero to each unread parameter of the callee of `fc` that has no argument and
/// stands in front of one. Runs before the trials become the argument list.
pub fn hold(fc: &mut FuncCallSpecs, data: &mut Funcdata) {
    let entry = fc.get_entry_address().clone();
    if !fc.proto().has_model() || fc.is_dotdotdot() || fc.proto().is_input_locked() || entry.is_invalid() {
        return;
    }
    let Some(stated) = data.kuna_protoorder_types(&entry).filter(|stated| stated.arity_sound) else { return };
    let trial_at = |fc: &FuncCallSpecs, at: &Address| {
        (0..fc.active_input().get_num_trials()).find(|&i| fc.active_input().get_trial(i).get_address() == at)
    };
    // A list that fills the registers is no claim about their number.
    let sure = stated.inputs.len() < crate::p4_calls::kuna_passthrough::general_arg_registers(fc.proto().model()).len();
    // Each place to fill: its trial if there is one, and whether the callee reads it.
    let mut gaps: Vec<(Address, Option<int4>, bool)> = Vec::new();
    let mut taken: Vec<(Address, Option<int4>, bool)> = Vec::new();
    for (at, size, _) in &stated.inputs {
        let found = trial_at(fc, at);
        if let Some(trial) = found.map(|i| fc.active_input().get_trial(i)) {
            if trial.is_active() || trial.is_forwarded() {
                taken.append(&mut gaps);
                continue;
            }
        }
        // On every path of the whole body.
        if sure && data.kuna_callee_entry_dead(&entry).is_some_and(|callee| callee.is_complete() && callee.never_takes(at, *size)) {
            gaps.push((at.clone(), found, false));
            continue;
        }
        // Written by the caller, and read by the callee: other uses of the value are no
        // reason against the argument.
        let written = found.map(|i| fc.active_input().get_trial(i)).filter(|trial| !trial.is_unref() && trial.get_slot() > 0).is_some_and(|trial| {
            data.obank().get(fc.get_op()).and_then(|call| call.get_in(trial.get_slot())).and_then(|vn| data.vbank().get(vn)).is_some_and(|vn| {
                !vn.is_constant() && if vn.is_input() { vn.get_addr() != at } else { computed(data, vn) || moved_result(data, vn, at) }
            })
        });
        if !written || !crate::p4_calls::kuna_entryreads::callee_takes(data, &entry, at, *size, true) {
            break;
        }
        taken.append(&mut gaps);
        taken.push((at.clone(), found, true));
    }
    let widths: Vec<(Address, int4)> = stated.inputs.iter().map(|(at, size, _)| (at.clone(), *size)).collect();
    for (at, trial, reads) in taken {
        let op = fc.get_op();
        let Some(i) = trial else {
            // The caller never mentions the register.
            let Some(slot) = data.obank().get(op).map(|call| call.num_input()) else { return };
            let width = widths.iter().find(|(place, _)| *place == at).map_or(1, |(_, width)| *width);
            let zero = data.new_constant(width, 0);
            if data.op_insert_input(op, zero, slot).is_err() {
                return;
            }
            fc.get_active_input().register_trial(&at, width);
            let last = fc.active_input().get_num_trials() - 1;
            fc.get_active_input().get_trial_mut(last).mark_active();
            continue;
        };
        let (slot, size) = {
            let trial = fc.active_input().get_trial(i);
            (trial.get_slot(), trial.get_size())
        };
        let held = data.obank().get(op).and_then(|call| call.get_in(slot)).and_then(|vn| data.vbank().get(vn));
        if !reads && !held.is_some_and(|vn| vn.is_input() || meant(data, vn)) {
            let zero = data.new_constant(size, 0);
            if data.op_set_input(op, zero, slot).is_err() {
                continue;
            }
        }
        // No wider than the callee's parameter.
        let width = widths.iter().find(|(place, _)| *place == at).map_or(size, |(_, width)| *width);
        let trial = fc.get_active_input().get_trial_mut(i);
        if width < size && !at.is_big_endian() {
            trial.set_address(at, width);
        }
        trial.mark_active();
    }
}

/// Is `vn` the result of a call that the function moved to `at`: `bl f; mov r1,r0`?
fn moved_result(data: &Funcdata, vn: &crate::varnode::Varnode, at: &Address) -> bool {
    vn.get_def().and_then(|def| data.obank().get(def)).is_some_and(|def| {
        (def.is_call() || def.is_indirect_creation()) && vn.get_addr() != at
    })
}

/// Is `vn` the result of an instruction, and not of a call or of paths that join?
fn computed(data: &Funcdata, vn: &crate::varnode::Varnode) -> bool {
    use kuna_num::opcodes::OpCode::*;
    vn.get_def().and_then(|def| data.obank().get(def)).is_some_and(|def| {
        !matches!(def.code(), CPUI_INDIRECT | CPUI_MULTIEQUAL | CPUI_CALL | CPUI_CALLIND | CPUI_CALLOTHER)
    })
}

/// Does `vn` hold something the function made, and no leftover of a call?
fn meant(data: &Funcdata, vn: &crate::varnode::Varnode) -> bool {
    use kuna_num::opcodes::OpCode::*;
    vn.get_def().and_then(|def| data.obank().get(def)).is_some_and(|def| !matches!(def.code(), CPUI_INDIRECT | CPUI_MULTIEQUAL))
}
