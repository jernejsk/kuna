//! (kuna) A register that the prologue saves is no stack argument of a call.
//!
//! GCC keeps an ARM stack aligned by saving one register more than it has to:
//!
//! ```text
//!   push {r3,lr}; bl f7       r3 stands where a fifth argument of f7 would
//! ```
//!
//! The slot holds a register the function was entered with, as solid as an argument of
//! the function handed on, and the registers in front of it filled up the list:
//! `f7(a0,a1,a2,a3,a3)`, with parameters for the caller to match.
//!
//! The instruction says what it is for: it stores the return address too, and no
//! compiler stores an outgoing argument with that. [`seed`] notes those instructions
//! before heritage, while their stores are all there, and [`saved`] asks whether one of
//! them wrote what a stack trial holds.

use kuna_sleigh::translate::Translate as _;
use kuna_num::opcodes::OpCode;

use crate::context::{OpId, VarnodeId};
use crate::funcdata::Funcdata;

/// How many ops one trial's value is followed through.
const MAX_STEPS: usize = 64;

/// Note the instructions of the entry block that store the return address together with
/// other registers.
pub fn seed(arch: &crate::architecture::Architecture, data: &mut Funcdata) {
    if !arch.archid.starts_with("ARM:") {
        return;
    }
    let saves = prologue_saves(arch, data).unwrap_or_default();
    data.kuna_set_prologue_saves(saves);
}

fn prologue_saves(arch: &crate::architecture::Architecture, data: &Funcdata) -> Option<std::collections::BTreeSet<u64>> {
    let link = kuna_sleigh::translate::varnode_data_from_storage(&arch.translate().probe_register("lr")?);
    let link = (link.space.as_ref()?.get_index(), link.offset);
    let entry = data.obank().iter_all().map(|(_, id)| id).find(|&id| {
        data.obank().get(id).is_some_and(|op| !op.is_dead() && op.get_addr() == data.get_address())
    })?;
    let mut cur = Some(entry);
    let mut stores: std::collections::BTreeMap<u64, Vec<(i32, u64)>> = std::collections::BTreeMap::new();
    let mut source: std::collections::BTreeMap<(i32, u64), (i32, u64)> = std::collections::BTreeMap::new();
    while let Some(op) = cur.and_then(|id| data.obank().get(id)) {
        let place = |vn: VarnodeId| data.vbank().get(vn).map(|vn| (vn.get_space().get_index(), vn.get_offset()));
        match op.code() {
            OpCode::CPUI_COPY => {
                if let (Some(out), Some(from)) = (op.get_out().and_then(place), op.get_in(0).and_then(place)) {
                    source.insert(out, source.get(&from).copied().unwrap_or(from));
                }
            }
            OpCode::CPUI_STORE => {
                if let Some(value) = op.get_in(2).and_then(place) {
                    let value = source.get(&value).copied().unwrap_or(value);
                    stores.entry(op.get_addr().get_offset()).or_default().push(value);
                }
            }
            OpCode::CPUI_CALL | OpCode::CPUI_CALLIND | OpCode::CPUI_BRANCH | OpCode::CPUI_CBRANCH
            | OpCode::CPUI_BRANCHIND | OpCode::CPUI_RETURN => break,
            _ => {
                if let Some(out) = op.get_out().and_then(place) {
                    source.remove(&out);
                }
            }
        }
        cur = op.basic_neighbours().1;
    }
    Some(stores.into_iter().filter(|(_, saved)| saved.len() > 1 && saved.contains(&link)).map(|(at, _)| at).collect())
}

/// Does the stack value `vn` hold, on every path, what a noted prologue save stored?
pub fn saved(data: &Funcdata, vn: VarnodeId) -> bool {
    let saves = data.kuna_prologue_saves();
    if saves.is_empty() {
        return false;
    }
    let mut work = vec![vn];
    let mut seen = std::collections::BTreeSet::new();
    let written_by = |id: OpId| data.obank().get(id);
    while let Some(vn) = work.pop() {
        if !seen.insert(vn) {
            continue;
        }
        let Some(op) = data.vbank().get(vn).filter(|_| seen.len() <= MAX_STEPS).and_then(|vn| vn.get_def()).and_then(written_by)
        else {
            return false;
        };
        match op.code() {
            OpCode::CPUI_COPY if saves.contains(&op.get_addr().get_offset()) => {}
            OpCode::CPUI_COPY | OpCode::CPUI_INDIRECT => work.extend(op.get_in(0)),
            OpCode::CPUI_MULTIEQUAL => work.extend((0..op.num_input()).filter_map(|i| op.get_in(i))),
            _ => return false,
        }
    }
    true
}
