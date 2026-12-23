//! (kuna) An argument register that is certain ends no list for the empty ones before it.
//!
//! `forceInactiveChain` drops an active trial behind more than two empty slots, since a
//! register far from the others is more likely left over than an argument. In
//!
//! ```text
//!   void m(unsigned a, unsigned b, S *p) { p->d = k(a, b, p, a + 7); }
//!     add r3,r0,#7; bl k
//! ```
//!
//! nothing sets `r0` to `r2`, because `m` was called with the same values there, and the
//! call printed as `k(a0)` or `k()`. The trial for `r3` keeps its place, and the slots
//! before it are filled, when the callee's own code reads the register, or, for a callee
//! that is not there to ask, when every register before it still holds what the function
//! was called with. A value read from a device and dropped is not one that was set.

use kuna_base::address::Address;
use kuna_base::space::spacetype;
use kuna_num::opcodes::OpCode;

use crate::fspec::FuncCallSpecs;
use crate::funcdata::Funcdata;

/// The registers of `fc`'s active trials that no empty slot before them speaks against.
pub fn sure_registers(data: &Funcdata, fc: &FuncCallSpecs) -> Vec<Address> {
    if !fc.proto().has_model() || fc.is_input_locked() {
        return Vec::new();
    }
    let registers = crate::p4_calls::kuna_passthrough::general_arg_registers(fc.proto().model());
    let active = fc.active_input();
    let trials = || (0..active.get_num_trials()).map(|i| active.get_trial(i));
    let trial_at = |at: &Address| trials().find(|trial| trial.get_address() == at);
    let Some(call) = data.obank().get(fc.get_op()) else { return Vec::new() };
    let value = |slot| call.get_in(slot).and_then(|vn| data.vbank().get(vn));
    // With an earlier call, a register no op of the function touches holds that call's leftovers.
    let first_call = (0..data.num_calls()).all(|i| {
        data.obank().get(data.get_call_specs(i).get_op()).is_none_or(|other| {
            other.get_addr().get_offset() >= call.get_addr().get_offset()
        })
    });
    let callee = data.kuna_callee_entry_dead(fc.get_entry_address());
    let mut own = true;
    let mut sure = Vec::new();
    for (at, size) in &registers {
        let trial = trial_at(at);
        if let Some(trial) = trial.filter(|trial| trial.is_active()) {
            let read = callee.is_some_and(|callee| callee.consumes_low_byte(at, *size));
            let set = value(trial.get_slot()).is_some_and(|vn| {
                vn.get_def().and_then(|def| data.obank().get(def)).is_some_and(|def| {
                    !matches!(def.code(), OpCode::CPUI_CALLOTHER | OpCode::CPUI_INDIRECT)
                })
            });
            if read || callee.is_none_or(|callee| !callee.answers()) && own && set {
                sure.push(at.clone());
            }
            continue;
        }
        own &= match trial {
            Some(trial) => value(trial.get_slot()).is_some_and(|vn| {
                vn.is_input() && vn.get_space().get_type() == spacetype::IPTR_PROCESSOR && vn.get_addr() == at
            }),
            None => first_call,
        };
    }
    sure
}

/// Does the caller of `fc` put something in the first stack-argument slot? On a target
/// that stores registers there, one the function was called with counts when only the
/// call reads it: a spilled register is read again.
pub fn stores_stack_argument(data: &Funcdata, fc: &FuncCallSpecs) -> bool {
    if data.kuna_passthrough_stack_arg_calls().contains(&fc.get_op()) {
        return true;
    }
    let active = fc.active_input();
    let stack = (0..active.get_num_trials()).map(|i| active.get_trial(i)).filter(|trial| {
        trial.get_address().get_space().is_some_and(|space| space.get_type() == spacetype::IPTR_SPACEBASE)
    });
    data.get_arch().stack_args_from_registers
        && stack.min_by_key(|trial| trial.get_address().get_offset()).is_some_and(|first| {
            first.is_active()
                && data.obank().get(fc.get_op()).and_then(|call| call.get_in(first.get_slot())).is_some_and(|vn| {
                    let copied = data.vbank().get(vn).and_then(|vn| vn.get_def()).and_then(|def| data.obank().get(def));
                    copied.filter(|op| op.code() == OpCode::CPUI_COPY).and_then(|op| op.get_in(0)).is_some_and(|from| {
                        data.vbank().get(from).is_some_and(|from| {
                            from.is_input() && from.get_space().get_type() == spacetype::IPTR_PROCESSOR
                        })
                    })
                })
        })
}
