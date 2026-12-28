//! (kuna) The return address as a value: `__builtin_return_address(0)`.
//!
//! ```text
//!   mov x1,x30; bl trace       trace(a, __builtin_return_address(0))
//! ```
//!
//! The link register is no parameter, so its entry value was no argument and no result:
//! the call printed as `trace(0)`, which lost the argument in front as well, and a function
//! that returns its caller's address was `void`.
//!
//! An instruction that moves the link register into another register means the value. One
//! that loads it does not: the Thumb return `pop {r0}; bx r0` leaves the address in `r0`.
//! Nor does a move that is undone later, `mov x5,x30; bl helper; mov x30,x5`, which only
//! saves it. [`seed`] notes the moves before heritage, while an instruction's ops are all
//! there, and [`meant`] asks whether a copy belongs to one.

use std::collections::{BTreeMap, BTreeSet};

use kuna_base::space::spacetype;
use kuna_num::opcodes::OpCode;

use crate::architecture::Architecture;
use crate::context::{OpId, VarnodeId};
use crate::funcdata::Funcdata;

/// A register: its space, offset and size.
type Place = (i32, u64, i32);

/// Note the instructions that move the link register into another register to stay.
pub fn seed(arch: &Architecture, data: &mut Funcdata) {
    let moves = link_register(arch, data).map(|link| moves(data, link)).unwrap_or_default();
    data.kuna_set_link_moves(moves);
}

fn link_register(arch: &Architecture, data: &Funcdata) -> Option<Place> {
    let name: Option<&[u8]> = if arch.archid.starts_with("ARM:") {
        Some(b"lr")
    } else if arch.archid.starts_with("AARCH64:") {
        Some(b"x30")
    } else {
        None
    };
    let link = match name {
        Some(name) => arch.translate().probe_register_varnode(name)?,
        None => data.get_arch().default_return_addr.clone()?,
    };
    let space = link.space.as_ref()?;
    (space.get_type() == spacetype::IPTR_PROCESSOR && space.get_name() == "register")
        .then(|| (space.get_index(), link.offset, link.size as i32))
}

fn moves(data: &Funcdata, link: Place) -> BTreeSet<u64> {
    let mut instructions: BTreeMap<u64, Vec<OpId>> = BTreeMap::new();
    for (_, id) in data.obank().iter_all() {
        if let Some(op) = data.obank().get(id).filter(|op| !op.is_dead()) {
            instructions.entry(op.get_addr().get_offset()).or_default().push(id);
        }
    }
    let from_link: BTreeMap<u64, Place> =
        instructions.iter().filter_map(|(&at, ops)| Some((at, moved(data, ops, |from| from == link)?.1))).collect();
    if from_link.is_empty() {
        return BTreeSet::new();
    }
    let undone: BTreeSet<Place> = instructions
        .values()
        .filter_map(|ops| moved(data, ops, |from| from_link.values().any(|&to| to == from)))
        .filter_map(|(from, to)| (to == link).then_some(from))
        .collect();
    from_link.into_iter().filter(|(_, to)| *to != link && !undone.contains(to)).map(|(at, _)| at).collect()
}

/// The register that an instruction copies and the one it copies it to, where the first is
/// `wanted` and the instruction touches no memory and does not branch.
fn moved(data: &Funcdata, ops: &[OpId], wanted: impl Fn(Place) -> bool) -> Option<(Place, Place)> {
    let place = |vn: VarnodeId| {
        data.vbank().get(vn).map(|vn| (vn.get_space().get_index(), vn.get_offset(), vn.get_size()))
    };
    let mut from = None;
    let mut holds: Vec<Place> = Vec::new();
    let mut to = None;
    for op in ops.iter().filter_map(|&id| data.obank().get(id)) {
        if op.is_call() || op.is_branch() || matches!(op.code(), OpCode::CPUI_LOAD | OpCode::CPUI_STORE | OpCode::CPUI_RETURN) {
            return None;
        }
        let zero = |slot| op.get_in(slot).and_then(|vn| data.vbank().get(vn)).is_some_and(|vn| vn.is_constant() && vn.get_offset() == 0);
        if !(op.code() == OpCode::CPUI_COPY || op.code() == OpCode::CPUI_INT_ADD && zero(1)) {
            continue;
        }
        let (Some(input), Some(out)) = (op.get_in(0).and_then(place), op.get_out().and_then(place)) else { continue };
        if !holds.contains(&input) {
            if from.is_some() || !wanted(input) {
                continue;
            }
            from = Some(input);
        }
        holds.push(out);
        let internal = op.get_out().and_then(|vn| data.vbank().get(vn)).is_some_and(|vn| vn.get_space().get_type() == spacetype::IPTR_INTERNAL);
        if !internal {
            to = Some(out);
        }
    }
    Some((from?, to?))
}

/// Does `copy`, an op that reads an input of the function, belong to one of those moves?
pub fn meant(data: &Funcdata, copy: OpId) -> bool {
    !data.kuna_link_moves().is_empty()
        && data.obank().get(copy).is_some_and(|op| data.kuna_link_moves().contains(&op.get_addr().get_offset()))
}
