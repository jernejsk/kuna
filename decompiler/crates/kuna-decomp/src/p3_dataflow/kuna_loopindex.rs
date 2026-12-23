//! (kuna `loopindex`) A loop that walks one array and indexes another by the pointer.
//!
//! A compiler keeps one register for the two addresses of `REG[i] = table[i]`: the
//! pointer into the registers, whose start is a constant. The table is then read at
//! that pointer plus the distance between the two arrays:
//!
//! ```text
//!   for (p = 0x40020000; p != 0x4002006c; p += 4) *p = *(table - 0x40020000 + p);
//! ```
//!
//! [`RuleLoopIndex`] counts the steps instead, `p = 0x40020000 + i * 4`, so the start
//! cancels in the table's address and both accesses print an index. The counter only
//! replaces a pointer whose start is cancelled that way; a loop over one array keeps it.

use kuna_num::opcodes::OpCode::{self, *};

use crate::action::{ActionGroupList, Rule};
use crate::context::{OpId, VarnodeId};
use crate::funcdata::Funcdata;
use crate::kuna_divnarrow::{constant, def, insert_before, size};

/// The smallest start taken for an address, and the largest distance from the start
/// that a displacement in the other array leaves.
const NEAR: i64 = 0x1_0000;

pub struct RuleLoopIndex {
    group: String,
}

impl RuleLoopIndex {
    pub fn new(group: impl Into<String>) -> Self {
        Self { group: group.into() }
    }
}

/// A pointer that starts at a constant and advances by one.
struct Walk {
    /// The phi, the value it holds and the value of the next turn.
    phi: OpId,
    now: VarnodeId,
    next: VarnodeId,
    /// The input the start enters by.
    entry: i32,
    start: u64,
    step: u64,
    width: i32,
}

/// `vn`, or what it copies.
fn copied(data: &Funcdata, mut vn: VarnodeId) -> VarnodeId {
    for _ in 0..4 {
        match def(data, vn).filter(|op| op.code() == CPUI_COPY).and_then(|op| op.get_in(0)) {
            Some(from) => vn = from,
            None => break,
        }
    }
    vn
}

fn signed(value: u64, width: i32) -> i64 {
    let unused = 64 - 8 * width as u32;
    ((value << unused) as i64) >> unused
}

fn walk(data: &Funcdata, phi: OpId) -> Option<Walk> {
    let op = data.obank().get(phi).filter(|op| op.code() == CPUI_MULTIEQUAL && op.num_input() == 2)?;
    let now = op.get_out()?;
    let width = size(data, now);
    let tied = |vn: VarnodeId| data.vbank().get(vn).is_none_or(|vn| vn.is_addr_tied() || vn.is_type_lock() || vn.is_name_lock());
    if !matches!(width, 4 | 8) || tied(now) {
        return None;
    }
    let entry = (0..2).find(|&slot| op.get_in(slot).is_some_and(|vn| constant(data, copied(data, vn)).is_some()))?;
    let start = constant(data, copied(data, op.get_in(entry)?))?;
    let next = copied(data, op.get_in(1 - entry)?);
    let step = def(data, next).filter(|op| op.code() == CPUI_INT_ADD && op.get_in(0) == Some(now))?;
    let step = constant(data, step.get_in(1)?)?;
    (signed(start, width) >= NEAR && (1..NEAR as u64).contains(&step) && !tied(next))
        .then_some(Walk { phi, now, next, entry, start, step, width })
}

/// Does a reader of `vn` add to it something that takes the start of the walk away?
fn cancels(data: &Funcdata, walk: &Walk, vn: VarnodeId) -> bool {
    let near = |by: u64| signed(by, walk.width).abs() >= NEAR && signed(by.wrapping_add(walk.start), walk.width).abs() < NEAR;
    let other = |id: OpId, vn: VarnodeId| {
        let op = data.obank().get(id).filter(|op| op.code() == CPUI_INT_ADD)?;
        let (a, b) = (op.get_in(0)?, op.get_in(1)?);
        Some((if a == vn { b } else { a }, op.get_out()?))
    };
    let readers = |vn: VarnodeId| data.descend_snapshot(vn);
    readers(vn).into_iter().filter_map(|id| other(id, vn)).any(|(term, sum)| {
        let inner = || def(data, term).filter(|op| op.code() == CPUI_INT_ADD).and_then(|op| constant(data, op.get_in(1)?));
        constant(data, term).or_else(inner).is_some_and(near)
            || readers(sum).into_iter().filter_map(|id| other(id, sum)).any(|(term, _)| constant(data, term).is_some_and(near))
    })
}

/// The count that decides `op` as the pointer `vn` against a constant did.
///
/// The pointer passes every value from its start in steps, so the first turn at which a
/// comparison changes is the same one.
fn compared(data: &Funcdata, walk: &Walk, op: OpId, vn: VarnodeId) -> Option<(i32, u64)> {
    let op = data.obank().get(op)?;
    let slot = (0..2).find(|&slot| op.get_in(slot) == Some(vn))?;
    let end = constant(data, op.get_in(1 - slot)?)?;
    let far = end.checked_sub(walk.start)?;
    let (down, up) = (far / walk.step, far.div_ceil(walk.step));
    let count = match (op.code(), slot) {
        (CPUI_INT_EQUAL | CPUI_INT_NOTEQUAL, _) => (down == up).then_some(down)?,
        (CPUI_INT_LESS, 0) | (CPUI_INT_LESSEQUAL, 1) => up,
        (CPUI_INT_LESS, 1) | (CPUI_INT_LESSEQUAL, 0) => down,
        _ => return None,
    };
    Some((slot, count))
}

/// Reads `count` where `vn` was read: in a comparison as itself, else as the pointer.
fn replace(data: &mut Funcdata, walk: &Walk, vn: VarnodeId, count: VarnodeId) {
    for reader in data.descend_snapshot(vn) {
        if reader == walk.phi {
            continue;
        }
        if let Some((slot, limit)) = compared(data, walk, reader, vn) {
            let limit = data.new_constant(walk.width, limit);
            data.op_set_input(reader, count, slot).expect("loopindex: compared count");
            data.op_set_input(reader, limit, 1 - slot).expect("loopindex: compared limit");
            continue;
        }
        let Some(op) = data.obank().get(reader) else { continue };
        let slots: Vec<i32> = (0..op.num_input()).filter(|&slot| op.get_in(slot) == Some(vn)).collect();
        let phi = op.code() == CPUI_MULTIEQUAL;
        for slot in slots {
            // The value a phi takes exists at the end of the edge it comes by.
            let block = data.obank().get(reader).and_then(|op| op.get_parent()).expect("loopindex: reader without a block");
            let from = if phi { data.bblocks_ref().block(block).get_in(slot) } else { block };
            let before = if phi { None } else { Some(reader) };
            let scaled = if walk.step == 1 {
                count
            } else {
                let step = data.new_constant(walk.width, walk.step);
                place(data, before, from, CPUI_INT_MULT, walk.width, &[count, step])
            };
            let start = data.new_constant(walk.width, walk.start);
            let pointer = place(data, before, from, CPUI_INT_ADD, walk.width, &[scaled, start]);
            data.op_set_input(reader, pointer, slot).expect("loopindex: pointer");
        }
    }
}

/// A new operation before `before`, or at the end of `block`.
fn place(
    data: &mut Funcdata,
    before: Option<OpId>,
    block: crate::context::BlockId,
    code: OpCode,
    width: i32,
    inputs: &[VarnodeId],
) -> VarnodeId {
    if let Some(before) = before {
        return insert_before(data, before, code, width, inputs);
    }
    let at = data.bb_op_tail(block).and_then(|op| data.obank().get(op)).map(|op| op.get_addr().clone());
    let at = at.unwrap_or_else(|| data.get_address().clone());
    let op = data.new_op(inputs.len() as i32, at);
    data.op_set_opcode(op, crate::typeop::seam_type_op_for(code));
    let out = data.new_unique_out_unlaned(width, op).expect("loopindex: output");
    data.op_set_all_input(op, inputs).expect("loopindex: inputs");
    data.op_insert_end(op, block);
    out
}

/// Where the next count is made: as late as its readers let it, so that the counter
/// does not change while the turn still uses it.
fn next_point(data: &Funcdata, walk: &Walk) -> Option<(Option<OpId>, crate::context::BlockId)> {
    let step = data.vbank().get(walk.next)?.get_def()?;
    let block = data.obank().get(step)?.get_parent()?;
    let readers = data.descend_snapshot(walk.next);
    let first = data.bb_ops(block).into_iter().find(|op| {
        readers.contains(op) && data.obank().get(*op).is_some_and(|op| op.code() != CPUI_MULTIEQUAL)
    });
    Some((first, block))
}

fn count_steps(data: &mut Funcdata, phi: OpId) -> Option<()> {
    let walk = walk(data, phi)?;
    if !cancels(data, &walk, walk.now) && !cancels(data, &walk, walk.next) {
        return None;
    }
    let header = data.obank().get(walk.phi)?.get_parent()?;
    let entry = data.bblocks_ref().block(header).get_in(walk.entry);
    let (before, block) = next_point(data, &walk)?;

    let zero = data.new_constant(walk.width, 0);
    let first = place(data, None, entry, CPUI_COPY, walk.width, &[zero]);
    let counter = data.new_op(2, data.obank().get(walk.phi)?.get_addr().clone());
    data.op_set_opcode(counter, crate::typeop::seam_type_op_for(CPUI_MULTIEQUAL));
    let count = data.new_unique_out_unlaned(walk.width, counter).ok()?;
    let one = data.new_constant(walk.width, 1);
    let after = place(data, before, block, CPUI_INT_ADD, walk.width, &[count, one]);
    let inputs = if walk.entry == 0 { [first, after] } else { [after, first] };
    data.op_set_all_input(counter, &inputs).ok()?;
    data.op_insert_begin(counter, header);

    let step = data.vbank().get(walk.next)?.get_def()?;
    let last = data.obank().get(walk.phi)?.get_in(1 - walk.entry)?;
    replace(data, &walk, walk.next, after);
    replace(data, &walk, walk.now, count);
    data.op_destroy(walk.phi);
    // The step, and a copy of it that only the phi read, now have no reader.
    if last != walk.next && data.vbank().get(last).is_some_and(|vn| vn.has_no_descend()) {
        let copy = data.vbank().get(last)?.get_def()?;
        data.op_destroy(copy);
    }
    data.op_destroy(step);
    Some(())
}

impl Rule for RuleLoopIndex {
    fn get_op_list(&self) -> Vec<OpCode> {
        vec![CPUI_MULTIEQUAL]
    }

    fn clone_rule(&self, groups: &ActionGroupList) -> Option<Box<dyn Rule>> {
        groups.contains(&self.group).then(|| Box::new(Self::new(self.group.clone())) as Box<dyn Rule>)
    }

    fn apply_op(&mut self, op: OpId, data: &mut Funcdata) -> i32 {
        if !data.get_arch().loop_index {
            return 0;
        }
        i32::from(count_steps(data, op).is_some())
    }
}
