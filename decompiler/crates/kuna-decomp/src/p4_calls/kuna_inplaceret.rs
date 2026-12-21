//! (kuna) An output `<pentry inplace="true">` holds a result only when the
//! function updates the value it was given there.
//!
//! Keil C51's pointer helpers return in DPTR (`DPTR += A * B`), and their
//! callers read DPTR right after the call. But nearly every function leaves
//! DPTR holding the last address it used, so as an ordinary output entry DPTR
//! would become the return value of functions that return nothing, or return
//! in R7. A call site reads the entry as any other output. The function's own
//! return keeps a trial in it only when, at every live RETURN, the value there
//! is computed from the entry's incoming value.

use super::fspec::param_entry_flags::INPLACE;
use crate::context::{OpId, VarnodeId};
use crate::fspec::{ParamActive, ParamEntry};
use crate::funcdata::Funcdata;
use kuna_base::error::{KunaError, KunaResult};
use kuna_base::xml::Element;
use kuna_num::opcodes::OpCode;

/// How many varnodes one return value may be traced through.
const MAX_STEPS: usize = 64;

pub(crate) fn decode(entry: &Element) -> KunaResult<u32> {
    for i in 0..entry.get_num_attributes() {
        match (entry.get_attribute_name(i), entry.get_attribute_value_at(i)) {
            ("inplace", b"true") => return Ok(INPLACE),
            ("inplace", b"false") => return Ok(0),
            ("inplace", _) => return Err(KunaError::lowlevel("invalid inplace attribute on pentry")),
            _ => {}
        }
    }
    Ok(0)
}

fn output_entries(fd: &Funcdata) -> &[ParamEntry] {
    let proto = fd.get_func_proto();
    let model = if proto.has_model() { Some(proto.model()) } else { fd.get_arch().defaultfp.as_ref() };
    model.and_then(|m| m.output_list()).map_or(&[], |out| out.get_entry())
}

/// Retire an active return trial in an `inplace` entry whose value is not
/// computed from the entry's incoming value at every live RETURN.
pub fn drop_fresh(data: &Funcdata, active: &mut ParamActive, returns: &[OpId]) {
    if data.get_func_proto().is_output_locked() {
        return;
    }
    let entries = output_entries(data);
    if !entries.iter().any(|e| e.is_inplace()) {
        return;
    }
    let live: Vec<OpId> = returns
        .iter()
        .copied()
        .filter(|&id| {
            data.obank().get(id).is_some_and(|o| !o.is_dead() && o.get_halt_type() == 0)
                && !crate::kuna_bejoin::never_reached(data, id)
        })
        .collect();
    for i in 0..active.get_num_trials() {
        let (addr, size, slot) = {
            let t = active.get_trial(i);
            if !t.is_active() {
                continue;
            }
            (t.get_address().clone(), t.get_size(), t.get_slot())
        };
        let Some(entry) = entries.iter().find(|e| e.justified_contain(&addr, size) >= 0) else { continue };
        if !entry.is_inplace() {
            continue;
        }
        let updated = !live.is_empty()
            && live.iter().all(|&r| {
                data.obank()
                    .get(r)
                    .and_then(|o| o.get_in(slot))
                    .is_some_and(|vn| from_incoming(data, vn, entry))
            });
        if !updated {
            active.get_trial_mut(i).mark_inactive();
        }
    }
}

/// Is `start` computed from an input varnode inside `entry`'s storage?
fn from_incoming(data: &Funcdata, start: VarnodeId, entry: &ParamEntry) -> bool {
    let mut seen: Vec<VarnodeId> = Vec::new();
    let mut work = vec![start];
    while let Some(vn) = work.pop() {
        if seen.contains(&vn) {
            continue;
        }
        if seen.len() >= MAX_STEPS {
            return false;
        }
        seen.push(vn);
        let Some(v) = data.vbank().get(vn) else { continue };
        if v.is_input() {
            if entry.justified_contain(v.get_addr(), v.get_size()) >= 0 {
                return true;
            }
            continue;
        }
        let Some(op) = v.get_def().and_then(|d| data.obank().get(d)) else { continue };
        match op.code() {
            OpCode::CPUI_CALL | OpCode::CPUI_CALLIND | OpCode::CPUI_CALLOTHER => {}
            OpCode::CPUI_INDIRECT => {
                if !op.is_indirect_creation() {
                    work.extend(op.get_in(0));
                }
            }
            _ => work.extend((0..op.num_input()).filter_map(|k| op.get_in(k))),
        }
    }
    false
}
