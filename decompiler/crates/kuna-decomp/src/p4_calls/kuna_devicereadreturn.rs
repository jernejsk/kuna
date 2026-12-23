//! (kuna) The value a device register held before it was overwritten is no return value.
//!
//! A write to a bit field of a volatile register reads the register first, also when the
//! field covers all of the access, and drops what it read:
//!
//! ```text
//!   ldrb r1,[r3,#5]; strb r2,[r3,#5]; bx lr
//! ```
//!
//! The dropped value stays in whatever register the compiler named. In the second return
//! register it is a value that only the RETURN reads, so return recovery joined it to the
//! first: `return CONCAT14(v4,v1);` from a function that returns nothing.
//!
//! [`drop_overwritten`] retires an active trial for a register after the first when, at
//! every live RETURN, it holds what a device read returned right before the same bytes
//! were written. It then retires the first register if that holds such a value too: a
//! function that reads and clears a register to return it is common, so on its own that
//! is a return value.

use kuna_num::opcodes::OpCode;

use crate::context::{OpId, VarnodeId};
use crate::fspec::ParamActive;
use crate::funcdata::Funcdata;
use crate::userop::{BUILTIN_VOLATILE_READ, BUILTIN_VOLATILE_WRITE};

/// How many defining ops a returned value is followed through.
const MAX_STEPS: usize = 16;

pub fn drop_overwritten(data: &Funcdata, active: &mut ParamActive, returns: &[OpId]) {
    if data.get_func_proto().is_output_locked() {
        return;
    }
    let live: Vec<OpId> = returns
        .iter()
        .copied()
        .filter(|&id| data.obank().get(id).is_some_and(|op| !op.is_dead() && op.get_halt_type() == 0))
        .collect();
    let trials: Vec<i32> = (0..active.get_num_trials()).filter(|&i| active.get_trial(i).is_active()).collect();
    let leftover = |active: &ParamActive, i: i32| {
        let slot = active.get_trial(i).get_slot();
        !live.is_empty()
            && live.iter().all(|&id| data.obank().get(id).and_then(|op| op.get_in(slot)).is_some_and(|vn| overwritten(data, vn)))
    };
    let Some((&first, others)) = trials.split_first() else { return };
    let dropped: Vec<i32> = others.iter().copied().filter(|&i| leftover(active, i)).collect();
    if dropped.is_empty() {
        return;
    }
    if dropped.len() == others.len() && leftover(active, first) {
        active.get_trial_mut(first).mark_inactive();
    }
    for i in dropped {
        active.get_trial_mut(i).mark_inactive();
    }
}

/// Is `vn` what a device read returned, before the next device access wrote the bytes?
fn overwritten(data: &Funcdata, vn: VarnodeId) -> bool {
    let mut vn = vn;
    for _ in 0..MAX_STEPS {
        let Some(id) = data.vbank().get(vn).and_then(|node| node.get_def()) else { return false };
        let Some(op) = data.obank().get(id) else { return false };
        let zero = |vn: VarnodeId| data.vbank().get(vn).is_some_and(|node| node.is_constant() && node.get_offset() == 0);
        let from = match op.code() {
            OpCode::CPUI_COPY | OpCode::CPUI_INT_ZEXT => op.get_in(0),
            OpCode::CPUI_SUBPIECE if op.get_in(1).is_some_and(zero) => op.get_in(0),
            OpCode::CPUI_PIECE if op.get_in(0).is_some_and(zero) => op.get_in(1),
            _ => return access(data, id).is_some_and(|(read, place)| read && next_access(data, id) == Some((false, place))),
        };
        let Some(from) = from else { return false };
        vn = from;
    }
    false
}

/// The space, offset and size of the bytes a device access touches.
type Place = (i32, u64, i32);

/// Whether `id` reads or writes a device register, and which.
fn access(data: &Funcdata, id: OpId) -> Option<(bool, Place)> {
    let op = data.obank().get(id)?;
    let node = |vn: Option<VarnodeId>| vn.and_then(|vn| data.vbank().get(vn));
    if op.code() == OpCode::CPUI_CALLOTHER {
        let kind = node(op.get_in(0))?.get_offset();
        let read = kind == u64::from(BUILTIN_VOLATILE_READ);
        if !read && kind != u64::from(BUILTIN_VOLATILE_WRITE) {
            return None;
        }
        let moved = if read { op.get_out() } else { op.get_in(2) };
        let at = node(op.get_in(1))?.get_addr();
        return Some((read, (at.get_space()?.get_index(), at.get_offset(), node(moved)?.get_size())));
    }
    let read = op.code() == OpCode::CPUI_LOAD;
    if !read && op.code() != OpCode::CPUI_STORE {
        return None;
    }
    crate::kuna_volatileload::constant_place(data, id).map(|place| (read, place))
}

/// The next device access after `id` in its block. A call ends the search.
fn next_access(data: &Funcdata, id: OpId) -> Option<(bool, Place)> {
    let block = data.obank().get(id)?.get_parent()?;
    let mut after = data.bb_ops(block).into_iter().skip_while(|&op| op != id).skip(1);
    after.find_map(|op| match data.obank().get(op).map(|op| op.code()) {
        Some(OpCode::CPUI_CALL | OpCode::CPUI_CALLIND) => Some(None),
        _ => access(data, op).map(Some),
    })?
}
