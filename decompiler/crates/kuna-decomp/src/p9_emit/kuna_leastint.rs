//! (kuna) The least `int` has no literal in C.
//!
//! `-0x80000000` negates the `unsigned int` 0x80000000 and stays unsigned, so
//! `return -0x80000000 << n;` from a function returning `long` lost the sign that
//! `shl; cltq` keeps, and `x + -0x80000000 <= y` compared unsigned values. Where the sign
//! of the expression around it counts, it prints as `(int)0x80000000`, and the least
//! `long` as `(long)0x8000000000000000`.

use kuna_num::opcodes::OpCode::*;

use crate::context::OpId;
use crate::funcdata::Funcdata;

/// Is `value` a `long` that prints as the negative of an `unsigned int`? `-0xffffff01` is
/// 0xff in C, and `-0xffffff01L` the `long`.
pub(crate) fn negates_a_word(value: u64, size: i32) -> bool {
    let magnitude = value.wrapping_neg();
    size == 8 && value >> 63 != 0 && (0x8000_0000..=0xffff_ffff).contains(&magnitude)
}

/// Is the `size`-byte constant `value` the least integer of its width, read by `op` in an
/// expression whose sign counts?
pub(crate) fn reads_sign(data: &Funcdata, value: u64, size: i32, op: OpId) -> bool {
    if !matches!(size, 4 | 8) || value != 1 << (8 * size - 1) {
        return false;
    }
    let mut at = op;
    for _ in 0..8 {
        let Some(reader) = data.obank().get(at) else { return false };
        match reader.code() {
            CPUI_INT_SLESS | CPUI_INT_SLESSEQUAL | CPUI_INT_SRIGHT | CPUI_INT_SDIV | CPUI_INT_SREM | CPUI_INT_SEXT
            | CPUI_FLOAT_INT2FLOAT => return true,
            CPUI_INT_LEFT | CPUI_INT_ADD | CPUI_INT_SUB | CPUI_INT_MULT | CPUI_INT_2COMP | CPUI_INT_NEGATE | CPUI_INT_AND
            | CPUI_INT_OR | CPUI_INT_XOR | CPUI_COPY | CPUI_CAST => {}
            _ => return false,
        }
        let Some(out) = reader.get_out().and_then(|out| data.vbank().get(out)).filter(|out| out.is_implied()) else { return false };
        let Some(next) = out.descend_iter().find(|&next| data.obank().get(next).is_some_and(|next| !next.is_dead())) else { return false };
        at = next;
    }
    false
}
