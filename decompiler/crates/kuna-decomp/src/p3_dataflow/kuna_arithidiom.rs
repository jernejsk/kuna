//! Multiplications by a reciprocal that are a division, a remainder or a
//! divisibility test, beyond the shapes `RuleDivOpt` and `RuleModOpt` read.
//!
//! ```text
//!   x * 0xaaaaaaab <= 0x55555555                =>  x % 3 == 0
//!   ror(x * 0xcccccccd, 1) <= 0x19999999        =>  x % 10 == 0
//!   ror(x * 0xaaaaaaab + 0x2aaaaaaa, 1) <= 0x2aaaaaaa   =>  x s% 6 == 0
//!   (zext(x) * 0x24924924a0000000) >> 64        =>  x / 7       (clang)
//!   ((x - h >> 1) + h) >> 2, h = x * 0x2492492492492493 >> 64   =>  x / 7
//!   (x * 0xcd >> 10 & 0xfe) * 5                 =>  (x / 10) * 10
//!   x / 60 + (x / 3600) * -60                   =>  (x / 60) % 60
//!   (q * 16 - q) * -4                           =>  q * -60
//! ```
//!
//! and the ways an instruction set without a bit test asks for one: shift the bit
//! into the sign (`lsls r3,r2,#21; bmi`), or down to bit 0.
//!
//! ```text
//!   x << 21 s< 0                                =>  (x & 0x400) != 0
//!   (x >> 5 & 1) == 0                           =>  (x & 0x20) == 0
//!   x << 21 == 0                                =>  (x & 0x7ff) == 0
//! ```
//!
//! Every rewrite holds for all values of `x`, which the constants alone decide;
//! a multiplication that only comes close is left as it is.

use kuna_base::address::calc_mask;
use kuna_num::opcodes::OpCode::{self, *};

use crate::action::{ActionGroupList, Rule};
use crate::context::{OpId, VarnodeId};
use crate::funcdata::Funcdata;
use crate::kuna_divnarrow::{constant, def, insert_before, is_free, size, wide_constant, MAX_DEPTH};

pub struct RuleArithIdiom {
    group: String,
}

impl RuleArithIdiom {
    pub fn new(group: impl Into<String>) -> Self {
        Self { group: group.into() }
    }
}

fn set_op(data: &mut Funcdata, op: OpId, code: OpCode, inputs: &[VarnodeId]) {
    data.op_set_all_input(op, inputs).expect("arithidiom: inputs");
    data.op_set_opcode(op, crate::typeop::seam_type_op_for(code));
}

/// [`set_op`] after dead code has been removed: what only fed the old inputs goes too.
pub(super) fn replace_late(data: &mut Funcdata, op: OpId, code: OpCode, inputs: &[VarnodeId]) {
    let old: Vec<VarnodeId> = data.obank().get(op).map_or(Vec::new(), |op| (0..op.num_input()).filter_map(|slot| op.get_in(slot)).collect());
    set_op(data, op, code, inputs);
    let mut scratch = Vec::new();
    for vn in old {
        let unread = data.vbank().get(vn).is_some_and(|vn| vn.is_written() && vn.has_no_descend() && !vn.is_auto_live());
        if let Some(def) = data.vbank().get(vn).and_then(|vn| vn.get_def()).filter(|_| unread) {
            data.op_destroy_recursive(def, &mut scratch);
        }
    }
}

/// Is `vn` read by comparisons alone? A shifted value that is also used as one keeps
/// its name in both places.
fn only_tested(data: &Funcdata, vn: VarnodeId) -> bool {
    let Some(value) = data.vbank().get(vn) else { return false };
    value.descend_iter().into_iter().all(|reader| {
        data.obank().get(reader).is_some_and(|op| {
            matches!(
                op.code(),
                CPUI_INT_LESS | CPUI_INT_LESSEQUAL | CPUI_INT_SLESS | CPUI_INT_SLESSEQUAL | CPUI_INT_EQUAL | CPUI_INT_NOTEQUAL
            )
        })
    })
}

/// The operands of a two-input op, a constant one second.
pub(super) fn operands(data: &Funcdata, op: &crate::op::PcodeOp) -> Option<(VarnodeId, VarnodeId)> {
    let (a, b) = (op.get_in(0)?, op.get_in(1)?);
    Some(if constant(data, a).is_some() { (b, a) } else { (a, b) })
}

/// `vn` as `base * factor`, modulo its width.
fn scaled(data: &Funcdata, vn: VarnodeId) -> (VarnodeId, u64) {
    let mask = calc_mask(size(data, vn));
    let term = || {
        let op = def(data, vn)?;
        match op.code() {
            CPUI_INT_MULT => {
                let (base, factor) = operands(data, op)?;
                Some((base, constant(data, factor)?))
            }
            CPUI_INT_LEFT => {
                let shift = constant(data, op.get_in(1)?)?;
                (shift < 64).then_some((op.get_in(0)?, (1u64 << shift) & mask))
            }
            CPUI_INT_2COMP => Some((op.get_in(0)?, mask)),
            _ => None,
        }
    };
    term().filter(|&(base, _)| constant(data, base).is_none()).unwrap_or((vn, 1))
}

/// `vn` as `base * factor + addend`, modulo its width.
fn linear(data: &Funcdata, vn: VarnodeId) -> (VarnodeId, u64, u64) {
    let sum = def(data, vn).filter(|op| op.code() == CPUI_INT_ADD).and_then(|op| operands(data, op));
    if let Some((term, addend)) = sum {
        if let Some(addend) = constant(data, addend) {
            let (base, factor) = scaled(data, term);
            return (base, factor, addend);
        }
    }
    let (base, factor) = scaled(data, vn);
    (base, factor, 0)
}

/// Do `a` and `b` hold the same value: one Varnode, or the same division twice?
fn same(data: &Funcdata, a: VarnodeId, b: VarnodeId) -> bool {
    a == b
        || match (def(data, a), def(data, b)) {
            (Some(x), Some(y)) => {
                x.code() == y.code()
                    && matches!(x.code(), CPUI_INT_DIV | CPUI_INT_SDIV)
                    && x.get_in(0) == y.get_in(0)
                    && size(data, a) == size(data, b)
                    && x.get_in(1).and_then(|vn| constant(data, vn)).is_some_and(|divisor| {
                        y.get_in(1).and_then(|vn| constant(data, vn)) == Some(divisor)
                    })
            }
            _ => false,
        }
}

/// The multiplicative inverse of odd `m` modulo 2^64.
fn inverse(m: u64) -> u64 {
    let mut inverse = m;
    for _ in 0..6 {
        inverse = inverse.wrapping_mul(2u64.wrapping_sub(m.wrapping_mul(inverse)));
    }
    inverse
}

/// Does `high` hold the low `turn` bits of `value` moved to the top, the other
/// half of `value` rotated right?
fn wraps_low_bits(data: &Funcdata, high: VarnodeId, value: VarnodeId, turn: u32, bits: u32) -> bool {
    let mask = calc_mask(size(data, value));
    let up = u64::from(bits - turn);
    let (base, factor, addend) = linear(data, value);
    let shifted = |vn: VarnodeId| {
        let (b, f, a) = linear(data, vn);
        b == base && f == (factor << up) & mask && a == (addend << up) & mask
    };
    let is_value = |vn: VarnodeId| vn == value || linear(data, vn) == (base, factor, addend);
    if shifted(high) {
        return true;
    }
    let Some(op) = def(data, high).filter(|op| op.code() == CPUI_INT_LEFT) else { return false };
    let (Some(low), Some(shift)) = (op.get_in(0), op.get_in(1).and_then(|vn| constant(data, vn))) else { return false };
    if shift != up {
        return false;
    }
    let low_bits = |vn: VarnodeId| {
        def(data, vn).filter(|op| op.code() == CPUI_INT_AND).and_then(|op| operands(data, op)).is_some_and(|(source, kept)| {
            is_value(source) && constant(data, kept) == Some((1u64 << turn) - 1)
        })
    };
    if is_value(low) || low_bits(low) {
        return true;
    }
    // x86 lifts `ror x,1` through the carry: `zext((x & 1) != 0) << 31`.
    turn == 1
        && def(data, low).filter(|op| op.code() == CPUI_INT_ZEXT).and_then(|op| def(data, op.get_in(0)?)).is_some_and(|test| {
            test.code() == CPUI_INT_NOTEQUAL
                && operands(data, test).is_some_and(|(bit, zero)| low_bits(bit) && constant(data, zero) == Some(0))
        })
}

/// `vn` as another value rotated right by some bits, none for `vn` itself.
fn rotated(data: &Funcdata, vn: VarnodeId) -> (VarnodeId, u32) {
    let bits = size(data, vn) as u32 * 8;
    let turned = || {
        let op = def(data, vn).filter(|op| matches!(op.code(), CPUI_INT_OR | CPUI_INT_ADD | CPUI_INT_XOR))?;
        let (a, b) = (op.get_in(0)?, op.get_in(1)?);
        [(a, b), (b, a)].into_iter().find_map(|(low, high)| {
            let right = def(data, low).filter(|op| op.code() == CPUI_INT_RIGHT)?;
            let value = right.get_in(0)?;
            let turn = u32::try_from(constant(data, right.get_in(1)?)?).ok()?;
            (0 < turn && turn < bits && wraps_low_bits(data, high, value, turn, bits)).then_some((value, turn))
        })
    };
    turned().unwrap_or((vn, 0))
}

/// The divisor of the test `ror(x * factor + addend, turn) <= bound` on `bits`
/// bits, and whether `x` is signed. With `odd` the inverse of `factor`, the
/// product is `x / odd` exactly for its multiples and larger for everything else,
/// and the rotation puts a quotient that is not a multiple of `2^turn` out of
/// reach the same way. The addend moves the signed quotients up from zero.
fn divisor(factor: u64, addend: u64, turn: u32, bound: u64, bits: u32) -> Option<(u64, bool)> {
    let mask = u64::MAX >> (64 - bits);
    if factor & 1 == 0 {
        return None;
    }
    let odd = inverse(factor) & mask;
    let whole = u128::from(odd) << turn;
    let half = 1u128 << (bits - 1);
    if whole < 3 || whole >= half {
        return None;
    }
    if addend == 0 {
        return (u128::from(bound) == u128::from(mask) / whole).then_some((whole as u64, false));
    }
    let addend = u128::from(addend);
    let exact = addend & ((1 << turn) - 1) == 0
        && u128::from(bound) == addend * 2 >> turn
        && addend * u128::from(odd) < half
        && (half / whole) << turn <= addend;
    exact.then_some((whole as u64, true))
}

/// `ror(x * m + a, r) <= k` as `x % d == 0`, and its negation.
fn divisibility(op: OpId, data: &mut Funcdata) -> Option<()> {
    let test = data.obank().get(op)?;
    let strict = test.code() == CPUI_INT_LESS;
    let (a, b) = (test.get_in(0)?, test.get_in(1)?);
    let (value, bound, inside) = match (constant(data, a), constant(data, b)) {
        (None, Some(k)) => (a, if strict { k.checked_sub(1)? } else { k }, true),
        (Some(k), None) => (b, if strict { k } else { k.checked_sub(1)? }, false),
        _ => return None,
    };
    let bits = size(data, value) as u32 * 8;
    if bits > 64 {
        return None;
    }
    let (product, turn) = rotated(data, value);
    let (x, factor, addend) = linear(data, product);
    if factor == 1 || is_free(data, x) {
        return None;
    }
    let (divisor, signed) = divisor(factor, addend, turn, bound, bits)?;
    let width = size(data, x);
    let divisor = data.new_constant(width, divisor);
    let code = if signed { CPUI_INT_SREM } else { CPUI_INT_REM };
    let remainder = insert_before(data, op, code, width, &[x, divisor]);
    let zero = data.new_constant(width, 0);
    replace_late(data, op, if inside { CPUI_INT_EQUAL } else { CPUI_INT_NOTEQUAL }, &[remainder, zero]);
    Some(())
}

/// `x s>> n` for `n` at or past the width, as `x s>> (width - 1)`. ARM encodes
/// `asr #32` for the sign of a word; C leaves the shift undefined, except where `x`
/// is promoted to a wider `int`.
fn whole_shift(op: OpId, data: &mut Funcdata) -> Option<()> {
    let shift = data.obank().get(op)?;
    let last = u64::try_from(size(data, shift.get_in(0)?)).ok()?.max(4) * 8 - 1;
    constant(data, shift.get_in(1)?).filter(|&by| by > last)?;
    let last = data.new_constant(4, last);
    data.op_set_input(op, last, 1).ok()
}

/// The bytes of a value counted one by one and added, `cnt v0.8b; addv b0`, as one
/// POPCOUNT of the value, or of the bytes that are counted.
fn counted_bytes(op: OpId, data: &mut Funcdata) -> Option<()> {
    let sum = data.obank().get(op)?;
    let out = sum.get_out()?;
    let adds = |op: &crate::op::PcodeOp| op.code() == CPUI_INT_ADD;
    if size(data, out) != 1 {
        return None;
    }
    // The last addition sees them all.
    let partial = data
        .vbank()
        .get(out)?
        .descend_iter()
        .filter_map(|reader| data.obank().get(reader))
        .any(|reader| adds(reader) && reader.get_out().is_some_and(|out| size(data, out) == 1));
    if partial {
        return None;
    }
    let (mut work, mut whole, mut counted) = (vec![sum.get_in(0)?, sum.get_in(1)?], None, 0u64);
    while let Some(term) = work.pop() {
        let op = def(data, term)?;
        if adds(op) {
            work.extend([op.get_in(0)?, op.get_in(1)?]);
            continue;
        }
        let byte = Some(op).filter(|op| op.code() == CPUI_POPCOUNT)?.get_in(0)?;
        if size(data, byte) != 1 {
            return None;
        }
        let part = def(data, byte).filter(|op| op.code() == CPUI_SUBPIECE)?;
        let (mut x, mut bits) = (part.get_in(0)?, 8 * constant(data, part.get_in(1)?)?);
        if let Some(right) = def(data, x).filter(|op| op.code() == CPUI_INT_RIGHT) {
            bits += constant(data, right.get_in(1)?)?;
            x = right.get_in(0)?;
        }
        let at = 0xffu64.checked_shl(u32::try_from(bits).ok()?).filter(|_| bits % 8 == 0)?;
        if *whole.get_or_insert(x) != x || size(data, x) > 8 || is_free(data, x) || counted & at != 0 {
            return None;
        }
        counted |= at;
    }
    let mut x = whole?;
    let width = size(data, x);
    if data.vbank().get(x)?.get_nz_mask() & !counted & calc_mask(width) != 0 {
        let mask = data.new_constant(width, counted);
        x = insert_before(data, op, CPUI_INT_AND, width, &[x, mask]);
    }
    data.op_set_all_input(op, &[x]).ok()?;
    data.op_set_opcode(op, crate::typeop::seam_type_op_for(CPUI_POPCOUNT));
    Some(())
}

/// `or $0xff,%al` in front of a read of `eax`: the upper bytes of `x` joined with ones are
/// `x | 0xff`, where C has no 3 or 7 bytes to join.
fn ones_below(op: OpId, data: &mut Funcdata) -> Option<()> {
    let piece = data.obank().get(op)?;
    let (mut high, low, out) = (piece.get_in(0)?, piece.get_in(1)?, piece.get_out()?);
    let (low_size, width) = (size(data, low), size(data, out));
    if width > 8 || constant(data, low)? != calc_mask(low_size) {
        return None;
    }
    // `eax` zero-extends to `rax`.
    match def(data, high).map(|op| (op.code(), op.get_in(0), op.get_in(1))) {
        Some((CPUI_INT_ZEXT, Some(from), _)) => high = from,
        Some((CPUI_PIECE, Some(zero), Some(from))) if constant(data, zero) == Some(0) => high = from,
        _ => {}
    }
    let part = def(data, high).filter(|op| op.code() == CPUI_SUBPIECE)?;
    let (x, cut) = (part.get_in(0)?, constant(data, part.get_in(1)?)?);
    let whole = size(data, x);
    if cut != low_size as u64 || whole != low_size + size(data, high) || whole > width || whole.count_ones() != 1 || is_free(data, x) {
        return None;
    }
    let ones = data.new_constant(whole, calc_mask(low_size));
    if whole == width {
        set_op(data, op, CPUI_INT_OR, &[x, ones]);
    } else {
        let set = insert_before(data, op, CPUI_INT_OR, whole, &[x, ones]);
        data.op_set_all_input(op, &[set]).ok()?;
        data.op_set_opcode(op, crate::typeop::seam_type_op_for(CPUI_INT_ZEXT));
    }
    Some(())
}

/// The sign of the high part of `x * c`, for a positive `c`, as the sign of `x`: gcc and
/// clang read it to round a signed division.
fn product_sign(op: OpId, data: &mut Funcdata) -> Option<()> {
    let shift = data.obank().get(op)?;
    let high = shift.get_in(0)?;
    if constant(data, shift.get_in(1)?)? != 8 * size(data, high) as u64 - 1 {
        return None;
    }
    let part = def(data, high).filter(|op| op.code() == CPUI_SUBPIECE)?;
    let (whole, cut) = (part.get_in(0)?, constant(data, part.get_in(1)?)?);
    let product = def(data, whole).filter(|op| op.code() == CPUI_INT_MULT)?;
    if cut + size(data, high) as u64 != size(data, whole) as u64 {
        return None;
    }
    let (a, b) = (product.get_in(0)?, product.get_in(1)?);
    let (extended, factor) = [(a, b), (b, a)].into_iter().find_map(|(x, c)| Some((x, wide_constant(data, c, MAX_DEPTH)?)))?;
    let x = def(data, extended).filter(|op| op.code() == CPUI_INT_SEXT)?.get_in(0)?;
    let (bits, room) = (8 * size(data, x) as u32, 8 * size(data, whole) as u32);
    // The product fits, so its top bit is the sign of `x`, or 0 with it.
    if factor == 0 || 128 - factor.leading_zeros() + bits > room || is_free(data, x) || size(data, high) > size(data, x) {
        return None;
    }
    let by = data.new_constant(4, u64::from(bits) - 1);
    if size(data, high) == size(data, x) {
        set_op(data, op, CPUI_INT_SRIGHT, &[x, by]);
        return Some(());
    }
    let sign = insert_before(data, op, CPUI_INT_SRIGHT, size(data, x), &[x, by]);
    let low = data.new_constant(4, 0);
    set_op(data, op, CPUI_SUBPIECE, &[sign, low]);
    Some(())
}

/// `SEXT(top part of x) s>> n` as `x s>> n + bits cut`: gcc's `x / 2` reads the sign of `x`
/// this way, and a part of 6 bytes has no C type.
fn extended_part(op: OpId, data: &mut Funcdata) -> Option<()> {
    let shift = data.obank().get(op)?;
    let by = constant(data, shift.get_in(1)?)?;
    let wide = shift.get_in(0)?;
    let part = def(data, wide).filter(|op| op.code() == CPUI_INT_SEXT)?.get_in(0)?;
    let cut = def(data, part).filter(|op| op.code() == CPUI_SUBPIECE)?;
    let (mut x, mut bits) = (cut.get_in(0)?, 8 * constant(data, cut.get_in(1)?)?);
    if let Some(right) = def(data, x).filter(|op| matches!(op.code(), CPUI_INT_RIGHT | CPUI_INT_SRIGHT)) {
        bits = bits.checked_add(constant(data, right.get_in(1)?)?)?;
        x = right.get_in(0)?;
    }
    let width = size(data, x) as u64 * 8;
    if size(data, wide) != size(data, x) || is_free(data, x) || bits + 8 * size(data, part) as u64 != width || by.checked_add(bits)? >= width {
        return None;
    }
    let by = data.new_constant(4, by + bits);
    set_op(data, op, CPUI_INT_SRIGHT, &[x, by]);
    Some(())
}

/// The borrow of a two-word comparison with a constant below 2^32, `0 - x - b`:
/// `x != 0 || -x < ZEXT(b)` is `x != 0 || b`, and the opposite likewise.
fn borrow_test(op: OpId, data: &mut Funcdata) -> Option<()> {
    let test = data.obank().get(op)?;
    let either = test.code() == CPUI_BOOL_OR;
    let (a, b) = (test.get_in(0)?, test.get_in(1)?);
    let (carry, slot) = [(a, b, 1), (b, a, 0)].into_iter().find_map(|(first, second, slot)| {
        let zero_test = def(data, first)?;
        let x = match (zero_test.code(), either) {
            (CPUI_INT_NOTEQUAL, true) | (CPUI_INT_EQUAL, false) if constant(data, zero_test.get_in(1)?) == Some(0) => zero_test.get_in(0)?,
            (CPUI_INT_LESS, true) if constant(data, zero_test.get_in(0)?) == Some(0) => zero_test.get_in(1)?,
            _ => return None,
        };
        let second = def(data, second)?;
        let (low, high) = match (second.code(), either) {
            (CPUI_INT_LESS, true) => (second.get_in(0)?, second.get_in(1)?),
            (CPUI_INT_LESSEQUAL, false) => (second.get_in(1)?, second.get_in(0)?),
            _ => return None,
        };
        let negated = def(data, low)?;
        let of = match negated.code() {
            CPUI_INT_2COMP => negated.get_in(0)?,
            CPUI_INT_SUB if constant(data, negated.get_in(0)?) == Some(0) => negated.get_in(1)?,
            CPUI_INT_MULT if constant(data, negated.get_in(1)?) == Some(calc_mask(size(data, low))) => negated.get_in(0)?,
            _ => return None,
        };
        let widened = def(data, high).filter(|op| op.code() == CPUI_INT_ZEXT)?.get_in(0)?;
        let is_bool = def(data, widened).is_some_and(|op| op.is_calculated_bool());
        (of == x && is_bool && !is_free(data, widened)).then_some((widened, slot))
    })?;
    let borrow = if either { carry } else { insert_before(data, op, CPUI_BOOL_NEGATE, 1, &[carry]) };
    data.op_set_input(op, borrow, slot).ok()
}

/// The divisor `d` with `x * factor >> shift == x / d` for every `x` of `bits`
/// bits: `factor` exceeds `2^shift / d` by too little to reach the next quotient.
fn reciprocal(factor: u128, shift: u32, bits: u32) -> Option<u64> {
    if factor.is_power_of_two() || factor == 0 || shift >= 100 || bits == 0 || bits > 64 {
        return None;
    }
    let one = 1u128 << shift;
    let divisor = one.div_ceil(factor);
    let excess = factor.checked_mul(divisor)? - one;
    let largest = u128::from(u64::MAX >> (64 - bits));
    (2 < divisor && divisor <= largest && excess.checked_mul(largest)? < one).then_some(divisor as u64)
}

/// `vn >> extra` as `x / d`: a product shifted down, or its high part.
fn quotient(data: &Funcdata, vn: VarnodeId, extra: u32) -> Option<(VarnodeId, u64)> {
    let mut shift = extra;
    let mut vn = vn;
    // The narrowest value on the way has to hold all that is left of the product.
    let mut limits: Vec<(u32, u32)> = Vec::new();
    for _ in 0..4 {
        let op = def(data, vn)?;
        limits.push((shift, size(data, vn) as u32 * 8));
        match op.code() {
            CPUI_INT_RIGHT => shift += u32::try_from(constant(data, op.get_in(1)?)?).ok().filter(|&by| by < 128)?,
            CPUI_SUBPIECE => shift += u32::try_from(constant(data, op.get_in(1)?)?).ok().filter(|&by| by < 16)? * 8,
            CPUI_INT_ZEXT => {}
            CPUI_INT_MULT => {
                let (a, b) = (op.get_in(0)?, op.get_in(1)?);
                let wide = |vn| wide_constant(data, vn, MAX_DEPTH);
                let (wide_x, factor) = match (wide(a), wide(b)) {
                    (None, Some(factor)) => (a, factor),
                    (Some(factor), None) => (b, factor),
                    _ => return None,
                };
                let x = def(data, wide_x).filter(|op| op.code() == CPUI_INT_ZEXT).and_then(|op| op.get_in(0)).unwrap_or(wide_x);
                if is_free(data, x) || size(data, x) > 8 {
                    return None;
                }
                let bits = 64 - data.vbank().get(x)?.get_nz_mask().leading_zeros();
                let length = bits + 128 - factor.leading_zeros();
                // `limits` counts from the outside in: undo the shift each one is past.
                let whole = limits.iter().all(|&(outer, width)| length <= width + (shift - outer));
                return whole.then(|| reciprocal(factor, shift, bits)).flatten().map(|divisor| (x, divisor));
            }
            _ => return None,
        }
        vn = op.get_in(0)?;
    }
    None
}

/// A shifted product that is a division, computed at the width of its dividend.
fn division(op: OpId, data: &mut Funcdata) -> Option<()> {
    let out = data.obank().get(op)?.get_out()?;
    if data.obank().get(op)?.code() == CPUI_SUBPIECE && constant(data, data.obank().get(op)?.get_in(1)?) == Some(0) {
        return None;
    }
    let (x, divisor) = quotient(data, out, 0)?;
    let (width, wanted) = (size(data, x), size(data, out));
    let divisor = data.new_constant(width, divisor);
    if width == wanted {
        set_op(data, op, CPUI_INT_DIV, &[x, divisor]);
        return Some(());
    }
    let divided = insert_before(data, op, CPUI_INT_DIV, width, &[x, divisor]);
    if width < wanted {
        set_op(data, op, CPUI_INT_ZEXT, &[divided]);
    } else {
        let low = data.new_constant(4, 0);
        set_op(data, op, CPUI_SUBPIECE, &[divided, low]);
    }
    Some(())
}

/// `((x - h >> 1) + h) >> s` with `h = x * m >> n`, for `x` of `n` bits, as `x / d`.
///
/// The factor `2^n + m` has one bit too many for a register. `(x - h >> 1) + h` is
/// `x + h >> 1` without the carry, so the whole is `x * (2^n + m) >> n + 1 + s`.
fn carried_quotient(op: OpId, data: &mut Funcdata) -> Option<()> {
    let shifted = data.obank().get(op)?;
    let more = u32::try_from(constant(data, shifted.get_in(1)?)?).ok().filter(|&by| by < 32)?;
    let sum = def(data, shifted.get_in(0)?).filter(|op| op.code() == CPUI_INT_ADD)?;
    let (x, factor) = (0..2).find_map(|slot| {
        let (half, high) = (sum.get_in(slot)?, sum.get_in(1 - slot)?);
        let half = def(data, half).filter(|op| op.code() == CPUI_INT_RIGHT)?;
        if constant(data, half.get_in(1)?) != Some(1) {
            return None;
        }
        let rest = def(data, half.get_in(0)?)?;
        let x = match rest.code() {
            CPUI_INT_SUB if rest.get_in(1)? == high => rest.get_in(0)?,
            CPUI_INT_ADD => (0..2).find_map(|slot| {
                let minus = scaled(data, rest.get_in(slot)?);
                (minus == (high, calc_mask(size(data, high)))).then(|| rest.get_in(1 - slot))?
            })?,
            _ => return None,
        };
        let bits = size(data, x) as u32 * 8;
        let part = def(data, high).filter(|op| op.code() == CPUI_SUBPIECE && constant(data, op.get_in(1).unwrap_or(high)) == Some(u64::from(bits / 8)))?;
        let product = def(data, part.get_in(0)?).filter(|op| op.code() == CPUI_INT_MULT)?;
        let (a, b) = (product.get_in(0)?, product.get_in(1)?);
        let factor = [(a, b), (b, a)].into_iter().find_map(|(value, factor)| {
            let value = def(data, value).filter(|op| op.code() == CPUI_INT_ZEXT)?.get_in(0)?;
            (value == x).then(|| wide_constant(data, factor, MAX_DEPTH))?
        })?;
        (size(data, part.get_in(0)?) as u32 * 8 >= 2 * bits && factor < 1 << bits).then_some((x, factor + (1 << bits)))
    })?;
    let width = size(data, x);
    let bits = width as u32 * 8;
    if width > 8 || is_free(data, x) || size(data, shifted.get_out()?) != width {
        return None;
    }
    let divisor = data.new_constant(width, reciprocal(factor, bits + 1 + more, bits)?);
    set_op(data, op, CPUI_INT_DIV, &[x, divisor]);
    Some(())
}

/// `(q & ~(2^k - 1)) * c` for a quotient `q = x / d`, as `x / (d << k) * (c << k)`.
fn rounded_quotient(op: OpId, data: &mut Funcdata) -> Option<()> {
    let (value, factor) = operands(data, data.obank().get(op)?)?;
    let factor = constant(data, factor)?;
    let width = size(data, value);
    let mask = calc_mask(width);
    let and = def(data, value).filter(|op| op.code() == CPUI_INT_AND)?;
    let (whole, kept) = operands(data, and)?;
    let kept = constant(data, kept)?;
    let cleared = kept.trailing_zeros();
    let possible = data.vbank().get(whole)?.get_nz_mask();
    if width > 8 || !(1..=8).contains(&cleared) || possible & !kept & !((1 << cleared) - 1) != 0 {
        return None;
    }
    let divided = def(data, whole).filter(|op| op.code() == CPUI_INT_DIV);
    let (x, divisor) = match divided {
        Some(op) => (op.get_in(0)?, constant(data, op.get_in(1)?)?.checked_mul(1 << cleared)?),
        None => quotient(data, whole, cleared)?,
    };
    if size(data, x) > width || is_free(data, x) || divisor > calc_mask(size(data, x)) {
        return None;
    }
    let narrow = size(data, x);
    let divisor = data.new_constant(narrow, divisor);
    let mut divided = insert_before(data, op, CPUI_INT_DIV, narrow, &[x, divisor]);
    if narrow < width {
        divided = insert_before(data, op, CPUI_INT_ZEXT, width, &[divided]);
    }
    let factor = data.new_constant(width, (factor << cleared) & mask);
    set_op(data, op, CPUI_INT_MULT, &[divided, factor]);
    Some(())
}

/// `(x / d & ~(2^k - 1)) + (x / (d << k)) * c`: the mask is a product too.
fn rounded_term(op: OpId, data: &mut Funcdata) -> Option<()> {
    let add = data.obank().get(op)?;
    let divided = |vn: VarnodeId| {
        let op = def(data, vn).filter(|op| op.code() == CPUI_INT_DIV)?;
        Some((op.get_in(0)?, constant(data, op.get_in(1)?)?))
    };
    let (slot, whole, cleared) = (0..2).find_map(|slot| {
        let (masked, other) = (add.get_in(slot)?, add.get_in(1 - slot)?);
        let (value, kept) = def(data, masked).filter(|op| op.code() == CPUI_INT_AND).and_then(|op| operands(data, op))?;
        let kept = constant(data, kept)?;
        let cleared = kept.trailing_zeros();
        let (whole, _) = scaled(data, other);
        // For 5 the high half of the product is `x / 1.25`, and no division until it is shifted.
        let wanted = match divided(value) {
            Some((x, divisor)) => (x, divisor.checked_mul(1u64.checked_shl(cleared)?)?),
            None => quotient(data, value, cleared)?,
        };
        (cleared > 0 && kept == calc_mask(size(data, masked)) & (u64::MAX << cleared) && divided(whole) == Some(wanted))
            .then_some((slot, whole, cleared))
    })?;
    let width = size(data, whole);
    let factor = data.new_constant(width, 1 << cleared);
    let product = insert_before(data, op, CPUI_INT_MULT, width, &[whole, factor]);
    data.op_set_input(op, product, slot).ok()
}

/// `(b * m + b * n) * c` as `b * ((m + n) * c)`.
fn one_term(op: OpId, data: &mut Funcdata) -> Option<()> {
    let (value, factor) = operands(data, data.obank().get(op)?)?;
    let factor = constant(data, factor)?;
    let sum = def(data, value).filter(|op| op.code() == CPUI_INT_ADD)?;
    let ((a, m), (b, n)) = (scaled(data, sum.get_in(0)?), scaled(data, sum.get_in(1)?));
    let width = size(data, value);
    if (m, n) == (1, 1) || factor == calc_mask(width) || width > 8 || !same(data, a, b) || is_free(data, a) || constant(data, a).is_some() {
        return None;
    }
    let factor = data.new_constant(width, m.wrapping_add(n).wrapping_mul(factor) & calc_mask(width));
    set_op(data, op, CPUI_INT_MULT, &[a, factor]);
    Some(())
}

/// `q - (x / (d * c)) * c` for `q = x / d`, as `q % c`; and `x - (x / d) * d` where
/// the dividend is itself a quotient computed twice.
fn nested_remainder(op: OpId, data: &mut Funcdata) -> Option<()> {
    let add = data.obank().get(op)?;
    let (a, b) = (add.get_in(0)?, add.get_in(1)?);
    let mask = calc_mask(size(data, a));
    let (q, divisor) = [(a, b), (b, a)].into_iter().find_map(|(q, product)| {
        let (inner, factor) = scaled(data, product);
        let divisor = factor.wrapping_neg() & mask;
        if inner == product || divisor < 2 || divisor > mask >> 1 || is_free(data, q) {
            return None;
        }
        let inner = def(data, inner).filter(|op| op.code() == CPUI_INT_DIV)?;
        let (x, by) = (inner.get_in(0)?, constant(data, inner.get_in(1)?)?);
        if by == divisor {
            return (x != q && same(data, x, q)).then_some((q, divisor));
        }
        let outer = def(data, q).filter(|op| op.code() == CPUI_INT_DIV)?;
        let first = constant(data, outer.get_in(1)?)?;
        (outer.get_in(0)? == x && first.checked_mul(divisor) == Some(by)).then_some((q, divisor))
    })?;
    let divisor = data.new_constant(size(data, q), divisor);
    set_op(data, op, CPUI_INT_REM, &[q, divisor]);
    Some(())
}

/// `x << n` tested for its sign, as a test of bit `width - 1 - n` of `x`.
fn sign_bit(op: OpId, data: &mut Funcdata) -> Option<()> {
    let test = data.obank().get(op)?;
    let strict = test.code() == CPUI_INT_SLESS;
    let (a, b) = (test.get_in(0)?, test.get_in(1)?);
    let ones = calc_mask(size(data, a));
    let (value, negative) = match (constant(data, a), constant(data, b)) {
        (None, Some(0)) if strict => (a, true),
        (None, Some(k)) if !strict && k == ones => (a, true),
        (Some(0), None) if !strict => (b, false),
        (Some(k), None) if strict && k == ones => (b, false),
        _ => return None,
    };
    let (x, factor) = scaled(data, value);
    let top = (ones >> 1) + 1;
    if size(data, value) > 8 || factor < 2 || !factor.is_power_of_two() || is_free(data, x) || !only_tested(data, value) || holds_bitfields(data, x) {
        return None;
    }
    let code = if negative { CPUI_INT_NOTEQUAL } else { CPUI_INT_EQUAL };
    masked_test(data, op, x, top / factor, code);
    Some(())
}

/// Bits of `x` moved by a constant shift and compared with zero, as a test of them
/// in place.
fn moved_bits(op: OpId, data: &mut Funcdata) -> Option<()> {
    let test = data.obank().get(op)?;
    let code = test.code();
    let (value, zero) = operands(data, test)?;
    let width = size(data, value);
    if constant(data, zero) != Some(0) || width > 8 || !only_tested(data, value) {
        return None;
    }
    let ones = calc_mask(width);
    let moved = def(data, value)?;
    let (x, mask) = if moved.code() == CPUI_INT_AND {
        let (shifted, kept) = operands(data, moved)?;
        let kept = constant(data, kept)?;
        let right = def(data, shifted).filter(|op| op.code() == CPUI_INT_RIGHT)?;
        let by = u32::try_from(constant(data, right.get_in(1)?)?).ok()?;
        (right.get_in(0)?, kept.checked_shl(by).filter(|mask| mask >> by == kept && mask & !ones == 0)?)
    } else {
        let (x, factor) = scaled(data, value);
        if factor < 2 || !factor.is_power_of_two() {
            return None;
        }
        (x, ones / factor)
    };
    if is_free(data, x) || mask == 0 || holds_bitfields(data, x) {
        return None;
    }
    masked_test(data, op, x, mask, code);
    Some(())
}

/// Is `x` read out of a structure with bitfields? The moved bits of one are a member.
fn holds_bitfields(data: &Funcdata, x: VarnodeId) -> bool {
    let mut vn = x;
    for _ in 0..4 {
        let Some(node) = data.vbank().get(vn) else { return false };
        if node.get_type().has_bitfields() || node.descend_iter().into_iter().any(|op| data.vn_type_read_facing(vn, op).has_bitfields()) {
            return true;
        }
        let Some(op) = def(data, vn) else { return false };
        let Some(first) = op.get_in(i32::from(op.code() == CPUI_LOAD)) else { return false };
        match op.code() {
            CPUI_ZPULL | CPUI_SPULL => return true,
            CPUI_COPY | CPUI_CAST | CPUI_SUBPIECE | CPUI_INT_ZEXT | CPUI_INT_SEXT => vn = first,
            CPUI_LOAD => {
                let pointee = data.vbank().get(first).and_then(|pointer| pointer.get_type().get_ptr_to());
                return pointee.is_some_and(|pointee| pointee.has_bitfields());
            }
            _ => return false,
        }
    }
    false
}

fn masked_test(data: &mut Funcdata, op: OpId, x: VarnodeId, mask: u64, code: OpCode) {
    let width = size(data, x);
    let mask = data.new_constant(width, mask);
    let bits = insert_before(data, op, CPUI_INT_AND, width, &[x, mask]);
    let zero = data.new_constant(width, 0);
    replace_late(data, op, code, &[bits, zero]);
}

impl Rule for RuleArithIdiom {
    fn get_op_list(&self) -> Vec<OpCode> {
        vec![CPUI_INT_RIGHT, CPUI_INT_SRIGHT, CPUI_SUBPIECE, CPUI_INT_MULT, CPUI_INT_ADD, CPUI_BOOL_OR, CPUI_BOOL_AND, CPUI_PIECE]
    }

    fn clone_rule(&self, groups: &ActionGroupList) -> Option<Box<dyn Rule>> {
        groups
            .contains(&self.group)
            .then(|| Box::new(Self::new(self.group.clone())) as Box<dyn Rule>)
    }

    fn apply_op(&mut self, op: OpId, data: &mut Funcdata) -> i32 {
        let Some(code) = data.obank().get(op).map(|op| op.code()) else { return 0 };
        let done = match code {
            CPUI_INT_SRIGHT => whole_shift(op, data).or_else(|| extended_part(op, data)).or_else(|| product_sign(op, data)),
            CPUI_BOOL_OR | CPUI_BOOL_AND => borrow_test(op, data),
            CPUI_INT_RIGHT => division(op, data).or_else(|| carried_quotient(op, data)),
            CPUI_SUBPIECE => division(op, data),
            CPUI_PIECE => ones_below(op, data),
            CPUI_INT_MULT => rounded_quotient(op, data).or_else(|| one_term(op, data)),
            CPUI_INT_ADD => nested_remainder(op, data).or_else(|| rounded_term(op, data)).or_else(|| counted_bytes(op, data)),
            _ => None,
        };
        i32::from(done.is_some())
    }
}

/// The comparisons run in the cleanup pool. Until the conditions are structured, two
/// predicated instructions have to test the same value to be seen as opposites, and a
/// test in place reads all of `x` where the shifted bit let it be narrowed.
pub struct RuleTestIdiom {
    group: String,
}

impl RuleTestIdiom {
    pub fn new(group: impl Into<String>) -> Self {
        Self { group: group.into() }
    }
}

impl Rule for RuleTestIdiom {
    fn get_op_list(&self) -> Vec<OpCode> {
        vec![CPUI_INT_LESS, CPUI_INT_LESSEQUAL, CPUI_INT_SLESS, CPUI_INT_SLESSEQUAL, CPUI_INT_EQUAL, CPUI_INT_NOTEQUAL]
    }

    fn clone_rule(&self, groups: &ActionGroupList) -> Option<Box<dyn Rule>> {
        groups
            .contains(&self.group)
            .then(|| Box::new(Self::new(self.group.clone())) as Box<dyn Rule>)
    }

    fn apply_op(&mut self, op: OpId, data: &mut Funcdata) -> i32 {
        let Some(code) = data.obank().get(op).map(|op| op.code()) else { return 0 };
        let done = match code {
            CPUI_INT_LESS | CPUI_INT_LESSEQUAL => divisibility(op, data),
            CPUI_INT_SLESS | CPUI_INT_SLESSEQUAL => sign_bit(op, data),
            CPUI_INT_EQUAL | CPUI_INT_NOTEQUAL => moved_bits(op, data),
            _ => None,
        };
        i32::from(done.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every 8-bit and every 16-bit constant the matchers accept, on every input.
    #[test]
    fn an_accepted_reciprocal_divides_every_value() {
        let mut found = 0;
        for shift in 8..=13 {
            for factor in 1..0x400u128 {
                let Some(d) = reciprocal(factor, shift, 8) else { continue };
                found += 1;
                assert!((0..256u128).all(|x| x * factor >> shift == x / u128::from(d)), "{factor:#x} >> {shift} / {d}");
            }
        }
        assert!(found > 100, "{found}");
        assert_eq!(reciprocal(0xcccd, 19, 16), Some(10));
        assert_eq!(reciprocal(0x2492_4924_a000_0000, 64, 32), Some(7));
        // Close is not enough: 0xcccc is one short for the multiples of 10.
        assert_eq!(reciprocal(0xcccc, 19, 16), None);
        assert_eq!(reciprocal(0xcccccccd, 32, 32), None);
    }

    #[test]
    fn an_accepted_test_is_divisibility_on_every_value() {
        let (mut unsigned, mut signed) = (0, 0);
        for factor in (1..256u64).step_by(2) {
            for turn in 0..4u32 {
                for bound in 1..128u64 {
                    for addend in 0..128u64 {
                        let Some((d, is_signed)) = divisor(factor, addend, turn, bound, 8) else { continue };
                        *(if is_signed { &mut signed } else { &mut unsigned }) += 1;
                        for x in 0..=255u8 {
                            let value = x.wrapping_mul(factor as u8).wrapping_add(addend as u8).rotate_right(turn);
                            let divides = if is_signed { i32::from(x as i8) % d as i32 == 0 } else { u64::from(x) % d == 0 };
                            assert_eq!(u64::from(value) <= bound, divides, "{x} {factor} {addend} {turn} {bound} {d}");
                        }
                    }
                }
            }
        }
        assert!(unsigned > 60 && signed > 60, "{unsigned} {signed}");
    }
}
