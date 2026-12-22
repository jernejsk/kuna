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

use super::fspec::param_entry_flags::CALLEE_READS;
use crate::fspec::FuncCallSpecs;
use crate::funcdata::Funcdata;
use kuna_base::address::Address;
use kuna_base::error::{KunaError, KunaResult};
use kuna_base::types::int4;
use kuna_base::xml::Element;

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
