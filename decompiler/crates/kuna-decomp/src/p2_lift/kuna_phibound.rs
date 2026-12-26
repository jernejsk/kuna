//! (kuna) The bound of a switch index merged from two dispatches (P2 jump
//! tables).
//!
//! ARM's `memcpy` jumps into its row of loads twice, with `ip = r0 & 31` or
//! `ip = 32 - (r2 & 28)`, and from there on into a row of stores with whichever
//! `ip` it came with. Upstream bounds a MULTIEQUAL only when each input is a
//! masked value; a constant less a masked value is bounded as well. Falling from
//! one load to the next merges the two again at each.

use kuna_base::types::{int4, uintb};
use kuna_num::opcodes::OpCode;

use crate::context::{BlockId, VarnodeId};
use crate::funcdata::Funcdata;
use crate::jumptable::JumpBasic;
use crate::jumptable::JumpBasicModel;

/// A bound above this is no table's.
const MAX_BOUND: uintb = 1024;

/// How many blocks in front of a switch are searched for its checks.
const MAX_CHECKED_BLOCKS: usize = 64;

/// How many merges are looked through: one for each row an index falls past.
const MAX_MERGES: usize = 256;

/// The largest value of the MULTIEQUAL `vn` when each value it merges, through
/// other MULTIEQUALs too, is `x & #m` or `#c - (x & #m)` with `m <= c`, or beside one of
/// those a constant: `v = 256` on one path makes `v & 7` a 0 there. A check at the end of an
/// edge bounds the value that comes over it.
pub(crate) fn merged_bound(fd: &Funcdata, vn: VarnodeId) -> Option<uintb> {
    let mut seen = std::collections::BTreeSet::from([vn]);
    let mut open = vec![vn];
    let mut top = None;
    let mut fixed = 0;
    while let Some(vn) = open.pop() {
        if let Some(value) = constant(fd, vn) {
            fixed = fixed.max(value);
            continue;
        }
        let op = fd.obank().get(fd.vbank().get(vn)?.get_def()?)?;
        let kept = op.code() == OpCode::CPUI_COPY || op.code() == OpCode::CPUI_INDIRECT && !op.is_indirect_creation();
        if op.code() == OpCode::CPUI_INT_XOR && op.get_in(0) == op.get_in(1) {
            continue;
        }
        // `setne %dl` in a cleared register.
        if op.is_bool_output() {
            top = top.max(Some(1));
            continue;
        }
        let low = match op.code() {
            OpCode::CPUI_INT_ZEXT => op.get_in(0),
            OpCode::CPUI_PIECE if zero(fd, op.get_in(0)?) => op.get_in(1),
            _ => None,
        };
        if let Some(low) = low {
            open.extend(Some(low).filter(|&input| seen.insert(input)));
            continue;
        }
        if op.code() == OpCode::CPUI_MULTIEQUAL || kept {
            for slot in 0..if kept { 1 } else { op.num_input() } {
                let input = op.get_in(slot)?;
                if let Some(last) = (!kept).then(|| checked_on_edge(fd, op.get_parent()?, slot, input)).flatten() {
                    top = top.max(Some(last));
                } else if seen.insert(input) {
                    open.push(input);
                }
            }
            if seen.len() > MAX_MERGES {
                return None;
            }
        } else {
            top = top.max(Some(masked(fd, vn).or_else(|| constant_less_masked(fd, vn)).or_else(|| JumpBasic::masked_parts(fd, vn)).or_else(|| cut_down(fd, vn))?));
        }
    }
    top.map(|top: uintb| top.max(fixed)).filter(|&top| top <= MAX_BOUND)
}

/// The largest value that a check at the end of the edge lets `input` have: the counter of
/// `while (++i <= 5) switch (i)`.
fn checked_on_edge(fd: &Funcdata, block: BlockId, edge: int4, input: VarnodeId) -> Option<uintb> {
    let copied = fd.vbank().get(input)?.get_def().and_then(|def| fd.obank().get(def)).is_some_and(|op| op.code() == OpCode::CPUI_COPY);
    if copied || constant(fd, input).is_some() || !fd.get_arch().switch_multi_pred {
        return None;
    }
    let range = JumpBasicModel::guarded_input_range(fd, block, edge, input)?;
    let (low, high) = (range.get_min(), range.get_max());
    (!range.is_empty() && !range.is_full() && low <= high && high <= MAX_BOUND).then_some(high)
}

/// The smallest and the largest value that `vn` has at `block` when every path that leads there checks it, each
/// with a branch of its own: `if (c) { if (i > 5) return; } else if (i > 5) goto out; switch (i)`.
/// For `x & #m` a path may check an `x & #m` that it computes itself.
pub(crate) fn checked_on_each_path(fd: &Funcdata, block: BlockId, vn: VarnodeId) -> Option<(uintb, uintb)> {
    if !fd.get_arch().switch_multi_pred {
        return None;
    }
    let (vn, mask) = masked_value(fd, vn).map_or((vn, None), |(x, mask)| (x, Some(mask)));
    let mut open = vec![(block, vn)];
    let mut seen = std::collections::BTreeSet::from([(block, vn)]);
    let mut ends: Option<(uintb, uintb)> = None;
    let mut allow = |low: uintb, high: uintb| ends = Some(ends.map_or((low, high), |(first, last)| (first.min(low), last.max(high))));
    while let Some((block, vn)) = open.pop() {
        let edges = fd.bblocks_ref().block(block).size_in();
        if edges == 0 || seen.len() > MAX_CHECKED_BLOCKS {
            return None;
        }
        let merge = fd.vbank().get(vn)?.get_def().and_then(|def| fd.obank().get(def))
            .filter(|op| op.code() == OpCode::CPUI_MULTIEQUAL && op.get_parent() == Some(block));
        for edge in (0..edges).filter(|&edge| !never_taken(fd, block, edge)) {
            let value = merge.map_or(Some(vn), |merge| merge.get_in(edge))?;
            let copied = fd.vbank().get(value)?.get_def().and_then(|def| fd.obank().get(def)).filter(|op| op.code() == OpCode::CPUI_COPY);
            if let Some(known) = constant(fd, copied.and_then(|copy| copy.get_in(0)).unwrap_or(value)) {
                let known = mask.map_or(known, |mask| known & mask);
                if known > MAX_BOUND {
                    return None; // a destination, not a row
                }
                allow(known, known);
                continue;
            }
            let is_value = |tested| match mask {
                Some(mask) => masked_value(fd, tested) == Some((value, mask)),
                None => tested == value,
            };
            let range = JumpBasicModel::guarded_range(fd, block, edge, is_value)
                .filter(|range| !range.is_empty() && !range.is_full() && range.get_min() <= range.get_max() && range.get_max() <= MAX_BOUND);
            if let Some(range) = range {
                allow(range.get_min(), range.get_max());
                continue;
            }
            let before = (fd.bblocks_ref().block(block).get_in(edge), value);
            if seen.insert(before) {
                open.push(before);
            }
        }
    }
    ends
}

/// Does the branch at the start of the edge test a constant that sends it the other way?
fn never_taken(fd: &Funcdata, block: BlockId, edge: int4) -> bool {
    let from = fd.bblocks_ref().block(block).get_in(edge);
    let Some(branch) = fd.bb_op_tail(from).and_then(|op| fd.obank().get(op)).filter(|op| op.code() == OpCode::CPUI_CBRANCH) else { return false };
    let taken = (fd.bblocks_ref().block(block).get_in_rev_index(edge) == 1) != branch.is_boolean_flip();
    branch.get_in(1).and_then(|test| constant(fd, test)).is_some_and(|test| (test != 0) != taken)
}

/// `(x, m)` when `vn` is `x & #m`, also extended.
fn masked_value(fd: &Funcdata, mut vn: VarnodeId) -> Option<(VarnodeId, uintb)> {
    loop {
        let op = fd.obank().get(fd.vbank().get(vn)?.get_def()?)?;
        match op.code() {
            OpCode::CPUI_INT_ZEXT | OpCode::CPUI_COPY => vn = op.get_in(0)?,
            OpCode::CPUI_INT_AND => return Some((op.get_in(0)?, constant(fd, op.get_in(1)?)?)),
            _ => return None,
        }
    }
}

/// The values of the MULTIEQUAL `vn` when it merges constants alone, through other
/// MULTIEQUALs too: the states of `v = 1; for (..) switch (v & 7) case 1: v = 0;`.
pub(crate) fn merged_constants(fd: &Funcdata, vn: VarnodeId) -> Option<Vec<uintb>> {
    let mut seen = vec![vn];
    let mut values = std::collections::BTreeSet::new();
    let mut at = 0;
    while at < seen.len() {
        let vn = seen[at];
        at += 1;
        if let Some(value) = constant(fd, vn) {
            values.insert(value);
            continue;
        }
        let op = fd.obank().get(fd.vbank().get(vn)?.get_def()?)?;
        if seen.len() > MAX_MERGES || !matches!(op.code(), OpCode::CPUI_COPY | OpCode::CPUI_MULTIEQUAL) {
            return None;
        }
        for input in (0..op.num_input()).filter_map(|slot| op.get_in(slot)) {
            if !seen.contains(&input) {
                seen.push(input);
            }
        }
    }
    (values.len() > 1 && values.last() <= Some(&MAX_BOUND)).then(|| values.into_iter().collect())
}

/// Is `vn` zero, also as a part of an `x ^ x` that is not folded yet?
fn zero(fd: &Funcdata, mut vn: VarnodeId) -> bool {
    for _ in 0..8 {
        if constant(fd, vn) == Some(0) {
            return true;
        }
        let Some(op) = fd.vbank().get(vn).and_then(|vn| fd.obank().get(vn.get_def()?)) else { return false };
        match op.code() {
            OpCode::CPUI_INT_XOR => return op.get_in(0).is_some() && op.get_in(0) == op.get_in(1),
            OpCode::CPUI_COPY | OpCode::CPUI_SUBPIECE | OpCode::CPUI_INT_ZEXT => match op.get_in(0) {
                Some(from) => vn = from,
                None => return false,
            },
            _ => return false,
        }
    }
    false
}

/// The highest value of `vn`, `x >> #n` or `x / #n` of what `x` can hold.
pub(crate) fn cut_down(fd: &Funcdata, vn: VarnodeId) -> Option<uintb> {
    let op = fd.obank().get(fd.vbank().get(vn)?.get_def()?)?;
    if op.code() == OpCode::CPUI_INT_ZEXT {
        return cut_down(fd, op.get_in(0)?);
    }
    let by = constant(fd, op.get_in(1).filter(|_| matches!(op.code(), OpCode::CPUI_INT_RIGHT | OpCode::CPUI_INT_DIV))?)?;
    let most = kuna_base::address::coveringmask(fd.vbank().get(op.get_in(0)?)?.get_nz_mask());
    if op.code() == OpCode::CPUI_INT_DIV { most.checked_div(by) } else { Some(most.checked_shr(by as u32).unwrap_or(0)) }
}

/// `m` when `vn` is `x & #m`.
fn masked(fd: &Funcdata, vn: VarnodeId) -> Option<uintb> {
    let op = fd.obank().get(fd.vbank().get(vn)?.get_def()?)?;
    (op.code() == OpCode::CPUI_INT_AND).then(|| constant(fd, op.get_in(1)?))?
}

/// `c` when `vn` is `#c - (x & #m)`, also as `(x & #m) * #-1 + #c`, and does not wrap.
fn constant_less_masked(fd: &Funcdata, vn: VarnodeId) -> Option<uintb> {
    let op = fd.obank().get(fd.vbank().get(vn)?.get_def()?)?;
    let (c, less) = match op.code() {
        OpCode::CPUI_INT_SUB => (constant(fd, op.get_in(0)?)?, op.get_in(1)?),
        OpCode::CPUI_INT_ADD => {
            let product = op.get_in(0)?;
            let size = fd.vbank().get(product)?.get_size();
            let mult = fd.obank().get(fd.vbank().get(product)?.get_def()?)?;
            if mult.code() != OpCode::CPUI_INT_MULT
                || constant(fd, mult.get_in(1)?)? != kuna_base::address::calc_mask(size)
            {
                return None;
            }
            (constant(fd, op.get_in(1)?)?, mult.get_in(0)?)
        }
        _ => return None,
    };
    (masked(fd, less)? <= c).then_some(c)
}

fn constant(fd: &Funcdata, vn: VarnodeId) -> Option<uintb> {
    fd.vbank().get(vn).filter(|v| v.is_constant()).map(|v| v.get_offset())
}
