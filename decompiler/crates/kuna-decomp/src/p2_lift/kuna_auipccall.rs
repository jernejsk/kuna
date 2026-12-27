//! (kuna) RISC-V's far call, `auipc ra,hi; jalr ra,lo(ra)`, as a call to its target.
//!
//! The pair is how a compiler spells every call of a relocatable object and every
//! call past `jal`'s reach. The `jalr` alone calls a computed address, which only
//! `ActionDeindirect` resolved, after the arguments of the call were recovered: the
//! callee's declaration did not reach the call (`atoi(s)` printed as `atoi()`), and the
//! flow ran past a callee that does not return into the bytes behind the function.
//! Read while the flow is followed, the pair is the direct call it stands for.

use kuna_base::address::Address;
use kuna_base::types::int4;
use kuna_num::opcodes::OpCode;

use crate::context::{OpId, VarnodeId};
use crate::funcdata::Funcdata;

/// `auipc` is four bytes and stands directly in front of the `jalr`.
const PAIR: u64 = 4;

/// The address the CALLIND `op` of RISC-V code calls, when its own instruction and the one before form it
/// from constants.
pub(crate) fn target(data: &Funcdata, op: OpId) -> Option<Address> {
    let call = data.obank().get(op)?;
    let at = call.get_addr();
    let to = value(data, op, call.get_in(0)?, at.get_offset(), 8)?;
    Some(Address::new(at.get_space()?.clone(), to))
}

/// The value of `vn` where `reader` reads it.
fn value(data: &Funcdata, reader: OpId, vn: VarnodeId, call: u64, depth: int4) -> Option<u64> {
    let v = data.vbank().get(vn)?;
    if v.is_constant() {
        return Some(v.get_offset());
    }
    if depth == 0 {
        return None;
    }
    let (addr, size) = (v.get_addr().clone(), v.get_size());
    let mut cur = reader;
    loop {
        cur = data.obank().dead_prev(cur).or_else(|| data.obank().op_before(cur))?;
        let op = data.obank().get(cur)?;
        let from = op.get_addr().get_offset();
        if from != call && from.checked_add(PAIR) != Some(call) {
            return None;
        }
        let Some(out) = op.get_out().and_then(|out| data.vbank().get(out)) else { continue };
        if out.get_addr() != &addr || out.get_size() != size {
            if out.intersects(v) {
                return None;
            }
            continue;
        }
        let mut input = |slot| value(data, cur, op.get_in(slot)?, call, depth - 1);
        let whole = match op.code() {
            OpCode::CPUI_COPY => input(0)?,
            OpCode::CPUI_INT_ADD => input(0)?.wrapping_add(input(1)?),
            OpCode::CPUI_INT_AND => input(0)? & input(1)?,
            OpCode::CPUI_INT_NEGATE => !input(0)?,
            OpCode::CPUI_INT_LEFT => input(0)?.checked_shl(input(1)?.try_into().ok()?)?,
            _ => return None,
        };
        return Some(whole & kuna_base::address::calc_mask(size));
    }
}
