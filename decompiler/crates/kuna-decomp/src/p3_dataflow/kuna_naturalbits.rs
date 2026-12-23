//! (kuna `naturalops`) Bit movements under the name they have in C.
//!
//! ```text
//!   x >> 24 | (x & 0xff0000) >> 8 | (x & 0xff00) << 8 | x << 24   =>  __builtin_bswap32(x)
//!   (x & 0x7ff) >> 10                                             =>  x >> 10 & 1
//! ```
//!
//! A byte swap is recognized by where each byte of the result comes from, so every
//! way to spell one (ARM `rev`, two `rev16` halves turned around, a rotate of a
//! 16-bit value) is the same to it. Both run in the cleanup pool: nothing that
//! follows bits has to know the call.

use kuna_base::address::calc_mask;
use kuna_num::opcodes::OpCode::*;

use crate::action::{ActionGroupList, Rule};
use crate::context::{OpId, VarnodeId};
use crate::funcdata::Funcdata;
use crate::kuna_arithidiom::{operands, replace_late};
use crate::kuna_divnarrow::{constant, def, insert_before, is_free, size};
use crate::userop::{BUILTIN_BSWAP16, BUILTIN_BSWAP32, BUILTIN_BSWAP64};

/// Operations followed from the result to the swapped value.
const MAX_DEPTH: u32 = 10;

/// One byte of a value: zero, or a byte of another value.
type Byte = Option<(VarnodeId, usize)>;

pub struct RuleNaturalBits {
    group: String,
}

impl RuleNaturalBits {
    pub fn new(group: impl Into<String>) -> Self {
        Self { group: group.into() }
    }
}

/// The bytes of `vn`, lowest first; its own when its definition does more than move them.
fn bytes(data: &Funcdata, vn: VarnodeId, depth: u32) -> Vec<Byte> {
    moved(data, vn, depth).unwrap_or_else(|| (0..size(data, vn) as usize).map(|at| Some((vn, at))).collect())
}

fn moved(data: &Funcdata, vn: VarnodeId, depth: u32) -> Option<Vec<Byte>> {
    let width = size(data, vn) as usize;
    if width > 8 || depth == 0 {
        return None;
    }
    let op = def(data, vn)?;
    let first = op.get_in(0)?;
    let amount = || constant(data, op.get_in(1)?);
    let whole = || amount().filter(|by| by % 8 == 0 && *by < width as u64 * 8).map(|by| by as usize / 8);
    let input = |vn| bytes(data, vn, depth - 1);
    Some(match op.code() {
        CPUI_INT_OR | CPUI_INT_ADD | CPUI_INT_XOR => {
            let (a, b) = (input(first), input(op.get_in(1)?));
            let joined: Option<Vec<Byte>> = a.into_iter().zip(b).map(|(x, y)| match (x, y) {
                (byte, None) | (None, byte) => Some(byte),
                _ => None,
            }).collect();
            joined?
        }
        CPUI_INT_AND => {
            let (value, kept) = operands(data, op)?;
            let kept = constant(data, kept)?;
            let masks: Vec<u64> = (0..width).map(|at| kept >> (at * 8) & 0xff).collect();
            if masks.iter().any(|&mask| mask != 0 && mask != 0xff) {
                return None;
            }
            input(value).into_iter().zip(masks).map(|(byte, mask)| byte.filter(|_| mask != 0)).collect()
        }
        CPUI_INT_LEFT => {
            let by = whole()?;
            std::iter::repeat(None).take(by).chain(input(first)).take(width).collect()
        }
        CPUI_INT_RIGHT => {
            let by = whole()?;
            input(first).into_iter().skip(by).chain(std::iter::repeat(None)).take(width).collect()
        }
        CPUI_INT_ZEXT => input(first).into_iter().chain(std::iter::repeat(None)).take(width).collect(),
        CPUI_PIECE => input(op.get_in(1)?).into_iter().chain(input(first)).take(width).collect(),
        CPUI_SUBPIECE if size(data, first) <= 8 => {
            let low = amount()? as usize;
            input(first).into_iter().skip(low).chain(std::iter::repeat(None)).take(width).collect()
        }
        _ => return None,
    })
}

/// A value reversed byte by byte, alone in the result or zero extended to it.
fn byte_swap(op: OpId, data: &mut Funcdata) -> Option<()> {
    let out = data.obank().get(op)?.get_out()?;
    let width = size(data, out) as usize;
    if !matches!(width, 2 | 4 | 8) {
        return None;
    }
    let bytes = bytes(data, out, MAX_DEPTH);
    let (source, _) = bytes[0]?;
    let used = bytes.iter().take_while(|byte| byte.is_some()).count();
    let id = match used {
        2 => BUILTIN_BSWAP16,
        4 => BUILTIN_BSWAP32,
        8 => BUILTIN_BSWAP64,
        _ => return None,
    };
    let reversed = bytes.iter().enumerate().all(|(at, &byte)| {
        if at < used { byte == Some((source, used - 1 - at)) } else { byte.is_none() }
    });
    if !reversed || source == out || is_free(data, source) || data.get_arch().types().is_none() {
        return None;
    }
    let used = used as i32;
    let value = if size(data, source) == used {
        source
    } else {
        let low = data.new_constant(4, 0);
        insert_before(data, op, CPUI_SUBPIECE, used, &[source, low])
    };
    let id = data.new_constant(4, u64::from(id));
    if used as usize == width {
        replace_late(data, op, CPUI_CALLOTHER, &[id, value]);
    } else {
        let swapped = insert_before(data, op, CPUI_CALLOTHER, used, &[id, value]);
        replace_late(data, op, CPUI_INT_ZEXT, &[swapped]);
    }
    Some(())
}

/// `(x & m) >> n` as `x >> n & (m >> n)`, for a field that ends up at bit 0.
fn field(op: OpId, data: &mut Funcdata) -> Option<()> {
    let shift = data.obank().get(op)?;
    let (masked, amount) = (shift.get_in(0)?, shift.get_in(1)?);
    let width = size(data, masked);
    let by = constant(data, amount).filter(|&by| width <= 8 && 0 < by && by < width as u64 * 8)?;
    let and = def(data, masked).filter(|op| op.code() == CPUI_INT_AND)?;
    let (x, kept) = operands(data, and)?;
    let kept = constant(data, kept)? >> by;
    if kept == 0 || !(kept + 1).is_power_of_two() || is_free(data, x) || data.lone_descend(masked).is_none() {
        return None;
    }
    let amount = data.new_constant(4, by);
    if kept == calc_mask(width) >> by {
        replace_late(data, op, CPUI_INT_RIGHT, &[x, amount]);
        return Some(());
    }
    let shifted = insert_before(data, op, CPUI_INT_RIGHT, width, &[x, amount]);
    let kept = data.new_constant(width, kept);
    replace_late(data, op, CPUI_INT_AND, &[shifted, kept]);
    Some(())
}

impl Rule for RuleNaturalBits {
    fn get_op_list(&self) -> Vec<kuna_num::opcodes::OpCode> {
        vec![CPUI_INT_OR, CPUI_INT_ADD, CPUI_INT_XOR, CPUI_PIECE, CPUI_INT_RIGHT]
    }

    fn clone_rule(&self, groups: &ActionGroupList) -> Option<Box<dyn Rule>> {
        groups
            .contains(&self.group)
            .then(|| Box::new(Self::new(self.group.clone())) as Box<dyn Rule>)
    }

    fn apply_op(&mut self, op: OpId, data: &mut Funcdata) -> i32 {
        if !data.get_arch().natural_ops {
            return 0;
        }
        let Some(code) = data.obank().get(op).map(|op| op.code()) else { return 0 };
        let done = if code == CPUI_INT_RIGHT { field(op, data) } else { byte_swap(op, data) };
        i32::from(done.is_some())
    }
}
