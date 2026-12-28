//! (kuna) `argkeep` — an argument register a caller loads once and keeps
//! across a call to a local function that never writes it is an argument of
//! the later call that reads it.
//!
//! # The symptom
//!
//! gcc at `-O2` allocates registers across calls to local functions whose
//! clobbers it knows (`-fipa-ra`), so a value a caller loads for one call may
//! be loaded long before it, ahead of a call that leaves the register alone:
//!
//! ```text
//!   if (saved_posix_vars) {              41028  mov  rdi,[saved_posix_vars]
//!     set_posix_options(saved_posix_vars); 41038  call set_posix_options
//!     free(saved_posix_vars);            4103d  mov  edx,0x77
//!   ...                                  41042  lea  rsi,"general.c"
//!                                        41049  call sh_xfree
//! ```
//!
//! kuna printed `sh_xfree();`: the pointer was lost, and with it the two
//! arguments loaded after it. The same shape lost `strxf_xfrmproto(id->proto)`
//! after `xfrm_xfrmproto_is_ro(id->proto)` in iproute2 and `fix_problem(ctx,
//! code, pctx)` after a one-line helper in e2fsprogs, and where the earlier
//! call was printed with the register as one more argument of its own
//! (`sub_2dab0(a2,a1,v1,v4,"pass4: check_ea_inode")`), the value went to the
//! wrong call.
//!
//! # Why the argument is lost
//!
//! `x86-64-gcc.cspec` names `RDI`, `RSI`, `RCX`, `R8` and `R9` neither
//! preserved nor killed, so heritage carries the value across the earlier call
//! through an INDIRECT, and `AncestorRealistic` rejects a register trial whose
//! value reached the call through one: upstream calls it "likely killed by
//! call". [`crate::p4_calls::kuna_calleepreserves::preserved_for_reader`]
//! already lets both bodies speak against that rule, and declined on every one
//! of these: the earlier callee calls other functions, so its one-body walk is
//! incomplete; or it is a leaf that stores nothing, which the body-is-a-body
//! gate refused; or the later callee's own entry walk ran out of budget (bash
//! `sh_xfree` tail-jumps into the allocator) or hands the register on to a
//! callee of its own before reading it.
//!
//! # What has to hold
//!
//! The value is the later call's argument when all of these are shown, and the
//! upstream answer stands otherwise:
//!
//! 1. **The earlier callee never writes the register** ([`leaves_alone`]). A
//!    direct call to a decoded local body, not bound through a PLT stub and
//!    with no explicit effect override. A leaf answers from its own complete
//!    walk; a body that calls others answers from its call tree, read as
//!    [`crate::p4_calls::kuna_callkeep`] reads one
//!    ([`crate::p4_calls::kuna_callkeep::read_register_tree`]): every body
//!    reached through returning direct calls, at most eight calls deep and
//!    sixteen bodies in all, every path ending at a return or a known no-return
//!    call, no indirect call or jump, and no body that writes any byte of the
//!    register. Every body must also have done work no stub does (at least two
//!    instructions, and a store or a write of a register other than the stack
//!    pointer and the program counter): a bare `ret` or `endbr64; ret` proves
//!    the same absence, and the datatest corpus stubs callees exactly so.
//! 2. **The later callee reads the register** ([`reader_reads`]). Its entry
//!    walk reads the register's low byte before writing it, for a value that
//!    reaches something other than a store: a variadic callee's register-save
//!    prologue only stores the registers past its named ones, and says
//!    nothing about what a caller put there. A read on an abandoned walk
//!    counts ([`crate::p4_calls::kuna_calleedeadarg::CalleeEntryDead::prefix_reads_low_byte`]):
//!    the walk follows each path from the entry with the set of bytes that path
//!    has written, and a read of a byte not in that set is a read of the
//!    caller's value on a path the callee really takes; the paths the walk
//!    never reached can add reads but cannot take one back. Or the callee hands
//!    the register, unwritten, to a direct call whose target takes it on the
//!    terms `passthrough` reads a forwarder by
//!    ([`crate::p4_calls::kuna_calleedeadarg::reads_through_calls`]).
//!
//! When both hold, the use of the same value as an argument of the earlier
//! call does not count against the later one ([`carried`], read by
//! `checkCallDoubleUse`): both callees read it. And an earlier call whose own
//! complete walk shows it never takes the register gives it up
//! ([`release_carried`]), from the end of its argument list only, so no
//! argument after it moves.
//!
//! The trees are read before the pipeline runs, when the callee bytes can be
//! decoded ([`seed`]), and only for the registers a later call could take:
//! a register no op writes on some path from the call to a later direct call
//! whose body reads it.


use kuna_base::address::Address;
use kuna_base::space::spacetype;
use kuna_base::types::{int4, uintb};
use kuna_num::opcodes::OpCode;

use crate::architecture::Architecture;
use crate::context::{OpId, VarnodeId};
use crate::fspec::FuncCallSpecs;
use crate::funcdata::Funcdata;

/// A call tree's key: the callee entry `(space index, offset)` and the
/// argument register `(space index, offset, size)` it was read for.
pub type TreeKey = (int4, uintb, (int4, u64, int4));

/// How many blocks the forward scan from one call visits, nearest first.
const MAX_SCAN_BLOCKS: usize = 12;

/// How many ops the forward scan from one call reads in all.
const MAX_SCAN_OPS: usize = 160;

/// The same two for the reads of the function's own code: predicated instructions make
/// many blocks, and a value kept in a scratch register is often read at the end.
const MAX_OWN_BLOCKS: usize = 48;
const MAX_OWN_OPS: usize = 6000;

/// How many direct calls a path of the forward scan crosses before it ends.
const MAX_SCAN_CALLS: usize = 4;

/// How many INDIRECT links a carried value is followed across.
const MAX_CARRY_LINKS: usize = 8;

/// The general-purpose argument registers of `model`, as
/// `(space index, offset, size)`, in the convention's order.
fn argument_registers(model: &crate::fspec::ProtoModel) -> Vec<(int4, u64, int4)> {
    crate::p4_calls::kuna_passthrough::general_arg_registers(model)
        .into_iter()
        .filter_map(|(a, s)| a.get_space().map(|sp| (sp.get_index(), a.get_offset(), s)))
        .collect()
}

/// The convention a call is read under: its own model, or the default the
/// call guard gives a call that has none yet.
fn model_of<'a>(data: &'a Funcdata, fc: &'a FuncCallSpecs) -> Option<&'a crate::fspec::ProtoModel> {
    crate::kuna_rustabi::call_model(fc.proto()).or_else(|| data.get_arch().eval_fp_current().map(|m| m.as_ref()))
}

/// The argument register of `fc`'s convention that holds `[addr, addr+size)`.
fn register_holding(data: &Funcdata, fc: &FuncCallSpecs, addr: &Address, size: int4) -> Option<(int4, u64, int4)> {
    let sp = addr.get_space()?;
    let (idx, off) = (sp.get_index(), addr.get_offset());
    argument_registers(model_of(data, fc)?)
        .into_iter()
        .find(|&(ridx, roff, rsz)| ridx == idx && roff <= off && off + size.max(0) as u64 <= roff + rsz as u64)
}

/// The word-sized register around `[off, off+size)`, for one that passes no argument and
/// that own code reads (AArch64 `w8` to `w17`, i386 `edx`), or the vector register that
/// holds it. A flag or a part below 32 bits has none.
fn whole_word(data: &Funcdata, fc: &FuncCallSpecs, idx: int4, off: u64, size: int4) -> Option<(int4, u64, int4)> {
    let word = data.get_arch().manage().get_default_code_space()?.get_addr_size() as u64;
    let start = off - off % word.max(1);
    let model = model_of(data, fc)?;
    let passes = |entry: &crate::fspec::ParamEntry| {
        // AArch64's `x8` is a scratch register, but where a large value is returned.
        entry.get_type() != crate::dtype::type_class::TYPECLASS_HIDDENRET
            && entry.get_space().get_index() == idx
            && entry.get_base() < start + word && start < entry.get_base() + entry.get_size() as u64
    };
    // The vector registers stand behind the core ones, and half of one is no word of its own.
    let vector = |entry: &&crate::fspec::ParamEntry| entry.get_type() == crate::dtype::type_class::TYPECLASS_FLOAT;
    let vectors: Vec<_> = model.input().get_entry().iter().filter(vector).filter(|entry| entry.get_space().get_index() == idx).collect();
    if vectors.iter().any(|entry| entry.get_base() <= start) {
        let end = off + size as u64;
        let around = |entry: &&&crate::fspec::ParamEntry| entry.get_base() <= off && end <= entry.get_base() + entry.get_size() as u64;
        return vectors.iter().find(around).map(|entry| (idx, entry.get_base(), entry.get_size()));
    }
    let first = model.output().get_entry().iter().find(|entry| !vector(entry) && entry.get_space().get_index() == idx);
    let own = !model.input().get_entry().iter().any(passes) && !first.is_some_and(passes);
    (own && size >= 4 && word >= 4 && off + size as u64 <= start + word).then_some((idx, start, word as int4))
}

/// The direct callee entry of `fc` worth reading: a valid entry, not a PLT
/// stub, and no explicit effect override.
fn local_callee(fc: &FuncCallSpecs) -> Option<&Address> {
    let entry = fc.get_entry_address();
    (!entry.is_invalid() && fc.plt_stub().is_none() && !fc.proto().has_effect_override()).then_some(entry)
}

/// Read, for every direct call of `data` whose callee's own walk stopped at a
/// returning call or at its bounds, the call tree of that callee for each argument register a
/// later call may take across it ([`scan_forward`]), and record it on `data`.
pub fn seed(arch: &mut Architecture, data: &mut Funcdata) {
    let userops = crate::kuna_rustabi::probe_user_ops(arch);
    let mut wanted: Vec<(Address, (int4, u64, int4))> = Vec::new();
    let mut carried: Vec<(OpId, Vec<((int4, u64, int4), OpId)>)> = Vec::new();
    let mut owned: Vec<(OpId, Vec<(int4, u64, int4)>)> = Vec::new();
    let mut untaken: Vec<(Address, (int4, u64, int4))> = Vec::new();
    let mut unread: Vec<(Address, (int4, u64, int4))> = Vec::new();
    let mut reads = crate::kuna_fasthash::FxHashMap::default();
    let mut models: Vec<(&crate::fspec::ProtoModel, Vec<(int4, u64, int4)>)> = Vec::new();
    let live = live_after_calls(data);
    let mut cleared: Vec<(OpId, Vec<(int4, u64)>)> = Vec::new();
    for i in 0..data.num_calls() {
        let fc = data.get_call_specs(i);
        let Some(entry) = local_callee(fc) else { continue };
        cleared.push((fc.get_op(), cleared_before(data, fc.get_op())));
        let Some(w) = data.kuna_callee_ret_writes(entry) else { continue };
        if !w.is_complete() && !w.stopped_at_call() {
            continue;
        }
        let Some(model) = model_of(data, fc) else { continue };
        if !models.iter().any(|(m, _)| std::ptr::eq(*m, model)) {
            models.push((model, argument_registers(model)));
        }
        let Some((_, regs)) = models.iter().find(|(m, _)| std::ptr::eq(*m, model)) else { continue };
        let regs = regs.clone();
        // Also the register of the hidden result pointer, which every caller may leave set.
        for entry_of in model.input().get_entry().iter().filter(|e| e.get_type() == crate::dtype::type_class::TYPECLASS_HIDDENRET) {
            let hidden = (entry_of.get_space().get_index(), entry_of.get_base(), entry_of.get_size());
            if entry_of.get_space().get_type() == spacetype::IPTR_PROCESSOR && !regs.contains(&hidden)
                && !untaken.iter().any(|(x, y)| x == entry && *y == hidden) && hands_on(data, entry, hidden)
            {
                untaken.push((entry.clone(), hidden));
            }
        }
        // And each parameter it states, for `kuna_unreadplace`.
        for (at, size, _) in data.kuna_protoorder_types(entry).into_iter().flat_map(|stated| stated.inputs.iter()) {
            let Some(space) = at.get_space().filter(|space| space.get_type() == spacetype::IPTR_PROCESSOR) else { continue };
            let stated = (space.get_index(), at.get_offset(), *size);
            if !unread.iter().any(|(x, y)| x == entry && *y == stated) && hands_on(data, entry, stated) {
                unread.push((entry.clone(), stated));
            }
        }
        let mut own = scan_own_reads(data, fc.get_op());
        for &reg in live.get(&fc.get_op()).into_iter().flatten() {
            if !own.iter().any(|r| r.0 == reg.0 && r.1 < reg.1 + reg.2.max(0) as u64 && reg.1 < r.1 + r.2.max(0) as u64) {
                own.push(reg);
            }
        }
        if !w.is_complete() {
            for &(idx, off, size) in &own {
                let within = |r: &&(int4, u64, int4)| r.0 == idx && r.1 < off + size as u64 && off < r.1 + r.2 as u64;
                if let Some(r) = regs.iter().find(within).copied().or_else(|| whole_word(data, fc, idx, off, size)) {
                    if !wanted.iter().any(|(e, x)| e == entry && *x == r) {
                        wanted.push((entry.clone(), r));
                    }
                }
            }
        }
        if !own.is_empty() {
            owned.push((fc.get_op(), own));
        }
        let found = scan_forward(data, fc.get_op(), &regs, &mut reads);
        if found.is_empty() {
            continue;
        }
        let mut ask = |e: &Address, r: (int4, u64, int4)| {
            if !untaken.iter().any(|(x, y)| x == e && *y == r) && hands_on(data, e, r) {
                untaken.push((e.clone(), r));
            }
        };
        for &(r, reader) in &found {
            ask(entry, r);
            let later = data.get_call_specs_index(reader).map(|k| data.get_call_specs(k)).and_then(local_callee);
            if let (Some(e2), Some(k)) = (later, regs.iter().position(|&x| x == r)) {
                for &r2 in &regs[k + 1..] {
                    ask(e2, r2);
                }
            }
        }
        if !w.is_complete() {
            for &(r, _) in &found {
                if !wanted.iter().any(|(e, x)| e == entry && *x == r) {
                    wanted.push((entry.clone(), r));
                }
            }
        }
        carried.push((fc.get_op(), found));
    }
    for (op, regs) in owned {
        data.kuna_set_argkeep_own(op, regs);
    }
    for (op, regs) in cleared.into_iter().filter(|(_, regs)| !regs.is_empty()) {
        data.kuna_set_cleared(op, regs);
    }
    for (op, regs) in carried {
        for &(_, reader) in &regs {
            data.kuna_add_argkeep_reader(reader);
        }
        data.kuna_set_argkeep_carried(op, regs);
    }
    for (entry, r) in untaken {
        let Some(sp) = entry.get_space() else { continue };
        let key = (sp.get_index(), entry.get_offset(), r);
        let never = match arch.kuna_callkeep.reg_untaken.get(&key) {
            Some(&n) => n,
            None => {
                let n = tree_never_takes(arch, &entry, r, false, 0, &mut Vec::new());
                arch.kuna_callkeep.reg_untaken.insert(key, n);
                n
            }
        };
        if never {
            data.kuna_set_argkeep_untaken(key);
        }
    }
    for (entry, r) in unread {
        let Some(sp) = entry.get_space() else { continue };
        if tree_never_takes(arch, &entry, r, true, 0, &mut Vec::new()) {
            data.kuna_set_argkeep_unread((sp.get_index(), entry.get_offset(), r));
        }
    }
    for (entry, r) in wanted {
        let Some(sp) = entry.get_space() else { continue };
        let tree = crate::p4_calls::kuna_callkeep::read_register_tree(arch, &entry, &userops, r);
        data.kuna_set_argkeep_tree((sp.get_index(), entry.get_offset(), r), tree);
    }
}

/// The registers that the block sets to zero in front of `call`, and to nothing after that:
/// `movs r1,#0` or `xor %edx,%edx`.
fn cleared_before(data: &Funcdata, call: OpId) -> Vec<(int4, u64)> {
    let place = |vn: VarnodeId| data.vbank().get(vn).map(|vn| (vn.get_space().get_index(), vn.get_offset(), vn.get_size()));
    let (mut found, mut written) = (Vec::new(), Vec::new());
    let mut at = data.op_previous_op(call);
    for _ in 0..MAX_SCAN_OPS {
        let Some(op) = at.and_then(|id| data.obank().get(id)).filter(|op| !op.is_call()) else { break };
        if let Some((space, off, _)) = op.get_out().and_then(place).filter(|to| !written.contains(&(to.0, to.1))) {
            let zero = match op.code() {
                OpCode::CPUI_COPY => op.get_in(0).and_then(|vn| data.vbank().get(vn)).is_some_and(|vn| vn.is_constant() && vn.get_offset() == 0),
                OpCode::CPUI_INT_XOR | OpCode::CPUI_INT_SUB => op.get_in(0).and_then(place) == op.get_in(1).and_then(place),
                // `xor %edx,%edx` clears the rest of `rdx` too.
                OpCode::CPUI_INT_ZEXT if op.get_in(0).and_then(place).is_some_and(|from| (from.0, from.1) == (space, off)) => {
                    at = at.and_then(|id| data.op_previous_op(id));
                    continue;
                }
                _ => false,
            };
            written.push((space, off));
            if zero {
                found.push((space, off));
            }
        }
        at = at.and_then(|id| data.op_previous_op(id));
    }
    found
}

/// Does the body at `entry` read the register `r` only by handing it, unwritten,
/// to the direct calls it makes, so that only their bodies can say whether it
/// is taken ([`tree_never_takes`])? Its own walk answers every other case.
fn hands_on(data: &Funcdata, entry: &Address, (idx, off, size): (int4, u64, int4)) -> bool {
    let Some(dead) = data.kuna_callee_entry_dead(entry) else { return false };
    let Some(space) = data.get_arch().manage().get_space(idx) else { return false };
    let addr = Address::new(std::rc::Rc::clone(space), off);
    dead.answers() && dead.never_takes_but_handed(&addr, size).is_some_and(|h| !h.is_empty())
}

/// Does the recovered body filed under `key` do no more with `[addr, addr+size)` than hand it
/// to calls?
fn idle_after(arch: &Architecture, key: (int4, u64), addr: &Address, size: int4) -> bool {
    arch.kuna_protoorder_types.get(&key).is_some_and(|stated| {
        stated.inputs.iter().filter(|(at, width, _)| crate::kuna_entryreads::overlaps(&[(at.clone(), *width)], addr, size)).all(|(at, _, _)| stated.idle.contains(at))
    })
}

/// Is the function at `entry` declared with a fixed list of integers and pointers that ends
/// in front of the argument register `r`?
fn declared_without(arch: &Architecture, entry: &Address, (idx, off, size): (int4, u64, int4)) -> bool {
    use crate::dtype::type_metatype::{TYPE_BOOL, TYPE_INT, TYPE_PTR, TYPE_UINT};
    let Some(pieces) = arch.symboltab.function_proto_pieces_across_scopes(entry) else { return false };
    let Some(model) = arch.eval_fp_current() else { return false };
    let regs = argument_registers(model);
    let Some(place) = regs.iter().position(|r| r.0 == idx && r.1 <= off && off + size as u64 <= r.1 + r.2 as u64) else { return false };
    let plain = pieces.intypes.iter().all(|ty| matches!(ty.get_metatype(), TYPE_INT | TYPE_UINT | TYPE_BOOL | TYPE_PTR));
    // A type of two registers may skip one to start at an even one.
    let taken: int4 = pieces.intypes.iter().map(|ty| if ty.get_size() > regs[place].2 { 3 } else { 1 }).sum();
    pieces.first_var_arg_slot < 0 && pieces.first_var_arg_slot != crate::fspec::PrototypePieces::RECOVERED_INPUT_TAIL && plain && place as int4 >= taken
}

/// Does the body at `entry` never take the register `r` (no path reads it
/// before writing it, and none leaves for code the walk does not read with it
/// unwritten), where a path that hands it unwritten to a direct call is
/// answered by that call's body in turn, at most
/// [`crate::p4_calls::kuna_callkeep::MAX_TREE_DEPTH`] calls deep and
/// [`crate::p4_calls::kuna_callkeep::MAX_TREE_BODIES`] bodies in all? A body
/// already on the way (recursion) answers no. With `recovered`, what the finished bodies and
/// the declared prototypes say counts too.
fn tree_never_takes(
    arch: &mut Architecture,
    entry: &Address,
    (idx, off, size): (int4, u64, int4),
    recovered: bool,
    depth: u32,
    seen: &mut Vec<(int4, u64)>,
) -> bool {
    let Some(key) = entry.get_space().map(|sp| (sp.get_index(), entry.get_offset())) else { return false };
    if seen.contains(&key) || seen.len() >= crate::p4_calls::kuna_callkeep::MAX_TREE_BODIES {
        return false;
    }
    seen.push(key);
    if recovered && declared_without(arch, entry, (idx, off, size)) {
        return true;
    }
    let Some(space) = arch.manage().get_space(idx).cloned() else { return false };
    let addr = Address::new(space, off);
    let Some(dead) = crate::p4_calls::kuna_calleedeadarg::probe_cached(arch, entry, idx) else { return false };
    if !dead.answers() {
        return false;
    }
    let Some(handed) = dead.never_takes_but_handed(&addr, size) else { return false };
    // The walk ended at those calls. `call f; mov 13(%rdi),%dl` reads what `f` leaves alone.
    if recovered && !handed.is_empty() && !idle_after(arch, key, &addr, size) {
        return false;
    }
    if !handed.is_empty() && depth >= crate::p4_calls::kuna_callkeep::MAX_TREE_DEPTH {
        return false;
    }
    handed.iter().all(|t| tree_never_takes(arch, t, (idx, off, size), recovered, depth + 1, seen))
}

/// The argument registers of `regs` that some path from the call `call` carries,
/// unwritten by any op of this function, to a later direct call whose callee
/// reads them ([`reader_reads`]), each with that call. A path goes on past a
/// call that reads the register, since the value may cross it to the next one,
/// and ends past [`MAX_SCAN_CALLS`] calls. The raw p-code is read before heritage: the
/// ops after the call in its block, then the blocks after it, each path ending
/// at an indirect call, a user op, a return or an indirect jump, within
/// [`MAX_SCAN_BLOCKS`] blocks and [`MAX_SCAN_OPS`] ops.
fn scan_forward(
    data: &Funcdata,
    call: OpId,
    regs: &[(int4, u64, int4)],
    reads: &mut crate::kuna_fasthash::FxHashMap<(OpId, usize), bool>,
) -> Vec<((int4, u64, int4), OpId)> {
    let mut found: Vec<((int4, u64, int4), OpId)> = Vec::new();
    let all: u32 = if regs.len() >= 32 { u32::MAX } else { (1u32 << regs.len()) - 1 };
    let reg_space = regs.first().map_or(-1, |r| r.0);
    let mut work: std::collections::VecDeque<(Option<OpId>, u32, usize)> =
        std::collections::VecDeque::from([(next_in_block(data, call), all, 0)]);
    let mut seen_blocks: Vec<crate::context::BlockId> = Vec::with_capacity(MAX_SCAN_BLOCKS);
    let mut budget = MAX_SCAN_OPS;
    while let Some((mut cur, mut live, mut crossed)) = work.pop_front() {
        let mut last = call;
        while let Some(op) = cur {
            if live == 0 || budget == 0 {
                break;
            }
            budget -= 1;
            last = op;
            let Some(o) = data.obank().get(op) else { break };
            match o.code() {
                OpCode::CPUI_CALL => {
                    if let Some(fc) = data.get_call_specs_index(op).map(|i| data.get_call_specs(i)) {
                        for k in 0..regs.len().min(32) {
                            if live & (1 << k) == 0 {
                                continue;
                            }
                            let takes = *reads.entry((op, k)).or_insert_with(|| {
                                let (idx, off, sz) = regs[k];
                                data.get_arch().manage().get_space(idx).is_some_and(|space| {
                                    reader_reads(data, fc, &Address::new(std::rc::Rc::clone(space), off), sz)
                                })
                            });
                            if takes && !found.contains(&(regs[k], op)) {
                                found.push((regs[k], op));
                            }
                        }
                    }
                    crossed += 1;
                    if crossed >= MAX_SCAN_CALLS {
                        live = 0;
                    }
                }
                // The cases of a switch are read as any other branch.
                OpCode::CPUI_BRANCHIND if o.get_parent().is_some_and(|block| data.bblocks_ref().block(block).size_out() > 0) => {}
                OpCode::CPUI_CALLIND | OpCode::CPUI_CALLOTHER | OpCode::CPUI_RETURN | OpCode::CPUI_BRANCHIND => {
                    live = 0;
                    break;
                }
                _ => {}
            }
            if let Some(out) = o.get_out().and_then(|v| data.vbank().get(v)) {
                if out.get_space().get_index() == reg_space {
                    let (ooff, oend) = (out.get_offset(), out.get_offset() + out.get_size().max(0) as u64);
                    for (k, &(_, off, sz)) in regs.iter().enumerate().take(32) {
                        if off < oend && ooff < off + sz as u64 {
                            live &= !(1 << k);
                        }
                    }
                }
            }
            cur = next_in_block(data, op);
        }
        if live == 0 || budget == 0 {
            continue;
        }
        let Some(parent) = data.obank().get(last).and_then(|o| o.get_parent()) else { continue };
        let block = data.bblocks_ref().block(parent);
        for k in 0..block.size_out() {
            let next = block.get_out(k);
            if seen_blocks.len() >= MAX_SCAN_BLOCKS || seen_blocks.contains(&next) {
                continue;
            }
            seen_blocks.push(next);
            let head = match data.bblocks_ref().block(next).kind() {
                crate::block::BlockKind::Basic(bd) => bd.op_head,
                _ => None,
            };
            work.push_back((head, live, crossed));
        }
    }
    found
}

/// The argument and result registers that are read after each call whose callee leaves them
/// alone, over any number of such calls: a liveness pass over the whole function, where
/// [`scan_own_reads`] looks a few calls ahead. gcc keeps a value in `rdx` over a long row of
/// calls, and the ones too far in front of its read lost their own result beside it.
fn live_after_calls(data: &Funcdata) -> crate::kuna_fasthash::FxHashMap<OpId, Vec<(int4, u64, int4)>> {
    let mut out = crate::kuna_fasthash::FxHashMap::default();
    let direct: Vec<_> = (0..data.num_calls()).map(|i| data.get_call_specs(i)).filter(|fc| local_callee(fc).is_some()).collect();
    let Some(model) = direct.iter().find_map(|fc| model_of(data, fc)) else { return out };
    let mut regs = argument_registers(model);
    for entry in model.output().get_entry().iter().filter(|e| e.get_join_record().is_none() && e.get_space().get_type() == spacetype::IPTR_PROCESSOR) {
        let reg = (entry.get_space().get_index(), entry.get_base(), entry.get_size());
        if entry.get_type() == crate::dtype::type_class::TYPECLASS_GENERAL && !regs.iter().any(|r| r.0 == reg.0 && r.1 == reg.1) {
            regs.push(reg);
        }
    }
    // Two bits each: the low byte, and the rest. `mov mem,%dl; xor $1,%dl` reads no old `edx`.
    regs.truncate(32);
    let bits = |k: usize| 3u64 << (2 * k);
    // Per call, the registers that its callee provably leaves alone, and those it takes.
    let mut kept = crate::kuna_fasthash::FxHashMap::default();
    let mut takes = crate::kuna_fasthash::FxHashMap::default();
    let mut known: Vec<(&Address, (u64, u64))> = Vec::new();
    for fc in &direct {
        let Some(entry) = local_callee(fc) else { continue };
        let mask = match known.iter().find(|(e, _)| *e == entry) {
            Some(&(_, masks)) => masks,
            None => {
                let touches = |w: &crate::kuna_rustabi::CalleeReturnWrites, r: &(int4, u64, int4)| {
                    w.written_ranges().iter().any(|&(idx, off, size)| idx == r.0 && off < r.1 + r.2 as u64 && r.1 < off + size as u64)
                };
                // Where the callee calls others, its call tree is read for what is live here.
                let writes = data.kuna_callee_ret_writes(entry)
                    .filter(|w| w.stopped_at_call() || w.is_complete() && crate::p4_calls::kuna_callkeep::did_work(data.get_arch().manage(), w));
                let mask = writes.map_or(0, |w| regs.iter().enumerate().filter(|(_, r)| {
                    data.get_arch().manage().get_space(r.0).is_some_and(|sp| {
                        w.stopped_at_call() && !touches(w, r) || w.proves_untouched(&Address::new(std::rc::Rc::clone(sp), r.1), r.2)
                    })
                }).fold(0u64, |mask, (k, _)| mask | bits(k)));
                let read = data.kuna_callee_entry_dead(entry).map_or(0, |dead| regs.iter().enumerate().filter(|(_, r)| {
                    data.get_arch().manage().get_space(r.0).is_some_and(|sp| dead.prefix_reads_low_byte(&Address::new(std::rc::Rc::clone(sp), r.1), r.2))
                }).fold(0u64, |mask, (k, _)| mask | bits(k)));
                // It may take a register only to hand it on.
                let stated = data.kuna_protoorder_types(entry).into_iter().flat_map(|stated| stated.inputs.iter()).filter_map(|(at, _, _)| {
                    regs.iter().position(|r| at.get_space().is_some_and(|sp| sp.get_index() == r.0) && at.get_offset() == r.1)
                }).fold(read, |mask, k| mask | bits(k));
                known.push((entry, (mask, stated)));
                (mask, stated)
            }
        };
        kept.insert(fc.get_op(), mask.0);
        takes.insert(fc.get_op(), mask.1);
    }
    if kept.values().all(|&mask| mask == 0) {
        return out;
    }
    // The parts that `vn` overlaps, and those that a write of it sets whole.
    let holding = |vn: VarnodeId| {
        let Some(vn) = data.vbank().get(vn) else { return (0u64, 0u64) };
        let (idx, off, size) = (vn.get_space().get_index(), vn.get_offset(), vn.get_size().max(0) as u64);
        let mut parts = (0, 0);
        for (k, r) in regs.iter().enumerate().filter(|(_, r)| r.0 == idx && off < r.1 + r.2 as u64 && r.1 < off + size) {
            let low = if vn.get_space().is_big_endian() { r.1 + r.2 as u64 - 1 } else { r.1 };
            let (has_low, has_rest) = (off <= low && low < off + size, size > 1 || off != low);
            parts.0 |= (u64::from(has_low) | u64::from(has_rest) << 1) << (2 * k);
            parts.1 |= (u64::from(has_low) | u64::from(size >= 4) << 1) << (2 * k);
        }
        parts
    };
    let stack = data.get_arch().manage().get_stack_space().and_then(|sp| sp.get_spacebase(0).ok());
    let moves_stack = |vn: VarnodeId| data.vbank().get(vn).zip(stack.as_ref()).is_some_and(|(vn, sp)| {
        sp.space.as_ref().is_some_and(|space| space.get_index() == vn.get_space().get_index()) && vn.get_offset() == sp.offset
    });
    let mut blocks: Vec<crate::context::BlockId> = Vec::new();
    let mut pushes = std::collections::HashSet::new();
    let mut set = 0u64;
    let mut seen = std::collections::HashSet::new();
    for op in data.obank().iter_alive().filter_map(|op| data.obank().get(op)) {
        if let Some(block) = op.get_parent().filter(|&block| seen.insert(block)) {
            blocks.push(block);
        }
        if op.get_out().is_some_and(moves_stack) {
            pushes.insert(op.get_addr().get_offset());
        }
        if let Some((_, whole)) = op.get_out().filter(|_| !op.is_call()).map(holding) {
            set |= whole;
        }
    }
    // Each block backwards, as what an op reads, what stays live over it, and the call it is.
    let place = |vn: VarnodeId| data.vbank().get(vn).map(|vn| (vn.get_space().get_index(), vn.get_offset(), vn.get_size()));
    let steps: crate::kuna_fasthash::FxHashMap<crate::context::BlockId, Vec<(u64, u64, Option<OpId>)>> = blocks.iter().map(|&block| {
        let mut steps = Vec::new();
        let mut at = data.bb_op_tail(block);
        while let Some(id) = at {
            at = data.op_previous_op(id);
            let Some(op) = data.obank().get(id) else { break };
            if op.is_call() {
                steps.push((takes.get(&id).copied().unwrap_or(0), kept.get(&id).copied().unwrap_or(0), Some(id)));
                continue;
            }
            let over = op.get_out().map(holding).map_or(u64::MAX, |(_, whole)| !whole);
            let same = op.num_input() == 2 && op.get_in(0).and_then(place) == op.get_in(1).and_then(place)
                && !matches!(op.code(), OpCode::CPUI_INT_MULT | OpCode::CPUI_INT_ADD | OpCode::CPUI_INT_AND | OpCode::CPUI_INT_OR);
            let read = if same || op.code() == OpCode::CPUI_RETURN {
                0
            } else {
                (0..op.num_input()).filter_map(|slot| op.get_in(slot)).fold(0, |mask, vn| mask | holding(vn).0)
            };
            // A pushed register that the function never sets only makes a slot.
            let read = if pushes.contains(&op.get_addr().get_offset()) { read & set } else { read };
            if read != 0 || over != u64::MAX {
                steps.push((read, over, None));
            }
        }
        (block, steps)
    }).collect();
    let walk = |block: crate::context::BlockId, mut live: u64, note: &mut dyn FnMut(OpId, u64)| {
        for &(read, over, call) in steps.get(&block).into_iter().flatten() {
            if let Some(call) = call {
                note(call, live);
            }
            live = live & over | read;
        }
        live
    };
    let mut entry_live: crate::kuna_fasthash::FxHashMap<crate::context::BlockId, u64> = Default::default();
    let end_live = |block: crate::context::BlockId, entry_live: &crate::kuna_fasthash::FxHashMap<crate::context::BlockId, u64>| {
        let node = data.bblocks_ref().block(block);
        (0..node.size_out()).fold(0, |mask, k| mask | entry_live.get(&node.get_out(k)).copied().unwrap_or(0))
    };
    for _ in 0..32 {
        let mut changed = false;
        for &block in blocks.iter().rev() {
            let live = walk(block, end_live(block, &entry_live), &mut |_, _| {});
            changed |= entry_live.insert(block, live) != Some(live);
        }
        if !changed {
            break;
        }
    }
    for &block in &blocks {
        walk(block, end_live(block, &entry_live), &mut |call, live| {
            let held = live & kept.get(&call).copied().unwrap_or(0);
            if held != 0 {
                out.insert(call, regs.iter().enumerate().filter(|(k, _)| held & bits(*k) != 0).map(|(_, &r)| r).collect());
            }
        });
    }
    out
}

/// The registers that this function's own code reads after `call` on some path that has
/// not written them since, as `(space index, offset, size)`.
///
/// No compiler reads a register a call may have clobbered. A result apart, such a read
/// says that the caller knew the callee leaves the register alone (`-fipa-ra`). Two
/// instructions read a register without wanting its value: one that takes both operands
/// from it (`xor ecx,ecx`), and one that also moves the stack pointer (`push ecx` makes a
/// slot, unless this function set the register before the call).
fn scan_own_reads(data: &Funcdata, call: OpId) -> Vec<(int4, u64, int4)> {
    let mut found: Vec<(int4, u64, int4)> = Vec::new();
    let stack = data.get_arch().manage().get_stack_space().and_then(|sp| sp.get_spacebase(0).ok());
    let register = |vn: &crate::varnode::Varnode| {
        let space = vn.get_space();
        space.get_type() == spacetype::IPTR_PROCESSOR && space.get_name() == "register"
    };
    let overlaps = |a: &(int4, u64, int4), b: &(int4, u64, int4)| {
        a.0 == b.0 && a.1 < b.1 + b.2.max(0) as u64 && b.1 < a.1 + a.2.max(0) as u64
    };
    let range = |vn: &crate::varnode::Varnode| (vn.get_space().get_index(), vn.get_offset(), vn.get_size());
    // Set once for two calls in a row: `mov 4(%esp),%ecx; push %ecx; call f; push %ecx; call f`.
    let keeps = |id: OpId, read: &(int4, u64, int4)| {
        data.get_call_specs_index(id).map(|i| data.get_call_specs(i)).and_then(local_callee).and_then(|entry| data.kuna_callee_ret_writes(entry)).is_some_and(|w| {
            data.get_arch().manage().get_space(read.0).is_some_and(|space| w.is_complete() && w.proves_untouched(&Address::new(std::rc::Rc::clone(space), read.1), read.2))
        })
    };
    // Is `read` written on every path that leads to the call?
    let set_before = |read: &(int4, u64, int4)| {
        let blocks = data.bblocks_ref();
        let Some(home) = data.obank().get(call).and_then(|op| op.get_parent()) else { return false };
        let (mut work, mut seen, mut budget) = (vec![(home, data.op_previous_op(call))], vec![], MAX_SCAN_OPS);
        while let Some((block, mut at)) = work.pop() {
            let mut set = false;
            while let Some(op) = at.and_then(|id| data.obank().get(id)).filter(|_| !set) {
                let keeps = || at.is_some_and(|id| keeps(id, read));
                if budget == 0 || matches!(op.code(), OpCode::CPUI_CALLIND | OpCode::CPUI_CALLOTHER) || op.code() == OpCode::CPUI_CALL && !keeps() {
                    return false;
                }
                budget -= 1;
                set = op.get_out().and_then(|vn| data.vbank().get(vn)).is_some_and(|out| overlaps(&range(out), read));
                at = at.and_then(|id| data.op_previous_op(id));
            }
            if set {
                continue;
            }
            let into = blocks.block(block);
            if into.size_in() == 0 || seen.len() >= MAX_SCAN_BLOCKS {
                return false;
            }
            for from in (0..into.size_in()).map(|k| into.get_in(k)) {
                if !seen.contains(&from) {
                    seen.push(from);
                    work.push((from, data.bb_op_tail(from)));
                }
            }
        }
        true
    };
    let mut work: std::collections::VecDeque<(Option<OpId>, Vec<(int4, u64, int4)>, usize)> =
        std::collections::VecDeque::from([(next_in_block(data, call), Vec::new(), 0)]);
    // What every path into a block so far had written: one that had written less can read more.
    let mut seen: Vec<(crate::context::BlockId, Vec<(int4, u64, int4)>)> = Vec::new();
    let mut budget = MAX_OWN_OPS;
    while let Some((mut cur, mut written, mut crossed)) = work.pop_front() {
        let mut last = call;
        let mut ended = false;
        while let Some(id) = cur {
            if budget == 0 {
                return found;
            }
            budget -= 1;
            last = id;
            let Some(op) = data.obank().get(id) else { break };
            match op.code() {
                OpCode::CPUI_CALL => {
                    crossed += 1;
                    ended = crossed >= MAX_SCAN_CALLS;
                }
                // A jump table's cases follow it like any other branch.
                OpCode::CPUI_CALLIND | OpCode::CPUI_CALLOTHER | OpCode::CPUI_RETURN => ended = true,
                _ => {
                    let inputs: Vec<_> = (0..op.num_input()).filter_map(|i| data.vbank().get(op.get_in(i)?)).collect();
                    let same = inputs.len() == 2 && range(inputs[0]) == range(inputs[1]) && !inputs[0].is_constant()
                        // `muls r3,r3` wants it, and `test dx,dx`.
                        && !matches!(op.code(), OpCode::CPUI_INT_MULT | OpCode::CPUI_INT_ADD | OpCode::CPUI_INT_AND | OpCode::CPUI_INT_OR);
                    let moves_stack = || {
                        let mut at = Some(id);
                        while let Some(next) = at.filter(|&n| data.obank().get(n).is_some_and(|o| o.get_addr() == op.get_addr())) {
                            let out = data.obank().get(next).and_then(|o| o.get_out()).and_then(|vn| data.vbank().get(vn));
                            if out.zip(stack.as_ref()).is_some_and(|(out, sp)| {
                                sp.space.as_ref().is_some_and(|space| overlaps(&range(out), &(space.get_index(), sp.offset, sp.size as int4)))
                            }) {
                                return true;
                            }
                            at = next_in_block(data, next);
                        }
                        false
                    };
                    for vn in inputs.into_iter().filter(|vn| register(vn)) {
                        let read = range(vn);
                        if !same && !found.contains(&read) && !written.iter().any(|w| overlaps(w, &read)) && (!moves_stack() || set_before(&read)) {
                            found.push(read);
                        }
                    }
                }
            }
            if ended {
                break;
            }
            if let Some(out) = op.get_out().and_then(|vn| data.vbank().get(vn)).filter(|vn| register(vn)) {
                written.push(range(out));
            }
            cur = next_in_block(data, id);
        }
        if ended {
            continue;
        }
        let Some(parent) = data.obank().get(last).and_then(|op| op.get_parent()) else { continue };
        let block = data.bblocks_ref().block(parent);
        for k in 0..block.size_out() {
            let next = block.get_out(k);
            let mut written = written.clone();
            if let Some((_, before)) = seen.iter_mut().find(|(block, _)| *block == next) {
                written.retain(|range| before.contains(range));
                if written.len() == before.len() {
                    continue;
                }
                *before = written.clone();
            } else if seen.len() < MAX_OWN_BLOCKS {
                written.sort_unstable();
                written.dedup();
                seen.push((next, written.clone()));
            } else {
                continue;
            }
            let head = match data.bblocks_ref().block(next).kind() {
                crate::block::BlockKind::Basic(bd) => bd.op_head,
                _ => None,
            };
            work.push_back((head, written, crossed));
        }
    }
    found
}

/// The op after `op` in its basic block, `None` at the block's end.
fn next_in_block(data: &Funcdata, op: OpId) -> Option<OpId> {
    data.obank().get(op).and_then(|o| o.basic_neighbours().1)
}

/// Does the direct call `fc` provably leave `[addr, addr+size)` alone: its
/// callee is a decoded local body that never writes a byte of it, read whole
/// as a leaf or as its call tree, every body of which did work no stub does?
pub fn leaves_alone(data: &Funcdata, fc: &FuncCallSpecs, addr: &Address, size: int4) -> bool {
    if !addr.get_space().is_some_and(|sp| sp.get_type() == spacetype::IPTR_PROCESSOR) {
        return false;
    }
    let Some(entry) = local_callee(fc) else { return false };
    let Some(w) = data.kuna_callee_ret_writes(entry) else { return false };
    // Every caller of this shows who reads the register after the call, so a walk through
    // ARM's mode switch answers as any other (`proves_untouched_for`).
    if w.is_complete() {
        return w.proves_untouched(addr, size)
            && (crate::p4_calls::kuna_callkeep::did_work(data.get_arch().manage(), w)
                || crate::p4_calls::kuna_calleeretpreserves::recovered_empty(data, entry));
    }
    let holding = register_holding(data, fc, addr, size)
        .or_else(|| whole_word(data, fc, addr.get_space()?.get_index(), addr.get_offset(), size));
    let (Some(sp), Some(reg)) = (entry.get_space(), holding) else { return false };
    data.kuna_argkeep_tree(&(sp.get_index(), entry.get_offset(), reg))
        .is_some_and(|t| t.is_complete() && t.proves_untouched(addr, size))
}

/// Does the direct call `fc` keep `[addr, addr+size)`, which the convention
/// says it kills, for a later call that reads it: a path carries the register
/// from `fc` unwritten to a call whose callee reads it ([`seed`]), and `fc`'s
/// callee [`leaves_alone`] it?
///
/// The register the convention kills and also passes an argument in (x86-64
/// gcc's `RDX`, the second half of a returned pair) is given up at every call
/// whatever the callee does, and a value kept there across one call reached the
/// next as a value no op defines. A value-returning callee's own write proof
/// does not keep such a register ([`crate::p4_calls::kuna_calleeretpreserves`]),
/// since one kept for no reader is an argument the next call does not take;
/// here the reader is shown.
pub fn keeps_for_reader(data: &Funcdata, fc: &FuncCallSpecs, addr: &Address, size: int4) -> bool {
    let Some(reg) = register_holding(data, fc, addr, size) else { return false };
    data.kuna_argkeep_carried(fc.get_op()).iter().any(|(r, _)| *r == reg)
        && !crate::p4_calls::kuna_callkeep::is_tail_call(data, fc)
        && leaves_alone(data, fc, addr, size)
}

/// Does the direct call `fc` keep `[addr, addr+size)`, which the convention says it
/// kills, for this function's own code to read ([`scan_own_reads`])?
///
/// `v = p->a; leaf(p); return v * 3;` keeps `v` in `r3` over a leaf that uses only `r1`
/// and `r2`, and the product read a variable nothing assigns.
pub fn keeps_for_own_read(data: &Funcdata, fc: &FuncCallSpecs, addr: &Address, size: int4) -> bool {
    let Some(space) = addr.get_space() else { return false };
    let (idx, off, end) = (space.get_index(), addr.get_offset(), addr.get_offset() + size.max(0) as u64);
    data.kuna_argkeep_own(fc.get_op()).iter().any(|&(i, o, s)| i == idx && o < end && off < o + s.max(0) as u64)
        && !crate::p4_calls::kuna_callkeep::is_tail_call(data, fc)
        // What the first return register holds is `calleeretpreserves`'s question. A vector
        // register that the callee never writes returns nothing.
        && crate::p4_calls::kuna_calleeretpreserves::first_output(fc, addr, size)
            .is_none_or(|entry| entry.get_type() == crate::dtype::type_class::TYPECLASS_FLOAT)
        && (leaves_alone(data, fc, addr, size) || returns_a_constant_beside(data, fc, addr, size))
}

/// Is the callee `mov eax,-260; ret`? That is no stub where the caller shows that it
/// knows the other registers to survive.
fn returns_a_constant_beside(data: &Funcdata, fc: &FuncCallSpecs, addr: &Address, size: int4) -> bool {
    let writes = local_callee(fc).and_then(|entry| data.kuna_callee_ret_writes(entry));
    writes.is_some_and(|w| w.is_complete() && w.instruction_count() >= 2 && !w.written_ranges().is_empty() && w.proves_untouched(addr, size))
}

/// Did the pre-pipeline scan find the call `reader` reading the argument
/// register that holds `[addr, addr+size)` past the call `call` ([`seed`])?
/// Every proof that a value crosses `call` for `reader` needs both bodies the
/// scan asks about, so a pair it did not record has none.
pub fn scanned_to(data: &Funcdata, call: OpId, addr: &Address, size: int4, reader: OpId) -> bool {
    let carried = data.kuna_argkeep_carried(call);
    if carried.is_empty() {
        return false;
    }
    let Some(fc) = data.get_call_specs_index(call).map(|i| data.get_call_specs(i)) else { return false };
    let Some(reg) = register_holding(data, fc, addr, size) else { return false };
    carried.iter().any(|&(r, later)| r == reg && later == reader)
}

/// Does the direct call `fc`'s callee read `[addr, addr+size)` as its own
/// input: its entry walk reads the low byte before writing it, for a value
/// that reaches something other than a store, on a walk that finished or on
/// the paths an abandoned one had decoded; or, reading nothing of it itself,
/// it hands it unwritten to a direct call whose target takes it?
pub fn reader_reads(data: &Funcdata, fc: &FuncCallSpecs, addr: &Address, size: int4) -> bool {
    // A stated list needs no body.
    if fc.is_input_locked() && fc.proto().has_store() {
        let holds = |at: &Address, wide: int4| at == addr && wide <= size;
        return (0..fc.proto().num_params())
            .filter_map(|i| fc.proto().get_param(i))
            .any(|parameter| holds(&parameter.get_address(), parameter.get_size()));
    }
    let Some(dead) = readable_body(data, fc).and_then(|entry| data.kuna_callee_entry_dead(entry)) else {
        // The load is gone once its constant stands in the call; the scan has seen it.
        return data.kuna_argkeep_is_reader(fc.get_op()) || loaded_at_another_call(data, fc, addr, size);
    };
    let Some(entry) = local_callee(fc) else { return false };
    dead.prefix_reads_low_byte(addr, size)
        || (!dead.proves_read(addr, size)
            && data.kuna_callee_entry_through(entry).is_some_and(|t| t.proves_input(addr, size)))
}

/// Is `reader` a call of an import that takes `[addr, addr+size)`, kept for it over an earlier
/// call ([`seed`])? What else the function does with the value says nothing then.
pub fn kept_for_import(data: &Funcdata, reader: OpId, addr: &Address, size: int4) -> bool {
    data.kuna_argkeep_is_reader(reader)
        && data.get_call_specs_index(reader).map(|i| data.get_call_specs(i)).is_some_and(|fc| readable_body(data, fc).is_none())
        && (0..data.num_calls()).any(|i| scanned_to(data, data.get_call_specs(i).get_op(), addr, size, reader))
}

/// The entry of a local callee of which at least one instruction was read.
fn readable_body<'a>(data: &Funcdata, fc: &'a FuncCallSpecs) -> Option<&'a Address> {
    local_callee(fc).filter(|entry| data.kuna_callee_ret_writes(entry).is_none_or(|w| w.instruction_count() > 0))
}

/// Does another call of the same import load `[addr, addr+size)` for it: a write in front of
/// the call that nothing in between reads? The import has no body to ask.
fn loaded_at_another_call(data: &Funcdata, fc: &FuncCallSpecs, addr: &Address, size: int4) -> bool {
    let entry = fc.get_entry_address();
    let Some(space) = addr.get_space().filter(|_| !entry.is_invalid()) else { return false };
    let (start, end) = (addr.get_offset(), addr.get_offset() + size.max(0) as u64);
    let touches = |vn: VarnodeId| data.vbank().get(vn).is_some_and(|vn| {
        vn.get_space().get_index() == space.get_index() && vn.get_offset() < end && start < vn.get_offset() + vn.get_size().max(0) as u64
    });
    (0..data.num_calls()).map(|i| data.get_call_specs(i)).filter(|other| other.get_op() != fc.get_op() && other.get_entry_address() == entry).any(|other| {
        let mut at = data.op_previous_op(other.get_op());
        let mut read_at: Option<&Address> = None;
        for _ in 0..MAX_SCAN_OPS {
            let Some(op) = at.and_then(|id| data.obank().get(id)).filter(|op| !op.is_call()) else { return false };
            if read_at.is_some_and(|read| read != op.get_addr()) {
                return false;
            }
            if op.get_out().is_some_and(touches) {
                // `umull r2,r1,..` for `r1` loads nothing into `r2`.
                return !data.obank().iter_at(op.get_addr()).filter_map(|(_, id)| data.obank().get(id)?.get_out()).any(|out| {
                    !touches(out) && data.vbank().get(out).is_some_and(|out| out.get_space().get_index() == space.get_index() && out.get_size() >= size.min(4))
                });
            }
            // The flags that the loading instruction sets are its own reads.
            if (0..op.num_input()).filter_map(|slot| op.get_in(slot)).any(touches) {
                read_at = Some(op.get_addr());
            }
            at = at.and_then(|id| data.op_previous_op(id));
        }
        false
    })
}

/// Does the value `vn`, read by the direct call `call` in `[addr, addr+size)`,
/// reach a later direct call (`reader`, or any when `None`) as its argument in
/// the same register? Returns the reader it reached.
///
/// Across a call that may write the register, heritage carries the value
/// through an INDIRECT, and each one on the way must pass
/// [`crate::p4_calls::kuna_calleepreserves::preserved_for_reader_strictly`]
/// for the reader. A register the convention kills that [`keeps_for_reader`] kept
/// has no INDIRECT at all: the reader [`seed`] found for it reads `vn` itself,
/// its callee [`reader_reads`] the register, and `call`'s callee
/// [`leaves_alone`] it.
pub fn carried(
    data: &Funcdata,
    call: OpId,
    vn: VarnodeId,
    addr: &Address,
    size: int4,
    reader: Option<OpId>,
) -> Option<OpId> {
    if data.kuna_argkeep_carried(call).is_empty() {
        return None;
    }
    let Some(c) = data.obank().get(call) else { return None };
    let at = c.get_addr().clone();
    let firsts: Vec<OpId> = data
        .obank()
        .iter_at(&at)
        .map(|(_, id)| id)
        .filter(|&id| indirect_at(data, id, call) && output_overlaps(data, id, addr, size))
        .collect();
    for first in firsts {
        if let Some(r) = carried_from(data, first, reader) {
            return Some(r);
        }
    }
    let reg = data.get_call_specs_index(call).and_then(|i| register_holding(data, data.get_call_specs(i), addr, size))?;
    let fc = data.get_call_specs(data.get_call_specs_index(call)?);
    data.kuna_argkeep_carried(call).iter().find_map(|&(r, later)| {
        let reads_vn = data.obank().get(later).is_some_and(|o| o.get_slot(vn) >= 1);
        let fc2 = data.get_call_specs_index(later).map(|i| data.get_call_specs(i))?;
        (r == reg
            && reader.is_none_or(|x| x == later)
            && reads_vn
            && reader_reads(data, fc2, addr, size)
            && leaves_alone(data, fc, addr, size))
            .then_some(later)
    })
}

/// [`carried`] from the INDIRECT `first`: the chain of INDIRECTs its output
/// runs through, to a direct call that reads it.
fn carried_from(data: &Funcdata, first: OpId, reader: Option<OpId>) -> Option<OpId> {
    let mut links = vec![first];
    let mut todo = vec![first];
    while let Some(link) = todo.pop() {
        let out = data.obank().get(link)?.get_out()?;
        for d in data.vbank().get(out)?.descend_iter() {
            let Some(o) = data.obank().get(d) else { continue };
            match o.code() {
                OpCode::CPUI_CALL if reader.is_none_or(|r| r == d) => {
                    if o.get_slot(out) >= 1
                        && links
                            .iter()
                            .all(|&l| crate::p4_calls::kuna_calleepreserves::preserved_for_reader_strictly(data, l, d))
                    {
                        return Some(d);
                    }
                }
                OpCode::CPUI_INDIRECT
                    if !o.is_indirect_creation() && o.get_in(0) == Some(out) && links.len() < MAX_CARRY_LINKS =>
                {
                    links.push(d);
                    todo.push(d);
                }
                _ => {}
            }
        }
    }
    None
}

/// Does the call `reader` have a value for every argument register its
/// convention puts before `[addr, addr+size)`: one this function writes, or one
/// carried to it across earlier calls the argkeep evidence lets it through?
/// Only then does a register an earlier call gives up reach `reader`'s list,
/// which ends at the first register it has no value for.
fn fills_before(data: &Funcdata, reader: OpId, addr: &Address, size: int4) -> bool {
    let Some(fc) = data.get_call_specs_index(reader).map(|i| data.get_call_specs(i)) else { return false };
    let Some(o) = data.obank().get(reader) else { return false };
    let Some(model) = model_of(data, fc) else { return false };
    let regs = argument_registers(model);
    let Some(sp) = addr.get_space() else { return false };
    let Some(k) = regs.iter().position(|&(i, off, sz)| {
        i == sp.get_index() && off <= addr.get_offset() && addr.get_offset() < off + sz as u64
    }) else {
        return false;
    };
    regs[..k].iter().all(|&(idx, off, sz)| {
        (1..o.num_input()).filter_map(|j| o.get_in(j)).any(|v| {
            data.vbank().get(v).is_some_and(|x| {
                x.get_space().get_index() == idx
                    && x.get_offset() < off + sz as u64
                    && off < x.get_offset() + x.get_size().max(0) as u64
                    && written_for(data, v, reader)
            })
        })
    })
}

/// Is `vn`, read by the call `reader`, a value this function wrote, carried to
/// `reader` only across INDIRECTs that pass
/// [`crate::p4_calls::kuna_calleepreserves::preserved_for_reader_strictly`]?
fn written_for(data: &Funcdata, mut vn: VarnodeId, reader: OpId) -> bool {
    for _ in 0..MAX_CARRY_LINKS {
        let Some(v) = data.vbank().get(vn) else { return false };
        if v.is_constant() {
            return true;
        }
        let Some(def) = v.get_def() else { return false };
        let Some(o) = data.obank().get(def) else { return false };
        if o.code() != OpCode::CPUI_INDIRECT {
            return true;
        }
        if o.is_indirect_creation() || !crate::p4_calls::kuna_calleepreserves::preserved_for_reader_strictly(data, def, reader) {
            return false;
        }
        let Some(next) = o.get_in(0) else { return false };
        vn = next;
    }
    false
}

/// Does the output of `op` overlap `[addr, addr+size)`?
fn output_overlaps(data: &Funcdata, op: OpId, addr: &Address, size: int4) -> bool {
    data.obank()
        .get(op)
        .and_then(|o| o.get_out())
        .and_then(|v| data.vbank().get(v))
        .is_some_and(|v| v.intersects_range(addr, size))
}

/// Is `op` a non-creation INDIRECT guarding the call `call`?
fn indirect_at(data: &Funcdata, op: OpId, call: OpId) -> bool {
    let Some(o) = data.obank().get(op).filter(|o| o.code() == OpCode::CPUI_INDIRECT && !o.is_indirect_creation()) else {
        return false;
    };
    o.get_in(1)
        .and_then(|i| data.vbank().get(i))
        .filter(|i| i.get_space().get_type() == spacetype::IPTR_IOP)
        .is_some_and(|i| OpId::from(slotmap::KeyData::from_ffi(i.get_offset())) == call)
}

/// Give up, at the call spec `idx`, the active register trials at the end of
/// its argument list whose callee's call tree never takes them
/// ([`crate::p4_calls::kuna_calleedeadarg::CalleeEntryDead::never_takes`], or
/// [`tree_never_takes`] past the calls it makes): the value is [`carried`] to a
/// later call that reads it and has a value for every register before it
/// ([`fills_before`]), so the later call's list reaches it; or the list is one
/// this fix extended ([`extends`]).
///
/// The second case is the first one's other end. A list that was cut at a
/// register lost across an earlier call ends there no more, and the registers
/// after the last argument may hold what the caller left there for itself
/// (gcc keeps a value across a call that does not write it: `mov %eax,%ecx;
/// call take3; add %ecx,%eax`), which the list would now reach although the
/// callee never reads it.
///
/// Only from the end, so no argument after one moves: the highest active
/// register trial first, and the next below it only once that one is gone.
pub fn release_carried(data: &mut Funcdata, idx: int4) {
    let (op, positions, carries_in) = {
        let fc = data.get_call_specs(idx);
        let op = fc.get_op();
        if data.kuna_argkeep_carried(op).is_empty() && !data.kuna_argkeep_is_reader(op) {
            return;
        }
        if !data.obank().get(op).is_some_and(|o| !o.is_dead() && o.code() == OpCode::CPUI_CALL) {
            return;
        }
        let Some(entry) = local_callee(fc) else { return };
        let Some(dead) = data.kuna_callee_entry_dead(entry).filter(|d| d.answers()) else { return };
        let Some(model) = model_of(data, fc) else { return };
        let regs = argument_registers(model);
        let active = fc.active_input();
        let mut positions: Vec<(usize, int4, bool)> = Vec::new();
        let mut carries_in = false;
        for i in 0..active.get_num_trials() {
            let t = active.get_trial(i);
            if !t.is_active() {
                continue;
            }
            let a = t.get_address();
            let Some(sp) = a.get_space() else { return };
            if sp.get_type() != spacetype::IPTR_PROCESSOR {
                return;
            }
            let Some(k) = regs.iter().position(|&(ridx, roff, rsz)| {
                ridx == sp.get_index() && roff <= a.get_offset() && a.get_offset() < roff + rsz as u64
            }) else {
                return;
            };
            carries_in |= data.obank().get(op).and_then(|o| o.get_in(t.get_slot())).is_some_and(|v| extends(data, op, v));
            let key = (entry.get_space().map_or(-1, |sp| sp.get_index()), entry.get_offset(), regs[k]);
            let untaken = dead.never_takes(a, t.get_size()) || data.kuna_argkeep_untaken(&key);
            positions.push((k, i, untaken));
        }
        positions.sort_by(|x, y| y.0.cmp(&x.0));
        (op, positions, carries_in)
    };
    for (_, i, untaken) in positions {
        if !untaken {
            return;
        }
        let slot = data.get_call_specs(idx).active_input().get_trial(i).get_slot();
        let Some(vn) = data.obank().get(op).and_then(|o| o.get_in(slot)) else { return };
        let (addr, size) = {
            let t = data.get_call_specs(idx).active_input().get_trial(i);
            (t.get_address().clone(), t.get_size())
        };
        let handed = carried(data, op, vn, &addr, size, None).is_some_and(|r| fills_before(data, r, &addr, size));
        if !handed && !carries_in {
            return;
        }
        data.get_call_specs_mut(idx).get_active_input().get_trial_mut(i).mark_no_use();
        let size = data.vbank().get(vn).map_or(1, |v| v.get_size());
        let zero = data.new_constant(size, 0);
        let _ = data.op_set_input(op, zero, slot);
    }
}

/// Does the value `vn` reach the call `call` across an earlier call that only
/// the argkeep evidence lets it through
/// ([`crate::p4_calls::kuna_calleepreserves::preserved_only_by_argkeep`]): is
/// this an argument list the fix extended past where it used to end? The
/// INDIRECTs above `vn` are followed through their inputs, at most
/// [`MAX_CARRY_LINKS`] of them.
fn extends(data: &Funcdata, call: OpId, vn: VarnodeId) -> bool {
    let mut cur = vn;
    for _ in 0..MAX_CARRY_LINKS {
        let Some(def) = data.vbank().get(cur).and_then(|v| v.get_def()) else { return false };
        let Some(o) = data.obank().get(def).filter(|o| o.code() == OpCode::CPUI_INDIRECT && !o.is_indirect_creation()) else {
            return false;
        };
        if crate::p4_calls::kuna_calleepreserves::preserved_only_by_argkeep(data, def, call) {
            return true;
        }
        let Some(next) = o.get_in(0) else { return false };
        cur = next;
    }
    false
}

#[cfg(test)]
#[path = "kuna_argkeep/tests.rs"]
mod tests;
