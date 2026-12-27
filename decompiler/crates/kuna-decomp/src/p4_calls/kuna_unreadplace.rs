//! (kuna) A parameter that the callee never reads keeps its place in a call.
//!
//! clang does not set the register of such a parameter: `h(anything, b)` is
//! `mov %ebx,%esi; call h`. What stood in `rdi` was a leftover of the call before, so the
//! first argument was dropped and `b` was printed as the first one, `h(b)`. A gap in front
//! of other registers could drop those as well, `g()`.
//!
//! The callee's recovered list names the places. A register in front of an argument that
//! the caller does pass, and that the callee's whole body never takes, passes a zero. So does
//! one that the callee's finished body does not use.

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
    let Some(stated) = data.kuna_protoorder_types(&entry) else { return };
    // A big-endian register holds a narrow parameter in its last bytes: `char` in `r4` is at `r4+3`.
    let trial_at = |fc: &FuncCallSpecs, at: &Address, size: int4| {
        let trials = || (0..fc.active_input().get_num_trials()).map(|i| (i, fc.active_input().get_trial(i)));
        let last = |trial: &crate::fspec::ParamTrial| at.is_big_endian() && !trial.get_address().is_invalid()
            && trial.get_address().justified_contain(trial.get_size(), at, size, false) == 0;
        trials().find(|(_, trial)| trial.get_address() == at).or_else(|| trials().find(|(_, trial)| last(trial))).map(|(i, _)| i)
    };
    // Each place to fill: its trial if there is one, and whether the callee reads it.
    let mut gaps: Vec<(Address, Option<int4>, bool)> = Vec::new();
    let mut taken: Vec<(Address, Option<int4>, bool)> = Vec::new();
    let mut held_slots = std::collections::BTreeSet::new();
    // What a variadic function saves is a parameter only by the format it was called with.
    let saves = data.kuna_callee_entry_dead(&entry).is_some_and(|callee| {
        let registers = if fc.proto().has_model() { crate::p4_calls::kuna_passthrough::general_arg_registers(fc.proto().model()) } else { Vec::new() };
        crate::p4_calls::kuna_calleereadarg::saves_the_rest(callee, &registers)
    });
    let on_stack = |at: &Address| at.get_space().is_some_and(|space| space.get_type() == kuna_base::space::spacetype::IPTR_SPACEBASE);
    for (at, size, _) in &stated.inputs {
        if saves && on_stack(at) || !stated.arity_sound && stated.spilled.contains(at) {
            break;
        }
        let found = trial_at(fc, at, *size);
        let home = &found.map_or_else(|| at.clone(), |i| fc.active_input().get_trial(i).get_address().clone());
        if let Some(trial) = found.map(|i| fc.active_input().get_trial(i)) {
            if trial.is_active() || trial.is_forwarded() {
                taken.append(&mut gaps);
                continue;
            }
        }
        // On every path of the whole body, and of the callees it hands the register to.
        // Or takes no more than the upper part of, which is a leftover: `movsbw %al,%cx` and a read
        // of all of `ecx`.
        let upper = !at.is_big_endian() && data.kuna_callee_entry_dead(&entry).is_some_and(|callee| callee.answers() && !callee.reads_low_byte(at, *size, true, true) && callee.writes_before_leaving(at, 1));
        // Without a trial of its own the place may be covered by a wider one, as the halves of a
        // pushed 8-byte value are. And in front of an argument the function was given, it was given too.
        let given = |i: int4| data.obank().get(fc.get_op())?.get_in(fc.active_input().get_trial(i).get_slot()).and_then(|vn| data.vbank().get(vn));
        let vacant = || {
            let trials = || (0..fc.active_input().get_num_trials()).map(|i| fc.active_input().get_trial(i));
            let behind = stated.inputs.iter().skip_while(|(place, _, _)| place != at).skip(1);
            !trials().any(|trial| crate::p4_calls::kuna_entryreads::overlaps(&[(trial.get_address().clone(), trial.get_size())], at, *size))
                && !behind.filter_map(|(place, size, _)| Some((place, trial_at(fc, place, *size)?))).any(|(place, i)| given(i).is_some_and(|vn| vn.is_input() && vn.get_addr() == place))
        };
        // A register that is the result too is read where a path returns it as it came:
        // `id(x)` is a bare return. The finished body names it as a parameter it uses.
        let returned = !stated.unread.contains(at) && fc.proto().model().possible_output_param(at, *size);
        if !returned && never_taken(data, &entry, at, *size) || (!returned && upper || stated.unread.contains(at)) && (found.is_some() || vacant()) {
            gaps.push((at.clone(), found, false));
            continue;
        }
        // Written by the caller, and read by the callee: other uses of the value are no
        // reason against the argument.
        let written = found.map(|i| fc.active_input().get_trial(i)).filter(|trial| !trial.is_unref() && trial.get_slot() > 0).is_some_and(|trial| {
            data.obank().get(fc.get_op()).and_then(|call| call.get_in(trial.get_slot())).and_then(|vn| data.vbank().get(vn)).is_some_and(|vn| set(data, vn, home) || vn.is_constant() && !trial.is_definitely_not_used() || passed_elsewhere(data, fc, vn, home) || vn.is_input() && vn.get_addr() == home && (own_parameter(data, vn) || moved_to_call(data, vn, home)) || data.kuna_cleared_for(fc.get_op(), home))
        });
        // A list that fills the registers may be a variadic's, which stores them all.
        // A slot that the caller filled and the callee computes with is an argument, however many
        // more the callee may have. One that it did not fill holds what an earlier call was handed.
        let own = || found.and_then(given).is_some_and(|vn| vn.is_input());
        if on_stack(at) && !data.kuna_stack_arg_stores().covers(fc.get_op(), at.get_offset() as i64, *size) && !own() {
            break;
        }
        let pushed = on_stack(at) && stated.computed.contains(at);
        // gcc -Os reserves stack with `push {r0, r1, r4, lr}`, whatever `r1` holds.
        let stacked = data.kuna_callee_entry_dead(&entry).is_some_and(|callee| callee.stores_below_another(at, *size));
        let computes = pushed || stated.arity_sound || stated.computed.contains(at) || data.kuna_callee_entry_dead(&entry).is_some_and(|callee| callee.consumes_low_byte(at, *size));
        let reads = returned && !stacked || computes && (pushed || crate::p4_calls::kuna_entryreads::callee_takes(data, &entry, at, *size, true)
            || stated.computed.contains(at) || stated.arity_sound && (stated.idle.contains(at) && !stacked || crate::p4_calls::kuna_entryreads::overlaps(&stated.reads, at, *size)));
        if !written || !reads {
            break;
        }
        if pushed {
            held_slots.insert(at.get_offset());
        }
        taken.append(&mut gaps);
        taken.push((at.clone(), found, true));
    }
    // The definition has the unread parameters behind the last argument as well. A call that
    // passes nothing, such as a plain jump, stays as it is.
    let passes = !taken.is_empty() || (0..fc.active_input().get_num_trials()).any(|i| fc.active_input().get_trial(i).is_active());
    if passes && !gaps.is_empty() && stated.inputs.last().map(|(at, _, _)| at) == gaps.last().map(|(at, _, _)| at) {
        taken.append(&mut gaps);
    }
    retire_later(fc, data, stated, &entry, !taken.is_empty());
    let widths: Vec<(Address, int4)> = stated.inputs.iter().map(|(at, size, _)| (at.clone(), *size)).collect();
    if !held_slots.is_empty() {
        data.kuna_held_slots.entry(fc.get_op()).or_default().extend(held_slots);
    }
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
            fc.get_active_input().get_trial_mut(last).mark_passed();
            continue;
        };
        let (slot, size) = {
            let trial = fc.active_input().get_trial(i);
            (trial.get_slot(), trial.get_size())
        };
        let held = data.obank().get(op).and_then(|call| call.get_in(slot)).and_then(|vn| data.vbank().get(vn));
        // `bl get; b f` where `f` leaves `r0` alone up to a call of something unknown: the result
        // may be meant for that.
        let handed = || !never_taken(data, &entry, &at, size)
            && crate::p4_calls::kuna_passthrough::fed_result(data, op).is_some_and(|(result, _)| result == at);
        if !reads && !held.is_some_and(|vn| vn.is_input() || meant(data, vn)) && !handed() {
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
        trial.mark_passed();
    }
}

/// Is `vn` a register as the function was given it, or a copy kept on the stack?
fn holds_given<'a>(data: &'a Funcdata, mut vn: &'a crate::varnode::Varnode) -> bool {
    use kuna_num::opcodes::OpCode::*;
    for _ in 0..8 {
        if vn.is_input() {
            return vn.get_space().get_type() == kuna_base::space::spacetype::IPTR_PROCESSOR;
        }
        let def = vn.get_def().and_then(|def| data.obank().get(def)).filter(|def| matches!(def.code(), CPUI_COPY | CPUI_INDIRECT) && !def.is_indirect_creation());
        let Some(from) = def.and_then(|def| def.get_in(0)).and_then(|vn| data.vbank().get(vn)) else { return false };
        vn = from;
    }
    false
}

/// Retire the registers behind the parameters `stated` that hold something for another reader:
/// gcc loads `printf`'s registers ahead of a call in one of its arguments, whose callee
/// leaves them alone. With the first argument in place they would follow it. One that only
/// this call reads was meant for it.
fn retire_later(fc: &mut FuncCallSpecs, data: &Funcdata, stated: &crate::kuna_protoorder::RecoveredTypes, entry: &Address, restored: bool) {
    // Without register arguments, `push %ecx` passes one.
    let registers = fc.proto().model().input().get_entry().iter().any(|entry| {
        entry.get_type() == crate::dtype::type_class::TYPECLASS_GENERAL && entry.get_space().get_type() == kuna_base::space::spacetype::IPTR_PROCESSOR
    });
    for i in 0..fc.active_input().get_num_trials() {
        let trial = fc.active_input().get_trial(i);
        let (at, size) = (trial.get_address(), trial.get_size());
        let kind = at.get_space().map(|space| space.get_type());
        let listed = stated.inputs.iter().any(|(place, width, _)| crate::p4_calls::kuna_entryreads::overlaps(&[(place.clone(), *width)], at, size));
        let vn = Some(trial.get_slot()).filter(|&slot| slot > 0).and_then(|slot| data.obank().get(fc.get_op())?.get_in(slot)).and_then(|vn| data.vbank().get(vn));
        // `push {r3, lr}` aligns the stack with what the function was given.
        let pad = registers && kind == Some(kuna_base::space::spacetype::IPTR_SPACEBASE)
            && vn.is_some_and(|vn| holds_given(data, vn));
        let elsewhere = restored && stated.arity_sound && kind == Some(kuna_base::space::spacetype::IPTR_PROCESSOR) && vn
            .is_some_and(|vn| vn.descend_iter().any(|reader| reader != fc.get_op() && data.obank().get(reader).is_some_and(|op| !op.is_dead())));
        // What `cnt v0.8b; addv b0` left in a vector register is no `double` for the next call.
        let vector = || !listed && never_taken(data, entry, at, size) && fc.proto().model().input().get_entry().iter().any(|entry| {
            entry.get_type() == crate::dtype::type_class::TYPECLASS_FLOAT && entry.justified_contain(at, size) >= 0
        });
        // Nor is the table entry of a switch in front of the call: `ldrb r3,[ip,r3]; add pc,pc,r3,lsl #2`.
        let entry_left = || {
            let held = Some(trial.get_slot()).filter(|&slot| slot > 0).and_then(|slot| data.obank().get(fc.get_op())?.get_in(slot));
            never_taken(data, entry, at, size) && held.is_some_and(|vn| crate::p4_calls::kuna_returnuncomputed::jumped_through(data, vn))
        };
        if trial.is_active() && !listed && (elsewhere || pad || vector() || entry_left()) {
            fc.get_active_input().get_trial_mut(i).mark_no_use();
        }
    }
}

/// Does neither the callee at `entry` nor any callee it hands `[at, at+size)` to take it?
pub(crate) fn never_taken(data: &Funcdata, entry: &Address, at: &Address, size: int4) -> bool {
    let key = entry.get_space().zip(at.get_space()).map(|(code, space)| (code.get_index(), entry.get_offset(), (space.get_index(), at.get_offset(), size)));
    data.kuna_callee_entry_dead(entry).is_some_and(|callee| callee.is_complete() && callee.never_takes(at, size))
        || key.is_some_and(|key| data.kuna_argkeep_unread(&key))
}

/// Does the call `fc` pass `vn`, what the function was given at `at`, in another place too?
/// `mov r2,r3; bl f` with `r3` left in place: the function has that parameter.
fn passed_elsewhere(data: &Funcdata, fc: &FuncCallSpecs, vn: &crate::varnode::Varnode, at: &Address) -> bool {
    let given = |vn: &crate::varnode::Varnode| vn.is_input() && vn.get_addr() == at;
    given(vn) && (0..fc.active_input().get_num_trials()).map(|i| fc.active_input().get_trial(i)).any(|trial| {
        trial.get_address() != at && trial.get_slot() > 0
            && data.obank().get(fc.get_op()).and_then(|call| call.get_in(trial.get_slot())).and_then(|vn| data.vbank().get(vn)).is_some_and(given)
    })
}

/// Did the function set `vn` on every path that leads here? What a register held when the
/// function started, or what a call left in it, is no argument.
fn set(data: &Funcdata, vn: &crate::varnode::Varnode, at: &Address) -> bool {
    use kuna_num::opcodes::OpCode::*;
    let (mut work, mut seen) = (vec![vn], Vec::new());
    while let Some(vn) = work.pop() {
        if vn.is_constant() {
            // A value that nothing seemed to read was replaced by zero.
            if vn.get_offset() == 0 {
                return false;
            }
            continue;
        }
        if vn.is_input() {
            if vn.get_addr() == at && !own_parameter(data, vn) {
                return false;
            }
            continue;
        }
        let Some(def) = vn.get_def().filter(|def| !seen.contains(def)) else { continue };
        seen.push(def);
        let Some(op) = data.obank().get(def) else { return false };
        match op.code() {
            CPUI_MULTIEQUAL | CPUI_COPY => {
                if seen.len() > 32 {
                    return false;
                }
                work.extend((0..op.num_input()).filter_map(|slot| op.get_in(slot)).filter_map(|vn| data.vbank().get(vn)));
            }
            CPUI_INDIRECT if !op.is_indirect_creation() => work.extend(op.get_in(0).and_then(|vn| data.vbank().get(vn))),
            CPUI_INDIRECT | CPUI_CALL | CPUI_CALLIND | CPUI_CALLOTHER => {
                if !op.is_call() && !moved_result(data, vn, at) {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

/// Does the function compute with `vn`, a register it was given, besides passing it on? Then
/// it is a parameter of its own.
fn own_parameter(data: &Funcdata, vn: &crate::varnode::Varnode) -> bool {
    use kuna_num::opcodes::OpCode::*;
    vn.descend_iter().filter_map(|reader| data.obank().get(reader)).any(|reader| {
        !reader.is_dead() && !reader.is_call() && !matches!(reader.code(), CPUI_INDIRECT | CPUI_MULTIEQUAL | CPUI_COPY | CPUI_STORE | CPUI_PIECE | CPUI_RETURN)
    })
}

/// Does the function pass `vn`, what it was given at `at`, to some call in another register?
fn moved_to_call(data: &Funcdata, vn: &crate::varnode::Varnode, at: &Address) -> bool {
    vn.descend_iter().any(|reader| {
        let Some(call) = data.obank().get(reader).filter(|call| !call.is_dead() && call.is_call()) else { return false };
        let Some(fc) = data.get_call_specs_index(reader).map(|i| data.get_call_specs(i)) else { return false };
        (1..call.num_input()).filter(|&slot| call.get_in(slot).and_then(|read| data.vbank().get(read)).is_some_and(|read| std::ptr::eq(read, vn))).any(|slot| {
            let trials = fc.active_input();
            let open = (0..trials.get_num_trials()).map(|i| trials.get_trial(i)).find(|trial| trial.get_slot() == slot).map(|trial| trial.get_address().clone());
            open.or_else(|| fc.final_input_storage().get(slot as usize - 1).map(|(place, _)| place.clone())).is_some_and(|place| place != *at)
        })
    })
}

/// Is `vn` the result of a call that the function moved to `at`: `bl f; mov r1,r0`?
fn moved_result(data: &Funcdata, vn: &crate::varnode::Varnode, at: &Address) -> bool {
    vn.get_def().and_then(|def| data.obank().get(def)).is_some_and(|def| {
        (def.is_call() || def.is_indirect_creation()) && vn.get_addr() != at
    })
}

/// Does `vn` hold something the function made, and no leftover of a call?
fn meant(data: &Funcdata, vn: &crate::varnode::Varnode) -> bool {
    use kuna_num::opcodes::OpCode::*;
    vn.get_def().and_then(|def| data.obank().get(def)).is_some_and(|def| !matches!(def.code(), CPUI_INDIRECT | CPUI_MULTIEQUAL))
}
