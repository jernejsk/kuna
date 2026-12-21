//! (kuna) An ARM32 register jump or call whose target the instructions just
//! before it load as a constant: `ldr r0,=cont; bx r0`, `ldr pc,=cont`,
//! `movw r3,#lo; movt r3,#hi; blx r3`. Boot stubs and veneers leave a region
//! this way, and the target states its own mode in bit 0: SLEIGH's
//! `BXWritePC` sets `TB` from it, but the decode cannot commit a mode at a
//! target it does not know, so the walks continued the code there in the
//! mode of the region (or of the caller) and the rest of the stub decoded as
//! the other instruction set.
//!
//! [`ConstJumps::resolve`] folds the transfer and at most [`MAX_BACK`]
//! instructions that fall into it, all already decoded by the walk, and
//! answers the target with the mode the instruction itself writes into `TB`
//! (an instruction that writes none keeps the caller's mode: a Thumb
//! `mov pc,rN` does not switch). Only a word in executable memory is read, so
//! a jump through a GOT slot or any other data word is never followed.
//!
//! The target is a function entry for a jump too: code that leaves through a
//! loaded register goes to another routine (a boot stub's continuation, a
//! veneer's destination), and a raw image, whose bytes are writable, gives the
//! decompiler no literal to fold, so only an entry makes that code visible.
//! Where the decompiler does fold it, it follows the jump as before.

use std::cell::RefCell;
use std::rc::Rc;

use kuna_base::address::Address;
use kuna_base::space::AddrSpace;
use kuna_decomp::architecture::Architecture;
use kuna_num::opcodes::OpCode;
use kuna_num::pcoderaw::VarnodeData;
use kuna_sleigh::loadimage::LoadImage;
use kuna_sleigh::translate::Translate;

use super::kuna_switchtable::{falls_through, key_of, keys_overlap, mask, Key};
use super::walk::in_exec;
use super::xrefs::{decode, FullCapture, FullOp};

/// How many instructions before the transfer may set its register.
const MAX_BACK: usize = 4;

/// A register transfer with a constant target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ConstTransfer {
    /// The target, with the mode bit removed.
    pub(super) target: u64,
    /// The target's `TMode`: 1 Thumb, 0 A32.
    pub(super) mode: u32,
    /// A `blx rN` call rather than a jump.
    pub(super) call: bool,
}

/// The fold's view of one ARM32 language.
pub(super) struct ConstJumps {
    tb: Key,
    data: Option<Rc<AddrSpace>>,
    big_endian: bool,
    loader: Rc<RefCell<Box<dyn LoadImage>>>,
}

impl ConstJumps {
    /// The fold for `arch`, or `None` off 32-bit ARM.
    pub(super) fn new(arch: &Architecture, translate: &dyn Translate) -> Option<Self> {
        if !crate::loadimage_object::is_arm32_language(&arch.archid) {
            return None;
        }
        let data = arch.manage().get_default_data_space().cloned();
        let tb = translate.get_register_data("TB").ok()?;
        Some(Self {
            tb: key_of(&tb, data.as_ref())?,
            data,
            big_endian: translate.is_big_endian(),
            loader: arch.translate().loader_rc(),
        })
    }

    /// The constant target of the register jump or call at `at`, decoded in
    /// `mode` (the walk's mode override is in force), when the instructions
    /// that fall into it and that `decoded` names give its register one
    /// value. The last decode is `at` itself, so the decoder's context commits
    /// still describe it afterwards.
    pub(super) fn resolve(
        &self,
        translate: &dyn Translate,
        space: &Rc<AddrSpace>,
        at: u64,
        mode: u32,
        decoded: &dyn Fn(u64) -> bool,
        exec: &[(u64, u64)],
    ) -> Option<ConstTransfer> {
        let mut cap = FullCapture::default();
        decode(translate, at, space, &mut cap)?;
        let (transfer, call) = transfer_op(cap.ops())?;
        if is_const(&cap.ops()[transfer].ins[0]) {
            return None;
        }
        let mut chain = Vec::new();
        let mut cur = at;
        'back: for _ in 0..MAX_BACK {
            let steps: &[u64] = if mode == 1 { &[2, 4] } else { &[4] };
            for &step in steps {
                let Some(prev) = cur.checked_sub(step) else { continue };
                if !decoded(prev) {
                    continue;
                }
                let len = decode(translate, prev, space, &mut cap);
                let ops = cap.ops();
                if len == Some(step as u32)
                    && falls_through(ops)
                    && !ops.iter().any(|op| matches!(op.opcode, OpCode::CPUI_CALL | OpCode::CPUI_CALLIND))
                {
                    chain.push(prev);
                    cur = prev;
                    continue 'back;
                }
            }
            break;
        }
        let mut vals: Vec<(Key, u64)> = Vec::new();
        for &prev in chain.iter().rev() {
            if decode(translate, prev, space, &mut cap).is_some() {
                for op in cap.ops() {
                    self.step(op, &mut vals, exec);
                }
            }
        }
        decode(translate, at, space, &mut cap)?;
        let ops = cap.ops();
        let mut switched = None;
        for op in &ops[..transfer] {
            self.step(op, &mut vals, exec);
            if op.out.as_ref().and_then(|out| key_of(out, self.data.as_ref())).is_some_and(|key| keys_overlap(key, self.tb)) {
                switched = self.value(op.out.as_ref()?, &vals, exec);
            }
        }
        let target = self.value(&ops[transfer].ins[0], &vals, exec)?;
        let mode = match switched {
            Some(tb) => u32::from(tb != 0),
            None => mode,
        };
        let target = target & !1;
        let aligned = if mode == 0 { target.is_multiple_of(4) } else { target.is_multiple_of(2) };
        (aligned && target != at && in_exec(exec, target)).then_some(ConstTransfer { target, mode, call })
    }

    /// What `vn` holds: a constant, a tracked value, or a word of executable
    /// memory a direct operand names (a Thumb `ldr rN,[pc,#imm]` lifts to a
    /// copy of the literal itself).
    fn value(&self, vn: &VarnodeData, vals: &[(Key, u64)], exec: &[(u64, u64)]) -> Option<u64> {
        if is_const(vn) {
            return Some(vn.offset & mask(vn.size));
        }
        if self.data.as_ref().zip(vn.space.as_ref()).is_some_and(|(data, space)| Rc::ptr_eq(data, space)) {
            return (vn.size == 4).then(|| self.word(vn.offset, exec)).flatten();
        }
        let key = key_of(vn, self.data.as_ref())?;
        vals.iter().rev().find(|(k, _)| *k == key).map(|&(_, v)| v)
    }

    /// The 32-bit word at `addr`, when all of it is executable memory.
    fn word(&self, addr: u64, exec: &[(u64, u64)]) -> Option<u64> {
        let data = self.data.as_ref()?;
        if !in_exec(exec, addr) || !in_exec(exec, addr.checked_add(3)?) {
            return None;
        }
        let mut word = [0u8; 4];
        let at = Address::new(Rc::clone(data), addr);
        self.loader.try_borrow_mut().ok()?.load_fill(&mut word, &at).ok()?;
        Some(u64::from(if self.big_endian { u32::from_be_bytes(word) } else { u32::from_le_bytes(word) }))
    }

    /// Fold one op: its output takes the value the op computes from tracked
    /// values, or is forgotten.
    fn step(&self, op: &FullOp, vals: &mut Vec<(Key, u64)>, exec: &[(u64, u64)]) {
        let Some(out) = op.out.as_ref() else { return };
        let value = self.fold(op, vals, exec);
        let key = key_of(out, self.data.as_ref());
        invalidate_u64(vals, key);
        if let (Some(key), Some(value)) = (key, value) {
            vals.push((key, value & mask(out.size)));
        }
    }

    fn fold(&self, op: &FullOp, vals: &[(Key, u64)], exec: &[(u64, u64)]) -> Option<u64> {
        let get = |i: usize| self.value(op.ins.get(i)?, vals, exec);
        Some(match op.opcode {
            OpCode::CPUI_COPY | OpCode::CPUI_INT_ZEXT => get(0)?,
            OpCode::CPUI_INT_ADD => get(0)?.wrapping_add(get(1)?),
            OpCode::CPUI_INT_SUB => get(0)?.wrapping_sub(get(1)?),
            OpCode::CPUI_INT_AND => get(0)? & get(1)?,
            OpCode::CPUI_INT_OR => get(0)? | get(1)?,
            OpCode::CPUI_INT_XOR => get(0)? ^ get(1)?,
            OpCode::CPUI_INT_LEFT => get(0)?.checked_shl(u32::try_from(get(1)?).ok()?)?,
            OpCode::CPUI_INT_RIGHT => get(0)?.checked_shr(u32::try_from(get(1)?).ok()?)?,
            OpCode::CPUI_INT_EQUAL => u64::from(get(0)? == get(1)?),
            OpCode::CPUI_INT_NOTEQUAL => u64::from(get(0)? != get(1)?),
            OpCode::CPUI_BOOL_NEGATE => u64::from(get(0)? == 0),
            OpCode::CPUI_LOAD => {
                let data = self.data.as_ref()?;
                if op.ins.first()?.offset != u64::try_from(data.get_index()).ok()? || op.out.as_ref()?.size != 4 {
                    return None;
                }
                self.word(get(1)?, exec)?
            }
            _ => return None,
        })
    }
}

/// The index of the `BRANCHIND` or `CALLIND` that ends a register transfer,
/// and whether it is a call.
fn transfer_op(ops: &[FullOp]) -> Option<(usize, bool)> {
    let (index, op) = ops
        .iter()
        .enumerate()
        .find(|(_, op)| matches!(op.opcode, OpCode::CPUI_BRANCHIND | OpCode::CPUI_CALLIND))?;
    if op.ins.is_empty() {
        return None;
    }
    Some((index, op.opcode == OpCode::CPUI_CALLIND))
}

fn is_const(vn: &VarnodeData) -> bool {
    vn.space.as_ref().is_some_and(|space| space.get_type() == kuna_base::space::spacetype::IPTR_CONSTANT)
}

fn invalidate_u64(vals: &mut Vec<(Key, u64)>, key: Option<Key>) {
    let Some(key) = key else { return };
    vals.retain(|(k, _)| !keys_overlap(*k, key));
}
