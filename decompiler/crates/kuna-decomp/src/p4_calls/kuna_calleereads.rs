//! (kuna) A calling convention can let the callee's body decide which of its
//! argument registers a call passes (`calleereads="true"` on an input
//! `<pentry>`).
//!
//! Keil C51 says a call clobbers R0-R7, but a callee that leaves a register
//! alone keeps it live across the call, so a value the caller set for one call
//! reaches the next call's trial too. That second use makes the first call
//! lose its argument, and a callee that never reads the register gains a
//! phantom one. Where the entry says so, a trial in its range is active when
//! the callee's body reads the register before writing it, and not an
//! argument when the whole body, which calls nothing, never reads it.
//!
//! A register pair counts as read when either half is. The callee may overwrite
//! the other half first (`mov r7,a` where R6 carries the argument), and a caller
//! that sets only the read half then seems to pass its own incoming half on, a
//! parameter its callers never set. [`clear_dead_half`] passes zero there.
//!
//! Heritage makes a trial of what the caller writes, and code that sets a pair a
//! byte at a time (`mov r6,#2; mov r7,#3`, every Keil `int` constant) writes no
//! pair: only the low byte got a trial, and `f(0x203)` printed as `f(3)`. A call
//! whose callee reads the high byte reads the whole pair from the start
//! ([`link_pairs`]), as a declared parameter's call does.

use super::fspec::param_entry_flags::CALLEE_READS;
use crate::context::VarnodeId;
use crate::fspec::{Containment, FuncCallSpecs};
use crate::funcdata::Funcdata;
use kuna_base::address::Address;
use kuna_base::error::{KunaError, KunaResult};
use kuna_base::types::int4;
use kuna_base::xml::Element;
use kuna_num::opcodes::OpCode;

pub(crate) fn decode(entry: &Element) -> KunaResult<u32> {
    for i in 0..entry.get_num_attributes() {
        match (entry.get_attribute_name(i), entry.get_attribute_value_at(i)) {
            ("calleereads", b"true") => return Ok(CALLEE_READS),
            ("calleereads", b"false") => return Ok(0),
            ("calleereads", _) => {
                return Err(KunaError::lowlevel("invalid calleereads attribute on pentry"))
            }
            _ => {}
        }
    }
    Ok(0)
}

fn applies(fc: &FuncCallSpecs, addr: &Address, size: int4) -> bool {
    let proto = fc.proto();
    proto.has_model()
        && proto
            .model()
            .input()
            .get_entry()
            .iter()
            .any(|e| e.is_callee_reads() && e.justified_contain(addr, size) >= 0)
}

/// Make the unlocked call `idx` read each register pair whose high byte its
/// callee reads on entry.
pub fn link_pairs(data: &mut Funcdata, idx: int4) {
    let fc = data.get_call_specs(idx);
    let entry = fc.get_entry_address();
    if entry.is_invalid() || !fc.proto().has_model() {
        return;
    }
    let pairs: Vec<Address> = fc.proto().model().input().get_entry().iter()
        .filter(|e| e.is_callee_reads() && e.get_size() == 2)
        .filter_map(|e| Some(Address::new(std::rc::Rc::clone(e.get_space()), e.get_base())))
        .collect();
    if pairs.is_empty() {
        return;
    }
    let Some(dead) = data.kuna_callee_entry_dead(entry) else { return };
    let read: Vec<Address> = pairs.into_iter()
        .filter(|pair| dead.proves_read(&(pair + i64::from(!pair.is_big_endian())), 1))
        .collect();
    let op = fc.get_op();
    for pair in read {
        data.get_call_specs_mut(idx).get_active_input().register_trial(&pair, 2);
        let vn = data.new_varnode(2, &pair, None);
        let slot = data.obank().get(op).map_or(0, |o| o.num_input());
        let _ = data.op_insert_input(op, vn, slot);
    }
}

/// `Some(true)` when the callee reads the trial's register on entry,
/// `Some(false)` when it provably never does, `None` when its body does not
/// settle it or the convention does not ask.
pub fn settles(data: &Funcdata, idx: int4, addr: &Address, size: int4) -> Option<bool> {
    let fc = data.get_call_specs(idx);
    let entry = fc.get_entry_address();
    if entry.is_invalid() || !applies(fc, addr, size) {
        return None;
    }
    let dead = data.kuna_callee_entry_dead(entry)?;
    if dead.proves_read(addr, size) {
        Some(true)
    } else if dead.proves_unread(addr, size) {
        Some(false)
    } else {
        None
    }
}

/// Is `vn`, read by call `idx` in the argument register `[addr, addr+size)`,
/// only what an earlier call left there, where the convention returns nothing in
/// that register (Keil's R0)?  It is then no value the caller passes, though the
/// callee reads the register.
pub fn left_by_a_call(data: &Funcdata, idx: int4, vn: VarnodeId, addr: &Address, size: int4) -> bool {
    let created = data.vbank().get(vn).and_then(|v| v.get_def()).and_then(|d| data.obank().get(d))
        .is_some_and(|o| o.is_indirect_creation());
    let proto = data.get_call_specs(idx).proto();
    created && proto.has_model() && proto.model().characterize_as_output(addr, size) == Containment::NoContainment
}

/// Pass zero for the byte of the active two-byte trial `trial` of call `idx`
/// that the callee overwrites before reading, when only this function's own input
/// or an earlier call's clobber reaches it: the callee cannot tell, the input is
/// no parameter and the clobber no result.
pub fn clear_dead_half(data: &mut Funcdata, idx: int4, trial: int4) {
    let fc = data.get_call_specs(idx);
    let (entry, call) = (fc.get_entry_address().clone(), fc.get_op());
    let t = fc.active_input().get_trial(trial);
    let (addr, slot) = (t.get_address().clone(), t.get_slot());
    if t.get_size() != 2 || entry.is_invalid() {
        return;
    }
    let Some(dead) = data.kuna_callee_entry_dead(&entry) else { return };
    let halves = [0i64, 1].map(|b| dead.proves_dead(&(&addr + b), 1));
    if halves[0] == halves[1] {
        return;
    }
    let half = &addr + i64::from(halves[1]);
    let Some(pair) = data.obank().get(call).and_then(|o| o.get_in(slot)) else { return };
    let Some(def) = data.vbank().get(pair).filter(|v| v.descend_iter().all(|reader| reader == call)).and_then(|v| v.get_def()) else {
        return;
    };
    let Some(op) = data.obank().get(def).filter(|o| o.code() == OpCode::CPUI_PIECE) else { return };
    // The input itself, the piece of a wider one, or what an earlier call left.
    let own = |vn| {
        let Some(v) = data.vbank().get(vn).filter(|v| v.get_size() == 1 && *v.get_addr() == half) else { return false };
        let wider = v.get_def().and_then(|d| data.obank().get(d)).filter(|o| o.code() == OpCode::CPUI_SUBPIECE);
        let clobber = v.get_def().and_then(|d| data.obank().get(d)).is_some_and(|o| o.is_indirect_creation());
        v.is_input() || clobber || wider.and_then(|o| data.vbank().get(o.get_in(0)?)).is_some_and(|w| w.is_input())
    };
    let Some(input) = (0..2).find(|&i| op.get_in(i).is_some_and(own)) else { return };
    let computed = |vn| data.vbank().get(vn).and_then(|v| v.get_def()).and_then(|d| data.obank().get(d))
        .is_some_and(|o| o.code() != OpCode::CPUI_SUBPIECE);
    if !op.get_in(1 - input).is_some_and(computed) {
        return;
    }
    let zero = data.new_constant(1, 0);
    let _ = data.op_set_input(def, zero, input);
}
