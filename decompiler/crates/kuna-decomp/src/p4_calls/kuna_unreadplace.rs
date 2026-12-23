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
    let places: Vec<Address> = stated.inputs.iter().map(|(at, _, _)| at.clone()).collect();
    let trial_at = |fc: &FuncCallSpecs, at: &Address| {
        (0..fc.active_input().get_num_trials()).find(|&i| fc.active_input().get_trial(i).get_address() == at)
    };
    let passed = |fc: &FuncCallSpecs, at: &Address| {
        trial_at(fc, at).is_some_and(|i| fc.active_input().get_trial(i).is_active())
    };
    let Some(last) = places.iter().rposition(|at| passed(fc, at)) else { return };
    let gaps: Vec<(int4, int4)> = {
        let Some(callee) = data.kuna_callee_entry_dead(&entry).filter(|callee| callee.is_complete()) else { return };
        places[..last]
            .iter()
            .filter_map(|at| trial_at(fc, at))
            .filter(|&i| {
                let trial = fc.active_input().get_trial(i);
                // The caller's own parameter, left in place, is passed on as such.
                let own = data.obank().get(fc.get_op()).and_then(|call| call.get_in(trial.get_slot())).and_then(|vn| data.vbank().get(vn)).is_some_and(|vn| vn.is_input());
                !own && !trial.is_active() && !trial.is_unref() && trial.get_slot() > 0 && callee.never_takes(trial.get_address(), trial.get_size())
            })
            .map(|i| (i, fc.active_input().get_trial(i).get_size()))
            .collect()
    };
    for (i, size) in gaps {
        let zero = data.new_constant(size, 0);
        let slot = fc.active_input().get_trial(i).get_slot();
        if data.op_set_input(fc.get_op(), zero, slot).is_ok() {
            fc.get_active_input().get_trial_mut(i).mark_active();
        }
    }
}
