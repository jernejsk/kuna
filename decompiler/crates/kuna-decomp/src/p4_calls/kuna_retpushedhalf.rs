//! (kuna) A register the function only ever **pushed** is not a value the
//! function placed in a return register.
//!
//! # The symptom
//!
//! A four-argument XOR decryptor returning the buffer it allocated:
//!
//! ```text
//! undefined16 sub_10e27(long a0,int a1,long a2,int a3,unsigned long a4)
//! {
//!   ...
//!   v1._8_8_ = a4;
//!   return v1._0_16_;
//! }
//! ```
//!
//! There is no fifth argument and no 128-bit return. The prologue pushes `R8`
//! to realign the stack and the epilogue pops that slot into `RDX`:
//!
//! ```text
//! 10e3d:  push %r8
//!   ...
//! 10e73:  pop  %rdx
//! 10e7a:  ret
//! ```
//!
//! # Why it happens
//!
//! `RDX` at the RETURN traces back to `R8` at entry, so [`crate::
//! kuna_retinputhalf`] sees an unwritten Varnode in input-parameter storage at a
//! different address than the half it reaches, calls it a value the function
//! *placed* there, and keeps the half. Keeping the half is what gives `R8` a
//! reader, which is what makes `R8` a parameter — and `R8` being a parameter is
//! the whole of the evidence that the half is a returned argument. The predicate
//! is satisfied by an accident of stack maintenance.
//!
//! By the time the repair runs the accident is invisible: copy propagation has
//! collapsed the store and the load, and `RDX = COPY(R8)` at the RETURN is
//! byte-for-byte the shape a deliberate `mov %r8,%rdx` leaves behind. The
//! evidence only exists while the instructions are being lifted.
//!
//! # The rule
//!
//! A register is **push-only** when some stack-adjusting instruction stores it to
//! memory and no instruction in the function ever writes it. Its value came from
//! the caller, was saved once, and the function never produced a value of its
//! own for it — so whatever later reads that slot is restoring the stack, not
//! delivering a result, and the register is not a placement source.
//!
//! Recorded during the flow build ([`observe_instruction`], one pass over the
//! ops an instruction just emitted) and consulted by `kuna_retinputhalf`'s
//! terminal test. A register that is pushed and popped back into *itself* is
//! written by the pop, so the ordinary callee-saved save/restore never qualifies;
//! neither does a callee-saved register the function loads a value into before
//! returning it.
//!
//! # What it deliberately does not reach
//!
//! Nothing without a stack-adjusting store: `mov %r8,%rdx` — a genuine returned
//! fifth argument — and the untouched `RAX:RDX` of a real 128-bit return are
//! decided exactly as before. The residual ambiguity is a function that pushes an
//! argument register purely to preserve it across a call and pops it into a
//! *different* register that it then returns; nothing local separates that from
//! the alignment idiom, and this rule reads it as maintenance.
//!
//! Gated by `option retpushedhalf on|off`.

use kuna_base::address::Address;
use kuna_base::types::int4;
use kuna_num::opcodes::OpCode;

use crate::context::{OpId, VarnodeId};
use crate::funcdata::Funcdata;

/// A register location: space index, offset, size.
type RegLoc = (int4, u64, i32);

/// What the flow build saw about registers that are only ever saved.
///
/// Two flat vectors rather than sets: a function has a handful of pushes and a
/// few hundred register writes, and the only query is a linear overlap test made
/// at most twice per function.
#[derive(Debug, Clone, Default)]
pub struct PushedRegisters {
    /// Registers stored to memory by an instruction that also adjusts the stack
    /// pointer (the push).
    saved: Vec<RegLoc>,
    /// Every register any lifted op in the function writes.
    written: Vec<RegLoc>,
    /// Registers a stack-adjusting load writes (the pop), with the address of
    /// the instruction.
    popped: Vec<(RegLoc, u64)>,
    /// Registers an instruction that is not a pop writes.
    written_plain: Vec<RegLoc>,
    /// The fall-through addresses of the instructions that push a value.
    after_pushes: Vec<u64>,
    /// `saved` and `written` with the address of each instruction.
    saved_at: Vec<(RegLoc, u64)>,
    written_at: Vec<(RegLoc, u64)>,
    /// The fall-through addresses of calls, and of the pops right behind them.
    after_calls: Vec<u64>,
    /// The byte registers that divisions read, with the address of each.
    divisors: Vec<(RegLoc, u64)>,
    /// The addresses of the divisions.
    divisions: Vec<u64>,
}

/// Do two register locations overlap?
fn overlaps(a: &RegLoc, b: &RegLoc) -> bool {
    a.0 == b.0 && a.1 < b.1 + b.2 as u64 && b.1 < a.1 + a.2 as u64
}

/// Is the stack pointer `rsp`?
fn has_rsp(data: &Funcdata) -> bool {
    data.get_arch().manage().get_stack_space().and_then(|stack| stack.get_spacebase(0).ok()).is_some_and(|sp| {
        sp.offset == 0x20 && sp.size == 8 && sp.space.as_ref().is_some_and(|space| space.get_name() == "register")
    })
}

/// `rax`, `rcx`, `rdx`, `rsi`, `rdi` and `r8` to `r11`, which a call does not keep.
fn is_scratch(reg: &RegLoc) -> bool {
    matches!(reg.1, 0x0 | 0x8 | 0x10 | 0x30 | 0x38 | 0x80 | 0x88 | 0x90 | 0x98)
}

impl PushedRegisters {
    /// Is `addr`/`size` a register the function only ever pushed?
    pub fn is_push_only(&self, addr: &Address, size: i32) -> bool {
        let Some(sp) = addr.get_space() else { return false };
        let probe: RegLoc = (sp.get_index(), addr.get_offset(), size);
        self.saved.iter().any(|s| overlaps(s, &probe))
            && !self.written.iter().any(|w| overlaps(w, &probe))
    }

    /// Is `addr`/`size` a register the function writes only with pops, none
    /// directly after a push, and never pushes? Such a pop frees stack space:
    /// GCC's `call f; pop edx` frees the call's argument and `-Os`'s
    /// `pop edx; pop ecx` before `ret` frees the frame, so the register holds
    /// whatever the slot held, not a value the function returns in it. A
    /// `push 1; pop eax` sets its register and is not one.
    pub fn is_cleanup_pop(&self, addr: &Address, size: i32) -> bool {
        let Some(sp) = addr.get_space() else { return false };
        let probe: RegLoc = (sp.get_index(), addr.get_offset(), size);
        let mut pops = self.popped.iter().filter(|(p, _)| overlaps(p, &probe)).peekable();
        pops.peek().is_some()
            && pops.all(|(_, at)| !self.after_pushes.contains(at))
            && !self.written_plain.iter().any(|w| overlaps(w, &probe))
            && !self.saved.iter().any(|s| overlaps(s, &probe))
    }

    /// Is the last write of `addr`/`size` in front of one of `returns` a pop that frees the
    /// stack? What one path leaves there is no result on the others. The register may be scratch before that: `-Os` ends with `pop %rdx; ret` after
    /// a `push` that only aligned the stack. Nothing the function worked out may have been
    /// pushed, or the pop could bring it back.
    /// With `scratch`, x86-64, a scratch register that comes back in another one aligned the
    /// stack: what has to survive a call goes to `rbx` and the like.
    pub fn is_freed_last(&self, addr: &Address, size: i32, returns: &[u64], scratch: bool) -> bool {
        let Some(sp) = addr.get_space() else { return false };
        let probe: RegLoc = (sp.get_index(), addr.get_offset(), size);
        let last = |before: u64| self.written_at.iter().filter(|(w, at)| *at < before && overlaps(w, &probe)).map(|(_, at)| *at).max();
        // `call f; pop %edx; pop %ecx` frees what was pushed for `f`. A function that also
        // pops `eax` there may keep a pair over the call, if it pushed this half.
        let first = self.saved.iter().any(|s| overlaps(s, &probe)) && self.popped.iter().any(|(p, at)| self.after_calls.contains(at) && p.1 == 0);
        if !first && returns.iter().any(|&ret| last(ret).is_some_and(|at| self.after_calls.contains(&at) && self.popped.iter().any(|(p, popped)| *popped == at && overlaps(p, &probe)))) {
            return true;
        }
        returns.iter().any(|&ret| {
            last(ret).is_some_and(|at| {
                !self.after_pushes.contains(&at) && self.popped.iter().any(|(p, popped)| *popped == at && overlaps(p, &probe))
            })
        }) && self.saved_at.iter().all(|(reg, pushed)| scratch && is_scratch(reg) && !overlaps(reg, &probe) || !self.written_at.iter().any(|(w, at)| at < pushed && overlaps(w, reg)))
    }

    /// Is the last write of the byte `addr` in front of one of `returns` the divisor of a
    /// division behind it? `mov $60,%dl; div %dl` returns no ninth byte.
    fn is_divisor(&self, addr: &Address, size: i32, returns: &[u64]) -> bool {
        let Some(sp) = addr.get_space() else { return false };
        let probe: RegLoc = (sp.get_index(), addr.get_offset(), size);
        size == 1 && returns.iter().any(|&ret| {
            let last = self.written_at.iter().filter(|(w, at)| *at < ret && overlaps(w, &probe)).map(|(_, at)| *at).max();
            last.is_some_and(|last| self.divisors.iter().any(|(reg, at)| *reg == probe && last < *at && *at < ret))
        })
    }

    /// Is `rdx` in front of one of `returns` the remainder of a division, behind which only a
    /// byte of `rax` is set? `idiv %ecx; mov $15,%al; ret` returns the byte.
    fn is_remainder(&self, addr: &Address, returns: &[u64]) -> bool {
        let Some(sp) = addr.get_space().filter(|_| addr.get_offset() == 0x10) else { return false };
        let last = |probe: RegLoc, ret: u64| self.written_at.iter().filter(|(w, at)| *at < ret && overlaps(w, &probe)).max_by_key(|(_, at)| *at);
        returns.iter().any(|&ret| {
            let (upper, low) = (last((sp.get_index(), 0x10, 8), ret), last((sp.get_index(), 0, 8), ret));
            upper.zip(low).is_some_and(|((_, divided), (byte, set))| self.divisions.contains(divided) && divided < set && byte.2 == 1)
        })
    }

    /// Record that an instruction that pushes a value falls through to `at`.
    pub fn note_push_fallthrough(&mut self, at: u64) {
        self.after_pushes.push(at);
    }
}

/// Does the function write `addr`/`size` in front of its returns only to free the stack?
pub fn frees_stack(data: &Funcdata, addr: &Address, size: i32) -> bool {
    let returns: Vec<u64> = data
        .obank()
        .iter_code(OpCode::CPUI_RETURN)
        .filter_map(|id| data.obank().get(id))
        .filter(|ret| !ret.is_dead() && ret.get_halt_type() == 0)
        .map(|ret| ret.get_addr().get_offset())
        .collect();
    let pushed = data.kuna_pushed_registers();
    pushed.is_cleanup_pop(addr, size) || pushed.is_divisor(addr, size, &returns) || has_rsp(data) && pushed.is_remainder(addr, &returns) || pushed.is_freed_last(addr, size, &returns, has_rsp(data))
}

/// Retire a return trial after the first whose register the function writes only to free
/// the stack: `push eax; call g; pop edx` leaves the argument of `g` in `edx`. Joined to
/// `eax`, it was a use of that argument apart from the call, and the call lost it.
pub fn drop_freed(data: &Funcdata, active: &mut crate::fspec::ParamActive, returns: &[OpId]) {
    if data.get_func_proto().is_output_locked() {
        return;
    }
    let trials: Vec<i32> = (0..active.get_num_trials()).filter(|&i| active.get_trial(i).is_active()).collect();
    for &i in trials.iter().skip(1) {
        let trial = active.get_trial(i);
        // `edx` as the caller left it on some path is no upper half either.
        let found = || data.get_arch().x86_32_slots && returns.iter().any(|&ret| {
            let vn = data.obank().get(ret).filter(|op| !op.is_dead() && op.get_halt_type() == 0).and_then(|op| op.get_in(trial.get_slot()));
            vn.is_some_and(|vn| crate::kuna_returnuncomputed::left_as_found(data, vn))
        });
        if frees_stack(data, trial.get_address(), trial.get_size()) || found() {
            active.get_trial_mut(i).mark_inactive();
        }
    }
}

/// Is `addr` in the processor's `register` space?
fn is_register(addr: &Address) -> bool {
    addr.get_space().map(|s| s.get_name() == "register").unwrap_or(false)
}

/// The register a stored value came from, following the temporaries the same
/// instruction used to stage it.
///
/// An x86-64 `push %r8` is not `STORE(ram, RSP, R8)` but `t = COPY(R8)`,
/// `RSP = RSP - 8`, `STORE(ram, RSP, t)` — SLEIGH reads the operand into a
/// temporary before the stack pointer moves. Only ops belonging to this same
/// instruction are searched, so the walk cannot leave the instruction.
fn stored_register(data: &Funcdata, ops: &[OpId], vn: VarnodeId, depth: u32) -> Option<RegLoc> {
    if let Some(loc) = reg_loc(data, vn) {
        return Some(loc);
    }
    if depth >= 4 {
        return None;
    }
    // Before heritage every use is its own free Varnode, so the temporary is
    // matched by storage, not by identity.
    let want = vn_loc(data, vn)?;
    let src = ops.iter().find_map(|&o| {
        let op = data.obank().get(o)?;
        if op.code() != OpCode::CPUI_COPY {
            return None;
        }
        if op.get_out().and_then(|out| vn_loc(data, out)) != Some(want) {
            return None;
        }
        op.get_in(0)
    })?;
    stored_register(data, ops, src, depth + 1)
}

/// The storage of any Varnode: space index, offset, size.
fn vn_loc(data: &Funcdata, vn: VarnodeId) -> Option<RegLoc> {
    let v = data.vbank().get(vn)?;
    let addr = v.get_addr();
    Some((addr.get_space()?.get_index(), addr.get_offset(), v.get_size()))
}

/// The location of a Varnode, if it is a register.
fn reg_loc(data: &Funcdata, vn: VarnodeId) -> Option<RegLoc> {
    let v = data.vbank().get(vn)?;
    let addr = v.get_addr();
    if !is_register(addr) {
        return None;
    }
    Some((addr.get_space()?.get_index(), addr.get_offset(), v.get_size()))
}

/// The register a single-register pop writes: the ops LOAD through the stack
/// pointer, add the loaded width to it, and put the loaded value in one
/// register, directly or through the instruction's temporary.
fn popped_register(data: &Funcdata, ops: &[OpId], sploc: &RegLoc) -> Option<RegLoc> {
    let get = |o: &OpId| data.obank().get(*o);
    let load = ops.iter().filter_map(get).find(|o| {
        o.code() == OpCode::CPUI_LOAD && o.get_in(1).and_then(|p| reg_loc(data, p)).is_some_and(|p| p == *sploc)
    })?;
    let out = load.get_out()?;
    let width = data.vbank().get(out)?.get_size();
    let advances = ops.iter().filter_map(get).any(|o| {
        o.code() == OpCode::CPUI_INT_ADD
            && o.get_out().and_then(|v| reg_loc(data, v)) == Some(*sploc)
            && o.get_in(0).and_then(|v| reg_loc(data, v)) == Some(*sploc)
            && o.get_in(1).and_then(|c| data.vbank().get(c)).is_some_and(|c| c.is_constant() && c.get_offset() == width as u64)
    });
    if !advances {
        return None;
    }
    if let Some(loc) = reg_loc(data, out) {
        return Some(loc);
    }
    let tmp = vn_loc(data, out)?;
    ops.iter().filter_map(get).find_map(|o| {
        (o.code() == OpCode::CPUI_COPY && o.get_in(0).and_then(|v| vn_loc(data, v)) == Some(tmp))
            .then(|| o.get_out().and_then(|v| reg_loc(data, v)))
            .flatten()
    })
}

/// Record where the instruction with `ops` falls through to when it is a call, or a pop
/// right behind one.
pub fn note_argument_pop(data: &mut Funcdata, ops: &[OpId], next: u64) {
    if !data.get_arch().x86_32_slots {
        return;
    }
    let calls = ops.iter().filter_map(|&op| data.obank().get(op)).any(|op| matches!(op.code(), OpCode::CPUI_CALL | OpCode::CPUI_CALLIND));
    let at = ops.first().and_then(|&op| data.obank().get(op)).map(|op| op.get_addr().get_offset());
    let regs = data.kuna_pushed_registers_mut();
    let pops = at.is_some_and(|at| regs.after_calls.contains(&at) && regs.popped.iter().any(|(_, popped)| *popped == at));
    if calls || pops {
        regs.after_calls.push(next);
    }
}

/// Do the ops of one machine instruction push a value: store through the
/// stack pointer and move it, without being a call (whose store is the
/// return address)?
pub fn pushes_value(data: &Funcdata, ops: &[OpId]) -> bool {
    let Some(stackspc) = data.get_arch().manage().get_stack_space().cloned() else { return false };
    let Ok(spreg) = stackspc.get_spacebase(0) else { return false };
    let Some(spspace) = spreg.space.as_ref() else { return false };
    let sploc: RegLoc = (spspace.get_index(), spreg.offset, spreg.size as i32);
    let ops: Vec<_> = ops.iter().filter_map(|&o| data.obank().get(o)).collect();
    !ops.iter().any(|o| matches!(o.code(), OpCode::CPUI_CALL | OpCode::CPUI_CALLIND))
        && ops.iter().any(|o| {
            o.code() == OpCode::CPUI_STORE && o.get_in(1).and_then(|p| reg_loc(data, p)) == Some(sploc)
        })
        && ops.iter().any(|o| o.get_out().and_then(|v| reg_loc(data, v)) == Some(sploc))
}

/// Record what the ops just emitted for one machine instruction say about
/// saved-only registers (see the module docs).
///
/// Called from the flow build with `ops` the ops that instruction produced, in
/// emission order.
pub fn observe_instruction(data: &mut Funcdata, ops: &[OpId]) {
    let Some(stackspc) = data.get_arch().manage().get_stack_space().cloned() else { return };
    let Ok(spreg) = stackspc.get_spacebase(0) else { return };
    let Some(spspace) = spreg.space.as_ref() else { return };
    let sploc: RegLoc = (spspace.get_index(), spreg.offset, spreg.size as i32);

    let mut adjusts_sp = false;
    let mut written: Vec<RegLoc> = Vec::new();
    for &op in ops {
        let Some(o) = data.obank().get(op) else { continue };
        let Some(out) = o.get_out() else { continue };
        let Some(loc) = reg_loc(data, out) else { continue };
        if overlaps(&loc, &sploc) {
            adjusts_sp = true;
        }
        written.push(loc);
    }
    let popped = popped_register(data, ops, &sploc);
    let divides = ops.iter().filter_map(|&op| data.obank().get(op)).any(|op| {
        matches!(op.code(), OpCode::CPUI_INT_DIV | OpCode::CPUI_INT_REM | OpCode::CPUI_INT_SDIV | OpCode::CPUI_INT_SREM)
    });
    let divisors: Vec<RegLoc> = ops.iter().filter(|_| divides).filter_map(|&op| data.obank().get(op))
        .flat_map(|op| (0..op.num_input()).filter_map(|slot| op.get_in(slot)))
        .filter_map(|vn| reg_loc(data, vn)).filter(|reg| reg.2 == 1).collect();
    let at = ops.first().and_then(|&o| data.obank().get(o)).map(|o| o.get_addr().get_offset());
    let regs = data.kuna_pushed_registers_mut();
    for w in written.iter().filter(|w| !overlaps(w, &sploc)) {
        match (popped, at) {
            (Some(p), Some(at)) if p == *w => regs.popped.push((p, at)),
            _ => regs.written_plain.push(*w),
        }
    }

    let mut saved: Vec<RegLoc> = Vec::new();
    if adjusts_sp {
        for &op in ops {
            let Some(o) = data.obank().get(op) else { continue };
            if o.code() != OpCode::CPUI_STORE || o.num_input() < 3 {
                continue;
            }
            let Some(val) = o.get_in(2) else { continue };
            if let Some(loc) = stored_register(data, ops, val, 0) {
                if !overlaps(&loc, &sploc) {
                    saved.push(loc);
                }
            }
        }
    }

    let regs = data.kuna_pushed_registers_mut();
    if let Some(at) = at {
        regs.divisions.extend(divides.then_some(at));
        regs.divisors.extend(divisors.iter().map(|reg| (*reg, at)));
        regs.saved_at.extend(saved.iter().map(|reg| (*reg, at)));
        regs.written_at.extend(written.iter().map(|reg| (*reg, at)));
    }
    regs.written.append(&mut written);
    regs.saved.append(&mut saved);
}

#[cfg(test)]
#[path = "kuna_retpushedhalf/tests.rs"]
mod tests;
