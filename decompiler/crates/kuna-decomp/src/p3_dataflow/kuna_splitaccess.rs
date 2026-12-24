//! (kuna `naturalops`) One register access that the compiler split.
//!
//! A 32-bit access to an address that is not a multiple of four compiles to an access
//! for each byte or halfword, and a volatile store reads each piece before it writes
//! it. Register layouts with such addresses exist, and one line of source fills a page:
//!
//! ```text
//!   ldrh r3,[r2]; ldrh r1,[r2,#2]                          v = reg;
//!   ldrh r4,[r2]; strh r3,[r2]; ldrh r4,[r2,#2]; strh ..   reg = v;
//! ```
//!
//! [`RuleSplitAccess`] joins the pieces again. They have to be neighbours: ascending,
//! each once, together the four bytes at one unaligned constant address, with no other
//! volatile access, call or store between them. The device still sees the pieces, so
//! the function's header says that accesses were joined.

use kuna_base::address::Address;
use kuna_num::opcodes::OpCode::*;

use crate::action::{ActionGroupList, Rule};
use crate::context::{OpId, VarnodeId};
use crate::funcdata::Funcdata;
use crate::kuna_divnarrow::{insert_before, size};
use crate::userop::{BUILTIN_VOLATILE_READ, BUILTIN_VOLATILE_WRITE};

/// The width of the access the pieces make.
const WHOLE: i32 = 4;

const NOTE: &str = "naturalops: joined the byte or halfword accesses of unaligned registers";

pub struct RuleSplitAccess {
    group: String,
}

impl RuleSplitAccess {
    pub fn new(group: impl Into<String>) -> Self {
        Self { group: group.into() }
    }
}

/// One volatile access.
struct Access {
    op: OpId,
    at: Address,
    width: i32,
    /// The value written; `None` for a read.
    value: Option<VarnodeId>,
}

impl Access {
    fn is(&self, base: &Address, offset: i32) -> bool {
        self.at.get_offset() == base.get_offset().wrapping_add(offset as u64)
    }
}

/// The volatile access `op` makes, or whether an access may cross it.
fn access(data: &Funcdata, id: OpId) -> Result<Access, bool> {
    let Some(op) = data.obank().get(id) else { return Err(false) };
    match op.code() {
        CPUI_CALLOTHER => {}
        CPUI_CALL | CPUI_CALLIND | CPUI_STORE | CPUI_BRANCH | CPUI_CBRANCH | CPUI_BRANCHIND | CPUI_RETURN => {
            return Err(false);
        }
        _ => return Err(true),
    }
    let kind = op.get_in(0).and_then(|vn| data.vbank().get(vn)).filter(|vn| vn.is_constant()).map(|vn| vn.get_offset());
    let value = if kind == Some(u64::from(BUILTIN_VOLATILE_READ)) {
        None
    } else if kind == Some(u64::from(BUILTIN_VOLATILE_WRITE)) {
        Some(op.get_in(2).ok_or(false)?)
    } else {
        return Err(false);
    };
    let moved = value.or(op.get_out()).ok_or(false)?;
    let place = op.get_in(1).and_then(|vn| data.vbank().get(vn)).ok_or(false)?;
    Ok(Access { op: id, at: place.get_addr().clone(), width: size(data, moved), value })
}

/// The accesses that follow `first` in its block, itself included, up to a barrier.
fn run(data: &Funcdata, first: OpId) -> Vec<Access> {
    let mut found = Vec::new();
    let Some(block) = data.obank().get(first).and_then(|op| op.get_parent()) else { return found };
    for id in data.bb_ops(block).into_iter().skip_while(|&id| id != first) {
        match access(data, id) {
            Ok(access) => found.push(access),
            Err(true) => {}
            Err(false) => break,
        }
        if found.len() == 2 * WHOLE as usize {
            break;
        }
    }
    found
}

/// Is `access` a read whose value nothing takes?
fn unread(data: &Funcdata, access: &Access) -> bool {
    access.value.is_none()
        && data.obank().get(access.op).and_then(|op| op.get_out()).and_then(|vn| data.vbank().get(vn)).is_some_and(|vn| vn.has_no_descend())
}

/// How many accesses at the head of `run` read the pieces of one word.
fn split_read(run: &[Access]) -> Option<usize> {
    let (base, width) = (&run[0].at, run[0].width);
    let pieces = (WHOLE / width) as usize;
    let whole = run.get(..pieces)?.iter().enumerate().all(|(at, access)| {
        access.value.is_none() && access.width == width && access.is(base, at as i32 * width)
    });
    whole.then_some(pieces)
}

/// The accesses at the head of `run` that write the pieces of one word, and the pieces
/// from the lowest up.
fn split_write(data: &Funcdata, run: &[Access]) -> Option<(usize, Vec<VarnodeId>)> {
    let (base, width) = (&run[0].at, run[0].width);
    let mut values = Vec::new();
    let mut next = 0;
    while (values.len() as i32) * width < WHOLE {
        let offset = values.len() as i32 * width;
        let mut access = run.get(next)?;
        if unread(data, access) && access.width == width && access.is(base, offset) {
            next += 1;
            access = run.get(next)?;
        }
        if access.width != width || !access.is(base, offset) {
            return None;
        }
        values.push(access.value?);
        next += 1;
    }
    Some((next, values))
}

/// Is `op` a write whose own unused read stands before it? That read heads the group.
fn follows_its_read(data: &Funcdata, write: &Access) -> bool {
    let Some(block) = data.obank().get(write.op).and_then(|op| op.get_parent()) else { return false };
    let ops = data.bb_ops(block);
    let Some(at) = ops.iter().position(|&id| id == write.op) else { return false };
    ops[..at].iter().rev().map(|&id| access(data, id)).find(|found| !matches!(found, Err(true))).is_some_and(|found| {
        found.is_ok_and(|read| unread(data, &read) && read.at == write.at && read.width == write.width)
    })
}

/// A new volatile access of the whole word at `at`, placed before `before`.
fn whole_access(data: &mut Funcdata, before: OpId, at: &Address, value: Option<VarnodeId>) -> Option<OpId> {
    let from = data.obank().get(before)?.get_addr().clone();
    let op = data.new_op(if value.is_some() { 3 } else { 2 }, from);
    data.op_set_opcode_code(op, CPUI_CALLOTHER);
    let id = if value.is_some() { BUILTIN_VOLATILE_WRITE } else { BUILTIN_VOLATILE_READ };
    let id = data.new_constant(4, u64::from(id));
    data.op_set_input(op, id, 0).ok()?;
    let place = data.new_code_ref(at);
    data.vbank_mut().get_mut(place)?.set_flags_pub(crate::varnode::varnode_flags::volatil);
    data.op_set_input(op, place, 1).ok()?;
    if let Some(value) = value {
        data.op_set_input(op, value, 2).ok()?;
    } else {
        data.new_unique_out(WHOLE, op).ok()?;
        if data.get_arch().volatile_read_holds_output() {
            data.obank_mut().get_mut(op)?.set_hold_output();
        }
    }
    data.op_insert_before(op, before);
    Some(op)
}

fn join(op: OpId, data: &mut Funcdata) -> Option<()> {
    let run = run(data, op);
    let first = run.first()?;
    let at = first.at.clone();
    let space_is_big = at.get_space().is_none_or(|space| space.is_big_endian());
    if !matches!(first.width, 1 | 2) || at.get_offset() % WHOLE as u64 == 0 || space_is_big {
        return None;
    }
    let locked = |access: &Access| {
        data.obank().get(access.op).is_some_and(|op| op.get_addlflags() & crate::op::pcodeop_addlflags::special_prop != 0)
    };
    if let Some(count) = split_read(&run) {
        if run[..count].iter().any(locked) {
            return None;
        }
        let whole = whole_access(data, op, &at, None)?;
        let word = data.obank().get(whole)?.get_out()?;
        for piece in &run[..count] {
            let out = data.obank().get(piece.op)?.get_out()?;
            if !data.vbank().get(out)?.has_no_descend() {
                let low = data.new_constant(4, piece.at.get_offset().wrapping_sub(at.get_offset()));
                let part = insert_before(data, piece.op, CPUI_SUBPIECE, piece.width, &[word, low]);
                data.total_replace(out, part).ok()?;
            }
            data.op_destroy(piece.op);
        }
    } else {
        let (count, values) = split_write(data, &run)?;
        if run[..count].iter().any(locked) || first.value.is_some() && follows_its_read(data, first) {
            return None;
        }
        let last = run[count - 1].op;
        let mut word = values[0];
        for &high in &values[1..] {
            let width = size(data, word) + size(data, high);
            word = insert_before(data, last, CPUI_PIECE, width, &[high, word]);
        }
        whole_access(data, last, &at, Some(word))?;
        for piece in &run[..count] {
            data.op_destroy(piece.op);
        }
    }
    if !data.has_pending_comment(NOTE) {
        data.warning_header(NOTE);
    }
    Some(())
}

impl Rule for RuleSplitAccess {
    fn get_op_list(&self) -> Vec<kuna_num::opcodes::OpCode> {
        vec![CPUI_CALLOTHER]
    }

    fn clone_rule(&self, groups: &ActionGroupList) -> Option<Box<dyn Rule>> {
        groups
            .contains(&self.group)
            .then(|| Box::new(Self::new(self.group.clone())) as Box<dyn Rule>)
    }

    fn apply_op(&mut self, op: OpId, data: &mut Funcdata) -> i32 {
        if !data.get_arch().natural_ops || access(data, op).is_err() {
            return 0;
        }
        i32::from(join(op, data).is_some())
    }
}
