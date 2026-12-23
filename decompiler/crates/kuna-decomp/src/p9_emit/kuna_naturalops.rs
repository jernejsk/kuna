//! (kuna `naturalops`) Print integer operators the way C is written.
//!
//! The analysis keeps one form of each operation, and that form reads backwards:
//! a comparison has only "less than", so its constant lands on the left; a
//! subtraction of a product is an addition of a negative one; a constant prints in
//! the base its own digits suggest.
//!
//! ```text
//!   if (0x30 <= c)          if (c >= 0x30)
//!   if (n <= -1)            if (n < 0)
//!   v3 + v15 * -8           v3 - v15 * 8
//!   v3 + -0x80              v3 - 0x80
//!   t / 0xe10 % 0x3c        t / 3600 % 60
//!   reg = reg | 6           reg |= 6            (a volatile register)
//!   *(int *)(a + i * 4)     ((int *)a)[i]
//!   for (..; i = i + 1)     for (..; i++)
//! ```
//!
//! The value is the same in every case. The range tests of
//! [`crate::p9_emit::kuna_rangetest`] keep their order, `0x30 <= c && c <= 0x39`.

use std::rc::Rc;

use kuna_base::address::calc_mask;
use kuna_num::opcodes::OpCode::*;

use crate::context::{OpId, VarnodeId};
use crate::dtype::type_metatype::{TYPE_FLOAT, TYPE_INT, TYPE_UINT, TYPE_UNKNOWN};
use crate::dtype::Datatype;
use crate::funcdata::Funcdata;
use crate::printc::{display_format, tokens};
use crate::printlanguage::OpToken;

/// The largest power of two that is a count and not a mask or a size.
const DECIMAL_POWER: u64 = 1024;

/// How one binary operator prints instead.
pub(crate) enum Natural {
    /// `left tok right`, or `left tok 0`.
    Compare { tok: &'static OpToken, left: VarnodeId, right: Option<VarnodeId> },
    /// `left - value`
    MinusConstant { left: VarnodeId, value: u64, size: i32 },
    /// `left - factor * value`, for the product `product`.
    MinusProduct { left: VarnodeId, product: OpId, factor: VarnodeId, value: u64, size: i32 },
    /// The constant right operand in decimal.
    Decimal,
}

/// The value of the constant `vn` that `op` reads as a plain integer.
fn integer(fd: &Funcdata, vn: VarnodeId, op: OpId, signed_only: bool) -> Option<u64> {
    let node = fd.vbank().get(vn)?;
    if !node.is_constant() || node.is_annotation() || node.get_size() > 8 {
        return None;
    }
    let ty = fd.vn_type_read_facing(vn, op);
    let plain = !ty.is_enum_type()
        && !ty.is_char_print()
        && ty.get_display_format() == display_format::NONE
        && fd.vn_high_display_format(vn) == display_format::NONE
        && (ty.get_metatype() == TYPE_INT || !signed_only && ty.get_metatype() == TYPE_UINT);
    plain.then(|| node.get_offset())
}

/// The magnitude of the constant `vn` when it prints as a negative number that has a
/// positive counterpart.
fn negative(fd: &Funcdata, vn: VarnodeId, op: OpId) -> Option<u64> {
    let value = integer(fd, vn, op, true)?;
    let mask = calc_mask(fd.vbank().get(vn)?.get_size());
    let magnitude = value.wrapping_neg() & mask;
    (value > mask >> 1 && magnitude <= mask >> 1).then_some(magnitude)
}

fn mirrored(tok: &'static OpToken) -> Option<&'static OpToken> {
    Some(match tok.print1 {
        "<" => &tokens::GREATER_THAN,
        "<=" => &tokens::GREATER_EQUAL,
        ">" => &tokens::LESS_THAN,
        ">=" => &tokens::LESS_EQUAL,
        _ => return None,
    })
}

fn compare(fd: &Funcdata, tok: &'static OpToken, op: OpId) -> Option<Natural> {
    let test = fd.obank().get(op)?;
    let (a, b) = (test.get_in(0)?, test.get_in(1)?);
    let literal = |vn: VarnodeId| fd.vbank().get(vn).is_some_and(|v| v.is_constant());
    let flipped = mirrored(tok)?;
    let (tok, left, right) = match (literal(a), literal(b)) {
        (true, false) => (flipped, b, a),
        (false, true) => (tok, a, b),
        _ => return None,
    };
    let signed = matches!(test.code(), CPUI_INT_SLESS | CPUI_INT_SLESSEQUAL);
    let unsigned = matches!(test.code(), CPUI_INT_LESS | CPUI_INT_LESSEQUAL);
    let value = (signed || unsigned).then(|| integer(fd, right, op, signed)).flatten();
    let ones = calc_mask(fd.vbank().get(right)?.get_size());
    let zero: Option<&'static OpToken> = match (value, tok.print1) {
        (Some(1), ">=") => Some(&tokens::GREATER_THAN),
        (Some(1), "<") => Some(if signed { &tokens::LESS_EQUAL } else { &tokens::EQUAL }),
        (Some(v), ">") if signed && v == ones => Some(&tokens::GREATER_EQUAL),
        (Some(v), "<=") if signed && v == ones => Some(&tokens::LESS_THAN),
        _ => None,
    };
    match zero {
        Some(tok) => Some(Natural::Compare { tok, left, right: None }),
        None => (left == b).then_some(Natural::Compare { tok, left, right: Some(right) }),
    }
}

fn minus(fd: &Funcdata, op: OpId) -> Option<Natural> {
    let add = fd.obank().get(op)?;
    let (a, b) = (add.get_in(0)?, add.get_in(1)?);
    let size = fd.vbank().get(add.get_out()?)?.get_size();
    if add.code() != CPUI_INT_ADD || !matches!(size, 4 | 8) {
        return None;
    }
    if let Some(value) = negative(fd, b, op) {
        return Some(Natural::MinusConstant { left: a, value, size });
    }
    [(a, b), (b, a)].into_iter().find_map(|(left, term)| {
        let node = fd.vbank().get(term).filter(|v| v.is_implied())?;
        let product = node.get_def()?;
        let mult = fd.obank().get(product).filter(|m| m.code() == CPUI_INT_MULT)?;
        let value = negative(fd, mult.get_in(1)?, product)?;
        Some(Natural::MinusProduct { left, product, factor: mult.get_in(0)?, value, size })
    })
}

/// The update `reg = reg OP value` that the volatile write `op` makes, as the token of
/// `reg OP= value`, the operator and `value`. Both forms read and write `reg` once.
pub(crate) fn volatile_update(fd: &Funcdata, op: OpId) -> Option<(&'static OpToken, OpId, VarnodeId)> {
    let write = fd.obank().get(op)?;
    let implied = |vn: VarnodeId| fd.vbank().get(vn).filter(|v| v.is_implied()).and_then(|v| v.get_def());
    let inner = implied(write.get_in(2)?)?;
    let update = fd.obank().get(inner)?;
    let tok = match update.code() {
        CPUI_INT_AND => &tokens::ANDEQUAL,
        CPUI_INT_OR => &tokens::OREQUAL,
        CPUI_INT_XOR => &tokens::XOREQUAL,
        CPUI_INT_ADD => &tokens::PLUSEQUAL,
        CPUI_INT_SUB => &tokens::MINUSEQUAL,
        _ => return None,
    };
    let location = |vn: VarnodeId| fd.vbank().get(vn).map(|v| v.get_addr().clone());
    let target = location(write.get_in(1)?)?;
    let size = fd.vbank().get(write.get_in(2)?)?.get_size();
    let reads_target = |vn: VarnodeId| {
        implied(vn).and_then(|id| fd.obank().get(id)).is_some_and(|read| {
            read.code() == CPUI_CALLOTHER
                && read.get_in(0).and_then(|id| fd.vbank().get(id)).is_some_and(|id| {
                    id.is_constant() && id.get_offset() == u64::from(crate::userop::BUILTIN_VOLATILE_READ)
                })
                && read.get_in(1).and_then(location) == Some(target.clone())
                && fd.vbank().get(vn).is_some_and(|v| v.get_size() == size)
        })
    };
    let (a, b) = (update.get_in(0)?, update.get_in(1)?);
    if reads_target(a) {
        return Some((tok, inner, b));
    }
    (update.code() != CPUI_INT_SUB && reads_target(b)).then_some((tok, inner, a))
}

/// An access of one element of an array whose base has no pointer type.
pub(crate) struct Element {
    /// The cast to the element's pointer type, and that type.
    pub cast: OpId,
    pub pointer: Rc<Datatype>,
    pub base: (VarnodeId, OpId),
    pub index: (VarnodeId, OpId),
}

/// The `width`-byte access at `address`, `(T *)(base + index * sizeof(T))`, as an element.
pub(crate) fn element(fd: &Funcdata, address: VarnodeId, width: i32) -> Option<Element> {
    let implied = |vn: VarnodeId, code| {
        let id = fd.vbank().get(vn).filter(|v| v.is_implied())?.get_def()?;
        fd.obank().get(id).filter(|op| op.code() == code).map(|op| (id, op))
    };
    let (cast, op) = implied(address, CPUI_CAST)?;
    let pointer = fd.vn_type_def_facing(address);
    let pointee = pointer.get_ptr_to()?;
    if width < 2 || pointee.get_size() != width || !matches!(pointee.get_metatype(), TYPE_INT | TYPE_UINT | TYPE_FLOAT | TYPE_UNKNOWN) {
        return None;
    }
    let (sum, add) = implied(op.get_in(0)?, CPUI_INT_ADD)?;
    let (a, b) = (add.get_in(0)?, add.get_in(1)?);
    [(a, b), (b, a)].into_iter().find_map(|(base, term)| {
        let (product, mult) = implied(term, CPUI_INT_MULT)?;
        let scale = fd.vbank().get(mult.get_in(1)?).filter(|v| v.is_constant())?;
        if scale.get_offset() != width as u64 {
            return None;
        }
        // `(T *)(int)p` is `(T *)p`.
        let base = match implied(base, CPUI_CAST) {
            Some((id, inner)) if fd.vn_type_read_facing(inner.get_in(0)?, id).get_ptr_to().is_some() => (inner.get_in(0)?, id),
            _ => (base, sum),
        };
        Some(Element { cast, pointer: Rc::clone(&pointer), base, index: (mult.get_in(0)?, product) })
    })
}

/// How many steps the loop update `step` moves the variable that `out` belongs to, and
/// whether down: `i + 1`, `i + -2`, `&p[1]`.
pub(crate) fn advance(fd: &Funcdata, step: OpId, out: VarnodeId) -> Option<(u64, bool)> {
    let op = fd.obank().get(step)?;
    let high = |vn: VarnodeId| fd.vbank().get(vn).and_then(|v| v.get_high());
    if !matches!(op.code(), CPUI_INT_ADD | CPUI_PTRADD) || high(op.get_in(0)?).is_none() || high(op.get_in(0)?) != high(out) {
        return None;
    }
    if op.code() == CPUI_PTRADD {
        let size = i64::from(fd.vn_type_def_facing(out).get_ptr_to()?.get_size());
        if fd.vbank().get(op.get_in(2)?)?.get_offset() as i64 != size {
            return None;
        }
    } else if !matches!(fd.vn_type_def_facing(out).get_metatype(), TYPE_INT | TYPE_UINT) {
        return None;
    }
    let by = fd.vbank().get(op.get_in(1)?).filter(|v| v.is_constant() && v.get_size() <= 8)?;
    let mask = calc_mask(by.get_size());
    let down = by.get_offset() > mask >> 1;
    let count = if down { by.get_offset().wrapping_neg() & mask } else { by.get_offset() };
    (count != 0).then_some((count, down))
}

pub(crate) fn plan(fd: &Funcdata, tok: &'static OpToken, op: OpId) -> Option<Natural> {
    match tok.print1 {
        "<" | "<=" | ">" | ">=" => compare(fd, tok, op),
        "+" => minus(fd, op),
        "/" | "%" => {
            let divisor = fd.obank().get(op)?.get_in(1)?;
            let value = integer(fd, divisor, op, false)?;
            let count = value <= 0x7fff_ffff && (value <= DECIMAL_POWER || !value.is_power_of_two());
            count.then_some(Natural::Decimal)
        }
        _ => None,
    }
}
