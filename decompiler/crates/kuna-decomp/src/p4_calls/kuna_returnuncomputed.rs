//! (kuna, ida) Reject a return register that carries no value the function ever
//! computed — the `undefined16 main(...)` / `return v4;` phantom.
//!
//! # The symptom
//!
//! An x86-64 SysV function with no known prototype was modelled as returning a
//! **16-byte** value, materialized by writing the genuine result to byte 0 and an
//! unrelated leftover to byte 8:
//!
//! ```text
//! char v4 [16];
//! v4[0] = v16 ^ 1;   // the real int result
//! v4[8] = v22;       // an uninitialized stack slot
//! return v4;
//! ```
//!
//! That output is not merely unreadable, it is wrong: it reads memory the
//! function never wrote. IDA Pro recovers `return (unsigned __int8)v16 ^ 1;`.
//!
//! # Why it happens
//!
//! Return recovery registers one trial per output register the prototype model
//! characterizes — for x86-64 gcc that is `RAX` *and* `RDX` — and marks a trial
//! active when its value survives ancestor-realism and is used only at the
//! RETURN. The compiler spec's output rule (`join_dual_class`) then accepts two
//! consecutive active trials as one 16-byte return, and the RETURN is rewritten
//! to `PIECE(RDX,RAX)`.
//!
//! Ancestor realism asks whether a value could *legitimately reach* the RETURN —
//! it is not asking whether the function meant to return it. Both of the shapes
//! that produce the phantom pass it:
//!
//! * a **callee-saved register restore**: the epilogue's `RDX` is a copy of an
//!   input Varnode for a stack slot the function never stores to, so the value is
//!   whatever the caller's frame happened to hold;
//! * a **clobber at a no-return call**: where the flow model turns a call that
//!   never returns into a return, `RDX` is the INDIRECT-creation standing for
//!   "the callee wrote something here", which is a statement about the callee,
//!   not a value.
//!
//! The upstream port already rejects the second shape *when it sees it* (a trial
//! formed from an INDIRECT creation is dropped unless it is first in its storage
//! class), but a trial is only checked once, at the first live RETURN — so a
//! function that reaches the restore shape first keeps the trial and joins.
//!
//! # When the decision is made
//!
//! Not at recovery time. There, the epilogue's restore is still
//! `COPY(LOAD(sp - k))` — indistinguishable from `return *p` — so there is
//! nothing to decide on. By the time the prototype is fixated, heritage has
//! resolved that load into a bare unwritten Varnode for a frame slot the function
//! never stores to, and the difference is plain. So this runs late, on the
//! already-built concatenation, and rewrites the RETURN to the half that carries
//! a value.
//!
//! # The rule
//!
//! A return trial whose value, at **every** live RETURN, traces back only to
//! things the function did not compute is not a return value.
//!
//! An unwritten Varnode that is a **formal input parameter** is the one exception
//! — the function was handed that value, so handing it back is a real return.
//! That carve-out lives in
//! [`crate::kuna_retinputhalf`]; without it a returned pair whose high half is a
//! passthrough argument loses the half *and* the argument.
//!
//! "Did not compute" is decided by a bounded walk back through the operations
//! that only *move* a value — copies, phis, indirects, and piece/subpiece
//! reshaping — stopping at the first operation that produces one. A terminal is
//! uncomputed when it is an unwritten (input or free) Varnode or an INDIRECT
//! creation; a constant counts as computed, because returning a literal is a real
//! return, and so does a value read out of global memory, the program's own data
//! (`mov ax,[g]; mov dx,[g+2]; ret` returns the `long` at `g`). Anything the walk
//! cannot classify is treated as computed, so an unfamiliar shape keeps today's
//! answer. The whole-function walk also counts a slot of the function's own frame
//! that a call's INDIRECT guards before anything wrote it: the call filled it
//! through the address the function handed it (`dwSpiRead(dev,reg,0,&buf,4);
//! return buf;`).
//!
//! The global carve-out holds only for a pair joined in its ABI's order. On an
//! ABI that returns the first register high, a pair [`crate::kuna_bejoin`] does
//! not prove to be one value is joined first register low
//! ([`Funcdata::kuna_pairs_first_low`]), on the reading that the second register
//! is a leftover this repair drops; keeping it there would return the halves
//! swapped. A global in that second register proves nothing: SPARC's `restore`
//! copies `%i1` into `%o1` whatever it holds, so `h = g2; return g1;` would come
//! back as `CONCAT44(g2,g1)`, and PowerPC's `lwz 3,g2; lwz 4,g1` for
//! `(u64)g2 << 32 | g1` as `CONCAT44(g1,g2)`.
//!
//! # A value built in one return register
//!
//! The same `PIECE` appears when the function assembles a value in its single
//! return register: `((u64)hi << 32) | lo` folds into `RAX = PIECE(ESI, EDI)`,
//! and heritage splits a partly written register into `RAX = PIECE(RAX[4:4],
//! EAX)`. Each half is therefore judged against the bytes it occupies in the
//! returned storage (its register of a join, or its offset in the one register),
//! never against its own address -- an argument folded straight into the value
//! sits at its own address by definition and would read as leftover, dropping
//! the half, narrowing the return and orphaning the argument. And the high half
//! of one register is never kept alone: that would return its bits as the whole
//! value.
//!
//! # Why this cannot break a genuine multi-register return
//!
//! Two independent guards. First, the rule only ever edits a value concatenated
//! from two halves, and never deactivates the last survivor — so a function with
//! a single recovered return register is untouched, whatever its value looks like.
//! Second, a real 16-byte struct return *computes* both halves: it builds them
//! from constants, arithmetic, or loads through a pointer, and a LOAD is not in
//! the move-only set, so the walk stops there and reports computed. Only a half
//! that is pure leftover — never written, or a callee's clobber — is dropped.

//!
//! # The other half of a widening multiply
//!
//! `x / 10` is the high word of `umull lo,hi,x,0xcccccccd`, and a leaf that ends
//! there leaves the low word in whatever register the compiler named, on ARM often
//! the second return register. The function computed that word, but only because
//! the instruction writes both: beside a value made of `x / d`, the product of `x`
//! and the reciprocal of `d` is a leftover ([`reciprocal_low`]).

use std::rc::Rc;

use kuna_base::address::Address;
use kuna_base::space::{spacetype, AddrSpace};
use kuna_num::opcodes::OpCode;

use crate::context::{OpId, VarnodeId};
use crate::funcdata::Funcdata;

/// How far back the walk chases move-only operations before giving up and
/// calling the value computed. Deep enough for the epilogue chains that produce
/// the phantom (a restore is a copy or two; a clobber is one indirect), shallow
/// enough that this never shows up in a profile.
const MAX_DEPTH: u32 = 24;

/// How many Varnodes the whole-function walk ([`computes_everywhere`]) visits
/// before giving up and answering `false` -- "not computed", which is the
/// refusal: the callee's recovered return is not stated, and every caller reads
/// the call exactly as it does with `passthrough` off. Exhausting it takes a
/// move-only closure of 4,096 Varnodes reachable from ONE returned value, which
/// is two orders of magnitude past the deepest copy/phi chain measured over the
/// decbench corpus, so the cap is a guard against a pathological body rather
/// than a budget the walk is expected to spend.
const MAX_NODES: u32 = 4096;

/// [`computes_from`], asked of every byte and every path instead of any one of
/// them: a value is computed only when NO terminal reachable through the
/// move-only operations is one the function never produced.
///
/// The relaxed question is the right one for the pair repair, which asks it of
/// one half at a time and has to keep a genuine wide return. A caller reading a
/// callee's recovered return type needs the strict one: a value pieced together
/// from a call's narrow result and a leftover, or merged from one path that
/// computes it and one that does not, is not a return value the caller can hand
/// on.
///
/// Written as a worklist over the reachable move-only closure rather than the
/// recursion [`computes_from`] uses: "every input" over a phi-rich -O0 body
/// revisits the same Varnodes exponentially, and this runs once per decompiled
/// function instead of once per returned register pair.
///
/// Running out of budget answers `false`, not `true`: the answer is read by
/// [`crate::p4_calls::kuna_protoorder`]'s `recovered_output`, where `true` states
/// the callee's return to every caller ahead of it and `false` states nothing at
/// all, so the unfinished walk has to take the second.
fn computes_everywhere(data: &Funcdata, vn: VarnodeId, placed_at: Option<&Address>, globals: bool) -> bool {
    let mut seen: std::collections::HashSet<VarnodeId> = std::collections::HashSet::new();
    let mut work: Vec<VarnodeId> = vec![vn];
    let mut budget = MAX_NODES;
    while let Some(cur) = work.pop() {
        if budget == 0 {
            // `true` here would STATE the callee's return on a body the walk
            // never finished reading, which is the direction that invents one.
            return false;
        }
        budget -= 1;
        if !seen.insert(cur) {
            continue;
        }
        let Some(v) = data.vbank().get(cur) else { continue };
        if v.is_constant() {
            continue;
        }
        let Some(def) = v.get_def() else {
            if placed_at.is_some_and(|a| a == v.get_addr()) {
                return false;
            }
            if globals && v.is_persist() {
                continue;
            }
            if !crate::kuna_retinputhalf::is_input_parameter(data, cur) {
                return false;
            }
            continue;
        };
        let Some(op) = data.obank().get(def) else { continue };
        if op.code() == OpCode::CPUI_INDIRECT && op.is_indirect_creation() {
            return false;
        }
        match op.code() {
            OpCode::CPUI_INDIRECT if filled_by_call(data, op) => continue,
            OpCode::CPUI_COPY | OpCode::CPUI_INDIRECT | OpCode::CPUI_SUBPIECE => {
                work.extend(op.get_in(0));
            }
            OpCode::CPUI_MULTIEQUAL | OpCode::CPUI_PIECE => {
                work.extend((0..op.num_input()).filter_map(|i| op.get_in(i)));
            }
            // Anything else produces a value; the walk stops here.
            _ => continue,
        }
    }
    true
}

/// Is `ind` a call's INDIRECT on a slot of the function's own frame that nothing
/// wrote before it? Heritage guards a frame slot at a call only where its
/// address may reach the callee, so the call is what fills it: `dwSpiRead32`
/// passes `&buf` to `dwSpiRead` and returns `buf`, which the walk would
/// otherwise end at the slot's unwritten value. A slot written before the call
/// (a register saved there) is followed as usual, and so is one at or above the
/// entry stack pointer, the caller's.
fn filled_by_call(data: &Funcdata, ind: &crate::op::PcodeOp) -> bool {
    let Some(slot) = ind.get_in(0).and_then(|vn| data.vbank().get(vn)) else { return false };
    let space = slot.get_space();
    if space.get_type() != spacetype::IPTR_SPACEBASE
        || slot.get_def().is_some()
        || crate::p4_calls::kuna_varargstale::signed(space, slot.get_offset()) >= 0
    {
        return false;
    }
    let Some(iop) = ind.get_in(1).and_then(|vn| data.vbank().get(vn)) else { return false };
    let call = OpId::from(slotmap::KeyData::from_ffi(iop.get_offset()));
    data.obank()
        .get(call)
        .is_some_and(|o| matches!(o.code(), OpCode::CPUI_CALL | OpCode::CPUI_CALLIND))
}

/// The walk, carrying the input-parameter carve-out's **placement** test.
///
/// `placed_at` is the storage the half occupies in the returned value, which
/// turns the carve-out into "did the function PUT an argument here": a terminal at
/// a different address was moved into the return register by an instruction the
/// function executed, while a terminal at the same address is the caller's
/// register passing straight through untouched -- leftover, and exactly what this
/// module exists to drop. `None` drops the placement test: the pair repair asks
/// it of a half the function moved out of its register and back
/// ([`crate::kuna_retinputhalf::is_moved_back`]) and of the low half beside one,
/// and the unit tests ask the shape-only question with it. See
/// [`crate::kuna_retinputhalf`].
fn computes_from(data: &Funcdata, vn: VarnodeId, depth: u32, placed_at: Option<&Address>) -> bool {
    if depth >= MAX_DEPTH {
        return true;
    }
    let Some(v) = data.vbank().get(vn) else { return true };
    // A literal IS a computed return: `return 0;` is a return value.
    if v.is_constant() {
        return true;
    }
    // Never written: a function input, a global the function reads, or a free
    // Varnode standing for a location the function only ever reads (the
    // callee-saved restore shape). A global is the program's own data and an
    // input parameter the function PLACED in the return register is a value it
    // was handed and is handing back: both are real returns. A global is not
    // proof in a pair joined against its ABI's order (see the module header).
    let Some(def) = v.get_def() else {
        if placed_at.is_some_and(|a| a == v.get_addr()) {
            return false;
        }
        if v.is_persist() && !data.kuna_pairs_first_low() {
            return true;
        }
        return crate::kuna_retinputhalf::is_input_parameter(data, vn);
    };
    let Some(op) = data.obank().get(def) else { return true };
    // The callee wrote something here; that is a fact about the callee.
    if op.code() == OpCode::CPUI_INDIRECT && op.is_indirect_creation() {
        return false;
    }
    let inputs: Vec<VarnodeId> = match op.code() {
        // Pure moves: chase the source.
        OpCode::CPUI_COPY | OpCode::CPUI_INDIRECT | OpCode::CPUI_SUBPIECE => {
            op.get_in(0).into_iter().collect()
        }
        // Reshaping and phis: computed if ANY input is.
        OpCode::CPUI_MULTIEQUAL | OpCode::CPUI_PIECE => {
            (0..op.num_input()).filter_map(|i| op.get_in(i)).collect()
        }
        // Anything else produces a value.
        _ => return true,
    };
    if inputs.is_empty() {
        return true;
    }
    inputs.into_iter().any(|i| computes_from(data, i, depth + 1, placed_at))
}

/// Is the high half at `slot` a register the function writes only with pops
/// that free stack space ([`crate::kuna_retpushedhalf`])?
fn cleanup(data: &Funcdata, slot: &Address, size: i32) -> bool {
    crate::kuna_retpushedhalf::frees_stack(data, slot, size)
}

/// Is `vn` read back from a stack slot that some call in the function takes
/// as a named stack parameter? The callee owns that slot, so a compiler reads
/// it back only to free it (`pop edx` after `luaZ_fill(z)`), never as a value.
fn argument_slot(data: &Funcdata, vn: VarnodeId) -> bool {
    let Some(v) = data.vbank().get(vn) else { return false };
    let space = v.get_space();
    if space.get_type() != kuna_base::space::spacetype::IPTR_SPACEBASE || v.get_def().is_none() {
        return false;
    }
    let Some(stack) = data.get_arch().manage().get_stack_space().cloned() else { return false };
    let signed = crate::p4_calls::kuna_varargstale::signed;
    let (at, size) = (signed(space, v.get_offset()), v.get_size() as i64);
    (0..data.num_calls()).any(|i| {
        let fc = data.get_call_specs(i);
        if fc.get_spacebase_offset() == crate::fspec::OFFSET_UNKNOWN {
            return false;
        }
        let off = at.wrapping_sub(signed(&stack, fc.get_spacebase_offset()));
        crate::p4_calls::kuna_slotargs::stack_params(&stack, fc.proto())
            .into_iter()
            .any(|(o, s)| o <= off && off + size <= o + s as i64)
    })
}

/// Does every live RETURN of `data` hand back a value the function computed?
///
/// The same walk the pair repair runs, asked of the whole function and of a
/// single return register, where the repair cannot act: it only ever chooses
/// between two active trials and never deactivates the last survivor, so a
/// function recovered with ONE return register keeps whatever reached the
/// RETURN. gnulib's `version_etc_arn` is `void`, ends its fallthrough path in a
/// `__fprintf_chk` and keeps that call's `RAX` clobber -- an INDIRECT creation --
/// as its "result", so kuna recovers it as returning `long`. A caller has no way
/// to see that from the recovered prototype alone, which is why `passthrough`
/// asks this question of the callee (see [`crate::kuna_passthrough`]).
///
/// `false` means at least one RETURN hands back a terminal the function never
/// computed. A function with no live RETURN answers `true`, the no-change answer.
pub fn every_return_computes(data: &Funcdata) -> bool {
    every_return_computes_with(data, false)
}

/// [`every_return_computes`], with a value read out of global memory
/// (`return stdout;`) counted as computed when `globals`: the program's own
/// data, not a register or frame slot the caller left behind.  `callrettype`
/// asks it this way ([`crate::p4_calls::kuna_callrettype`]).
pub fn every_return_computes_with(data: &Funcdata, globals: bool) -> bool {
    for retop in data.obank().iter_code(OpCode::CPUI_RETURN).collect::<Vec<_>>() {
        let Some(o) = data.obank().get(retop) else { continue };
        if o.is_dead() || o.get_halt_type() != 0 || o.num_input() < 2 {
            continue;
        }
        let Some(value) = o.get_in(1) else { continue };
        let placed = data.vbank().get(value).map(|v| v.get_addr().clone());
        if !computes_everywhere(data, value, placed.as_ref(), globals) {
            return false;
        }
    }
    true
}

/// The storage locations `vn` occupies, most significant first: the pieces of
/// a join, or `vn`'s own storage.
pub(crate) fn storage_pieces(data: &Funcdata, vn: VarnodeId) -> Option<Vec<(Rc<AddrSpace>, u64, i32)>> {
    let v = data.vbank().get(vn)?;
    let addr = v.get_addr();
    let space = addr.get_space()?;
    if space.get_type() != spacetype::IPTR_JOIN {
        return Some(vec![(Rc::clone(space), addr.get_offset(), v.get_size())]);
    }
    let rec = data.get_arch().manage().find_join(addr.get_offset()).ok()?;
    (0..rec.num_pieces())
        .map(|i| {
            let p = rec.get_piece(i);
            p.space.clone().map(|s| (s, p.offset, p.size as i32))
        })
        .collect()
}

/// Is `vn` stored across two or more locations (a register pair's join)?
fn spans_two_locations(data: &Funcdata, vn: VarnodeId) -> bool {
    storage_pieces(data, vn).is_some_and(|p| p.len() > 1)
}

/// Where the `width` bytes of `whole` starting `lsb` bytes above its least
/// significant byte are stored: the return register (or register of a pair) a
/// half of the returned value sits in. `None` when they straddle two pieces.
pub(crate) fn slot_storage(data: &Funcdata, whole: VarnodeId, lsb: i32, width: i32) -> Option<Address> {
    let mut lsb = lsb;
    for (space, off, size) in storage_pieces(data, whole)?.into_iter().rev() {
        if lsb < size {
            if lsb + width > size {
                return None;
            }
            let rel = if space.is_big_endian() { size - lsb - width } else { lsb };
            let at = space.wrap_offset(off.wrapping_add(rel as u64));
            return Some(Address::new(space, at));
        }
        lsb -= size;
    }
    None
}

/// The high half and low-half size of `whole = ZEXT(hi) << 8*k`, the form
/// `RuleConcatZero` rewrites the return pair `PIECE(hi, #0:k)` to.
fn zero_low_pair(data: &Funcdata, def: OpId) -> Option<(VarnodeId, i32, VarnodeId)> {
    let op = data.obank().get(def)?;
    if op.code() != OpCode::CPUI_INT_LEFT || op.num_input() != 2 {
        return None;
    }
    let whole = op.get_out()?;
    let sa = data.vbank().get(op.get_in(1)?)?;
    if !sa.is_constant() {
        return None;
    }
    let ext = data.obank().get(data.vbank().get(op.get_in(0)?)?.get_def()?)?;
    if ext.code() != OpCode::CPUI_INT_ZEXT {
        return None;
    }
    let hi = ext.get_in(0)?;
    let lo_size = data.vbank().get(whole)?.get_size() - data.vbank().get(hi)?.get_size();
    (lo_size > 0 && sa.get_offset() == 8 * lo_size as u64).then_some((hi, lo_size, whole))
}

/// Is `hi` the low word of the product whose high word divided `x` for `lo`?
fn reciprocal_low(data: &Funcdata, hi: VarnodeId, lo: VarnodeId) -> bool {
    let op_of = |vn: VarnodeId| data.obank().get(data.vbank().get(vn)?.get_def()?);
    let constant = |vn: VarnodeId| data.vbank().get(vn).filter(|v| v.is_constant()).map(|v| v.get_offset());
    let product = || {
        let op = op_of(hi).filter(|op| op.code() == OpCode::CPUI_INT_MULT)?;
        Some((op.get_in(0)?, constant(op.get_in(1)?)?))
    };
    let Some((multiplied, factor)) = product() else { return false };
    let bits = data.vbank().get(hi).map_or(0, |v| v.get_size() as u32 * 8);
    if !(16..=64).contains(&bits) {
        return false;
    }
    // The dividend, whose low bits an even divisor may have shifted out first.
    let shifted = op_of(multiplied).filter(|op| op.code() == OpCode::CPUI_INT_RIGHT).and_then(|op| {
        Some((op.get_in(0)?, constant(op.get_in(1)?).filter(|&by| by < 64)?))
    });
    let narrow = |vn: VarnodeId| op_of(vn).filter(|op| op.code() == OpCode::CPUI_INT_ZEXT).and_then(|op| op.get_in(0)).unwrap_or(vn);
    let dividend = narrow(multiplied);
    let mask = u64::MAX >> (64 - bits);
    let is_reciprocal = |divisor: u64| {
        divisor > 2 && (0..bits.min(63)).any(|more| {
            let nearest = (1u128 << (bits + more)) / u128::from(divisor);
            [nearest, nearest + 1].iter().any(|&m| m as u64 & mask == factor)
        })
    };
    let mut values = vec![lo];
    let mut next = 0;
    while let Some(&vn) = values.get(next) {
        next += 1;
        let Some(op) = op_of(vn) else { continue };
        if matches!(op.code(), OpCode::CPUI_INT_DIV | OpCode::CPUI_INT_SDIV | OpCode::CPUI_INT_REM | OpCode::CPUI_INT_SREM) {
            let divisor = op.get_in(1).and_then(constant);
            if op.get_in(0).map(narrow) == Some(dividend) && divisor.is_some_and(is_reciprocal)
                || shifted.is_some_and(|(x, by)| op.get_in(0) == Some(x) && divisor.is_some_and(|d| is_reciprocal(d >> by)))
            {
                return true;
            }
        }
        for input in (0..op.num_input()).filter_map(|slot| op.get_in(slot)) {
            if values.len() < 32 && !values.contains(&input) {
                values.push(input);
            }
        }
    }
    false
}

/// Was only the low byte or two of the upper half `vn` set last? `mov $0xa,%dl; div %dl`
/// uses `rdx` as scratch. A result that wide is written whole.
fn low_part_set(data: &Funcdata, vn: VarnodeId) -> bool {
    let op_of = |vn: VarnodeId| data.vbank().get(vn).and_then(|v| v.get_def()).and_then(|def| data.obank().get(def));
    let size = |vn: VarnodeId| data.vbank().get(vn).map_or(0, |v| v.get_size());
    let zero = |vn: Option<VarnodeId>| vn.and_then(|vn| data.vbank().get(vn)).is_some_and(|vn| vn.is_constant() && vn.get_offset() == 0);
    let mut vn = vn;
    while let Some(op) = op_of(vn) {
        vn = match (op.code(), op.get_in(0), op.get_in(1)) {
            (OpCode::CPUI_INT_ZEXT | OpCode::CPUI_COPY, Some(inner), _) => inner,
            (OpCode::CPUI_PIECE, high, Some(low)) if zero(high) => low,
            _ => break,
        };
    }
    let Some(join) = op_of(vn).filter(|op| op.code() == OpCode::CPUI_PIECE) else { return false };
    let (Some(rest), Some(low)) = (join.get_in(0), join.get_in(1)) else { return false };
    size(low) <= 2
        && op_of(rest).filter(|op| op.code() == OpCode::CPUI_SUBPIECE).is_some_and(|op| {
            let constant = |vn: Option<VarnodeId>| vn.and_then(|vn| data.vbank().get(vn)).filter(|vn| vn.is_constant()).map(|vn| vn.get_offset());
            let cut = constant(op.get_in(1)).unwrap_or(0);
            let shifted = op.get_in(0).and_then(op_of).filter(|op| op.code() == OpCode::CPUI_INT_RIGHT).and_then(|op| constant(op.get_in(1))).unwrap_or(0);
            8 * cut + shifted == 8 * size(low) as u64
        })
}

/// Does the upper half `vn` of a pair hold on some path the table entry, or the address, that
/// a switch jumped with? `ldrb r1,[r0,r1]; add pc,pc,r1,lsl #2` leaves the entry in `r1`.
pub(crate) fn jumped_through(data: &Funcdata, vn: VarnodeId) -> bool {
    let op_of = |id: OpId| data.obank().get(id).filter(|op| !op.is_dead());
    let jumps = |vn: VarnodeId| {
        let mut work = vec![(vn, 0)];
        while let Some((vn, depth)) = work.pop() {
            for op in data.vbank().get(vn).into_iter().flat_map(|v| v.descend_iter()).filter_map(op_of) {
                match op.code() {
                    OpCode::CPUI_BRANCHIND => return true,
                    OpCode::CPUI_COPY | OpCode::CPUI_CAST | OpCode::CPUI_INT_ZEXT | OpCode::CPUI_INT_SEXT | OpCode::CPUI_INT_ADD
                    | OpCode::CPUI_INT_MULT | OpCode::CPUI_INT_LEFT | OpCode::CPUI_PTRADD | OpCode::CPUI_PTRSUB if depth < 6 => {
                        work.extend(op.get_out().map(|out| (out, depth + 1)))
                    }
                    _ => {}
                }
            }
        }
        false
    };
    let (mut work, mut seen) = (vec![vn], Vec::new());
    while let Some(vn) = work.pop() {
        if seen.contains(&vn) || seen.len() > 32 {
            continue;
        }
        seen.push(vn);
        let Some(op) = data.vbank().get(vn).and_then(|v| v.get_def()).and_then(op_of) else { continue };
        if crate::p2_lift::kuna_tablerowlabels::is_table_entry(data, vn) {
            return true;
        }
        match op.code() {
            OpCode::CPUI_COPY | OpCode::CPUI_MULTIEQUAL => work.extend((0..op.num_input()).filter_map(|slot| op.get_in(slot))),
            OpCode::CPUI_LOAD | OpCode::CPUI_INT_ZEXT | OpCode::CPUI_INT_SEXT | OpCode::CPUI_INT_ADD if jumps(vn) => return true,
            _ => {}
        }
    }
    false
}

/// Does the upper half `vn` of an i386 pair still hold on some path what `edx` held at
/// entry, which nothing else reads? A function that takes an argument in `edx` takes one
/// in `eax` first, so without that one the rest is the caller's leftover, and what the
/// other paths left there, the high word of a product, is as little a result.
pub(crate) fn left_as_found(data: &Funcdata, vn: VarnodeId) -> bool {
    let Some(at) = data.vbank().get(vn).map(|v| v.get_addr().clone()) else { return false };
    let (mut work, mut seen) = (vec![vn], Vec::new());
    let mut entry = None;
    while let Some(vn) = work.pop() {
        if seen.contains(&vn) || seen.len() > 32 {
            continue;
        }
        seen.push(vn);
        let Some(v) = data.vbank().get(vn) else { continue };
        if v.is_input() && !v.is_type_lock() && *v.get_addr() == at {
            entry = Some(vn);
        }
        let Some(op) = v.get_def().and_then(|def| data.obank().get(def)) else { continue };
        if matches!(op.code(), OpCode::CPUI_COPY | OpCode::CPUI_MULTIEQUAL) {
            work.extend((0..op.num_input()).filter_map(|slot| op.get_in(slot)));
        }
    }
    let first = Address::new(Rc::clone(at.get_space().expect("a register")), 0);
    seen.len() > 1
        && data.find_varnode_input(4, &first).is_none_or(|eax| data.vbank().get(eax).is_none_or(|v| {
            // A merge that nothing reads is no read yet.
            v.descend_iter().filter_map(|reader| data.obank().get(reader)).all(|reader| {
                reader.is_dead() || reader.code() == OpCode::CPUI_MULTIEQUAL && reader.get_out().and_then(|out| data.vbank().get(out)).is_some_and(|out| out.has_no_descend())
            })
        }))
        && entry.and_then(|entry| data.vbank().get(entry)).is_some_and(|v| {
            v.descend_iter().filter_map(|reader| data.obank().get(reader)).all(|reader| {
                reader.is_dead() || matches!(reader.code(), OpCode::CPUI_COPY | OpCode::CPUI_MULTIEQUAL)
                    && reader.get_out().is_some_and(|out| seen.contains(&out) || returned_above(data, out, &at, 0))
            })
        })
}

/// Do only returns read `vn`, a value of the register at `at`, and those as an upper half?
/// Each return of the function has its own merge of `edx`.
pub(crate) fn returned_above(data: &Funcdata, vn: VarnodeId, at: &Address, depth: u32) -> bool {
    data.vbank().get(vn).filter(|v| depth < 6 && v.get_addr() == at).is_some_and(|v| {
        v.descend_iter().filter_map(|reader| data.obank().get(reader)).filter(|reader| !reader.is_dead()).all(|reader| match reader.code() {
            OpCode::CPUI_RETURN => true,
            OpCode::CPUI_PIECE => reader.get_in(0) == Some(vn) && reader.get_in(1) != Some(vn),
            OpCode::CPUI_COPY | OpCode::CPUI_MULTIEQUAL => reader.get_out().is_some_and(|out| returned_above(data, out, at, depth + 1)),
            _ => false,
        })
    })
}

/// Is `source` among the values `vn` is worked out from?
fn depends_on(data: &Funcdata, vn: VarnodeId, source: VarnodeId) -> bool {
    worked_out_from(data, vn, |from| from == source)
}

/// Is a value that `is_source` picks out among those that `vn` is worked out from?
fn worked_out_from(data: &Funcdata, vn: VarnodeId, is_source: impl Fn(VarnodeId) -> bool) -> bool {
    let (mut seen, mut at) = (vec![vn], 0);
    while at < seen.len() && at < 64 {
        if is_source(seen[at]) {
            return true;
        }
        if let Some(op) = data.vbank().get(seen[at]).and_then(|v| v.get_def()).and_then(|def| data.obank().get(def)).filter(|op| !op.is_call()) {
            for vn in (0..op.num_input()).filter_map(|slot| op.get_in(slot)) {
                if !seen.contains(&vn) {
                    seen.push(vn);
                }
            }
        }
        at += 1;
    }
    false
}

/// Is `lo`, through copies, the argument register just below the argument register `hi`?
fn argument_in_front(data: &Funcdata, lo: VarnodeId, hi: VarnodeId) -> bool {
    let mut vn = lo;
    for _ in 0..8 {
        let Some(copy) = data.vbank().get(vn).and_then(|v| v.get_def()).and_then(|def| data.obank().get(def)) else { break };
        match copy.get_in(0).filter(|_| copy.code() == OpCode::CPUI_COPY) {
            Some(from) => vn = from,
            None => return false,
        }
    }
    data.vbank().get(vn).zip(data.vbank().get(hi)).is_some_and(|(lo, hi)| {
        lo.is_input() && lo.get_space().get_index() == hi.get_space().get_index() && lo.get_offset() + lo.get_size() as u64 == hi.get_offset()
    })
}

/// Repair a RETURN whose value is a return-recovery register **pair** with an
/// uncomputed half: rewrite it to the half that carries a value, and destroy the
/// now-dead concatenation.
///
/// Runs late, in the one-shot tail, and that timing is the whole point. When
/// return recovery makes the pair decision the epilogue's restore still looks
/// like `COPY(LOAD(sp - k))` — indistinguishable from `return *p` — so there is
/// nothing to decide on. By the time the prototype is fixated, heritage has
/// resolved that load into a bare unwritten Varnode for a frame slot the function
/// never stores to, and the difference is plain.
///
/// A pair joined with its first register as the high half is left alone:
/// return recovery joins that way only a pair whose low word the function
/// returns on purpose ([`crate::kuna_bejoin`]). The second register of an i386
/// `EDX:EAX` join is never kept on its own; that RETURN returns nothing.
///
/// A pair joined first register low on an ABI that returns the first register
/// high ([`Funcdata::kuna_pairs_first_low`]) whose low half is a literal zero
/// is read in its folded form `ZEXT(hi) << 8*k`: the zero is kept when the
/// high half is uncomputed, as it is for any other literal.
///
/// Returns `true` when a RETURN was rewritten.
pub fn strip_uncomputed_return_piece(data: &mut Funcdata) -> bool {
    // Collect first: the rewrite mutates the op bank.
    let mut fixes: Vec<(OpId, VarnodeId, OpId)> = Vec::new();
    let mut own_pairs: Vec<(OpId, VarnodeId, OpId)> = Vec::new();
    let (mut wide, mut untouched): (Vec<VarnodeId>, Vec<(OpId, VarnodeId, OpId, VarnodeId)>) = Default::default();
    let mut left_in_place: Vec<(OpId, VarnodeId, OpId, VarnodeId)> = Vec::new();
    let mut drops: Vec<(OpId, OpId)> = Vec::new();
    let mut zeros: Vec<(OpId, i32, OpId)> = Vec::new();
    // A pair of which a mask was already taken: `(y:x) & 0x80000ffffffff`.
    let mut computed = false;
    // A pair whose upper half another RETURN extends the lower one into: `return (u64)(x * 5);`.
    let mut extended = false;
    let moved = |data: &Funcdata, vn: VarnodeId, slot: &Address, size: i32| {
        crate::kuna_retinputhalf::is_moved_back(data, slot, size) && computes_from(data, vn, 0, None)
    };
    // What one path leaves in the second register is no result on the others.
    let leftover = |data: &Funcdata, retop: OpId| {
        let ret = data.obank().get(retop).filter(|o| !o.is_dead() && o.get_halt_type() == 0 && o.num_input() > 1)?;
        let whole = ret.get_in(1)?;
        let join = data.obank().get(data.vbank().get(whole)?.get_def()?).filter(|op| op.code() == OpCode::CPUI_PIECE)?;
        Some(spans_two_locations(data, whole) && low_part_set(data, join.get_in(0)?))
    };
    // On i386 `kuna_retcallhalf` settles the pair behind a call, with the call's own result.
    let scratch_on_a_path = !data.get_arch().x86_32_slots && data.obank().iter_code(OpCode::CPUI_RETURN).any(|retop| leftover(data, retop) == Some(true));
    for retop in data.obank().iter_code(OpCode::CPUI_RETURN).collect::<Vec<_>>() {
        let Some(o) = data.obank().get(retop) else { continue };
        if o.is_dead() || o.get_halt_type() != 0 || o.num_input() < 2 {
            continue;
        }
        let Some(joined) = o.get_in(1) else { continue };
        let Some(def) = data.vbank().get(joined).and_then(|v| v.get_def()) else { continue };
        if let Some((hi, lo_size, whole)) = zero_low_pair(data, def) {
            if !data.kuna_pairs_first_low() || !spans_two_locations(data, whole) {
                continue;
            }
            let hi_size = data.vbank().get(hi).map_or(0, |v| v.get_size());
            let (Some(hi_slot), Some(_)) =
                (slot_storage(data, whole, lo_size, hi_size), slot_storage(data, whole, 0, lo_size))
            else {
                continue;
            };
            if (cleanup(data, &hi_slot, hi_size)
                || argument_slot(data, hi)
                || !computes_from(data, hi, 0, Some(&hi_slot)))
                && !moved(data, hi, &hi_slot, hi_size)
            {
                zeros.push((retop, lo_size, def));
            }
            continue;
        }
        let Some(piece) = data.obank().get(def) else { continue };
        // Only the two-register join return recovery builds; anything else is
        // someone else's op and stays.
        if piece.code() != OpCode::CPUI_PIECE || piece.num_input() != 2 {
            computed |= piece.code() == OpCode::CPUI_INT_AND && spans_two_locations(data, joined);
            extended |= matches!(piece.code(), OpCode::CPUI_INT_ZEXT | OpCode::CPUI_INT_SEXT) && spans_two_locations(data, joined);
            continue;
        }
        let (Some(hi), Some(lo), Some(whole)) = (piece.get_in(0), piece.get_in(1), piece.get_out())
        else {
            continue;
        };
        if crate::kuna_bejoin::first_register_holds_high(data, whole) {
            continue;
        }
        let (hi_addr, hi_size, lo_addr, lo_size) = match (data.vbank().get(hi), data.vbank().get(lo)) {
            (Some(h), Some(l)) => (h.get_addr().clone(), h.get_size(), l.get_addr().clone(), l.get_size()),
            _ => continue,
        };
        let hi_slot = slot_storage(data, whole, lo_size, hi_size).unwrap_or(hi_addr);
        let lo_slot = slot_storage(data, whole, 0, lo_size).unwrap_or(lo_addr);
        let found = spans_two_locations(data, whole) && (scratch_on_a_path || jumped_through(data, hi)) || data.get_arch().x86_32_slots && left_as_found(data, hi) && crate::kuna_retcallhalf::in_pair_second(data, &hi_slot, hi_size);
        let hi_placed = !found
            && !cleanup(data, &hi_slot, hi_size)
            && !argument_slot(data, hi)
            && !(spans_two_locations(data, whole) && reciprocal_low(data, hi, lo))
            && computes_from(data, hi, 0, Some(&hi_slot));
        let lo_placed = computes_from(data, lo, 0, Some(&lo_slot));
        let hi_moved = !hi_placed && !found && moved(data, hi, &hi_slot, hi_size);
        let lo_moved = !lo_placed && moved(data, lo, &lo_slot, lo_size);
        let keep = match (hi_placed || hi_moved, lo_placed || lo_moved) {
            // Both halves carry a value: a genuine wide return. Leave it alone.
            (true, true) => {
                wide.push(hi);
                continue;
            }
            // The high register is real only because the function moved its
            // argument back into it, which says the function returns the pair:
            // a low half that is the function's own argument, untouched, is
            // that argument handed back. Never the high register alone.
            (true, false) if hi_moved => {
                if computes_from(data, lo, 0, None) {
                    continue;
                }
                lo
            }
            // One return register holds both halves, so its high bits are not a
            // return value of their own: handing them back alone would return
            // them in place of the whole register.
            (true, false) if !spans_two_locations(data, whole) => continue,
            // The low register is the function's own argument, left in place or
            // reloaded from its spill, and the high register of a little-endian
            // pair is the second of its class, never a return value alone: the
            // pair stands unless another RETURN returns one register.
            (true, false) if !hi_slot.is_big_endian() && computes_from(data, lo, 0, None) => {
                own_pairs.push((retop, lo, def));
                continue;
            }
            // The high register of an i386 `EDX:EAX` join is never a return
            // value alone: the RETURN returns nothing.
            (true, false) if crate::kuna_retcallhalf::in_pair_second(data, &hi_slot, hi_size) => {
                drops.push((retop, def));
                continue;
            }
            (true, false) => hi,
            // Only the low half is real — the common case, a callee-saved restore
            // in the high register.
            (false, true) => {
                let own = data.vbank().get(hi).filter(|v| v.is_input() && v.get_size() == 4 && *v.get_addr() == hi_slot).is_some();
                if own && !found && !hi_slot.is_big_endian() && spans_two_locations(data, whole) {
                    untouched.push((retop, lo, def, hi));
                    continue;
                }
                lo
            }
            // Neither half is real: this is the return the flow model synthesizes
            // where a call that never returns falls through, and both registers
            // hold the callee's clobber. There is no return value to recover, but
            // the function's output storage has to agree across every RETURN, so
            // keep the low (first-in-class) register — what the model would have
            // picked had the join never formed.
            (false, false) => {
                // `return x;` of 8 bytes: both halves are arguments left in place.
                let own = |vn: VarnodeId, slot: &Address| data.vbank().get(vn).is_some_and(|v| v.is_input() && v.get_addr() == slot);
                if own(hi, &hi_slot) && own(lo, &lo_slot) && !found && !hi_slot.is_big_endian() && spans_two_locations(data, whole) {
                    left_in_place.push((retop, lo, def, hi));
                    continue;
                }
                lo
            }
        };
        fixes.push((retop, keep, def));
    }

    // Where another RETURN's upper half is worked out from the argument this one leaves in
    // place (`x - popcount(y)` beside `x`), the argument is the upper half here too. So it is
    // where the lower half is the argument in front of it: `return x;` of 8 bytes.
    for (retop, lo, def, hi) in untouched {
        // `x ^ y` with a 32-bit `y` leaves the upper half of `x` as it is.
        if extended && worked_out_from(data, lo, |from| argument_in_front(data, from, hi)) {
            continue;
        }
        if !wide.iter().any(|&other| depends_on(data, other, hi)) && (wide.is_empty() && !computed || !argument_in_front(data, lo, hi)) {
            fixes.push((retop, lo, def));
        }
    }
    for (retop, lo, def, hi) in left_in_place {
        if !extended && !wide.iter().any(|&other| depends_on(data, other, hi)) {
            fixes.push((retop, lo, def));
        }
    }
    if fixes.is_empty() && drops.is_empty() && zeros.is_empty() {
        return false;
    }
    for (retop, size, piece) in zeros {
        let zero = data.new_constant(size, 0);
        fixes.push((retop, zero, piece));
    }
    fixes.extend(own_pairs);
    let mut scratch: Vec<OpId> = Vec::new();
    for (retop, piece) in drops {
        data.op_remove_input(retop, 1);
        if data.obank().get(piece).and_then(|o| o.get_out()).and_then(|v| data.vbank().get(v)).is_some_and(|v| v.has_no_descend()) {
            data.op_destroy_recursive(piece, &mut scratch);
        }
    }
    for (retop, keep, piece) in fixes {
        if data.op_set_input(retop, keep, 1).is_err() {
            continue;
        }
        // The concatenation now has no readers. Destroy it so the printer does
        // not emit the phantom `v[8] = <leftover>` write that materialized it.
        let unused = data
            .obank()
            .get(piece)
            .and_then(|o| o.get_out())
            .and_then(|v| data.vbank().get(v))
            .map(|v| v.has_no_descend())
            .unwrap_or(false);
        if unused {
            data.op_destroy_recursive(piece, &mut scratch);
        }
    }
    drop_unread_results(data);
    true
}

/// A call whose result was printed inside a value that is gone is a statement of its own again,
/// without a result.
fn drop_unread_results(data: &mut Funcdata) {
    let unread: Vec<VarnodeId> = (0..data.num_calls())
        .filter_map(|i| data.obank().get(data.get_call_specs(i).get_op()))
        .filter(|call| !call.is_dead())
        .filter_map(|call| call.get_out())
        .filter(|&out| data.vbank().get(out).is_some_and(|v| v.is_implied() && v.has_no_descend()))
        .collect();
    for out in unread {
        let _ = data.destroy_varnode(out);
    }
}

#[cfg(test)]
#[path = "kuna_returnuncomputed/tests.rs"]
mod tests;
