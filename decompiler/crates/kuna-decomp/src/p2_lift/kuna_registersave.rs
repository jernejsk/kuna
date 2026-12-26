//! (kuna) Register save and restore helpers of ARCompact code, inlined.
//!
//! At `-Os` a prologue calls millicode: `bl __st_r13_to_r20` stores r13 to r20
//! into the frame the caller has made, and `__ld_r13_to_r20` loads them. Neither
//! follows the calling convention, so as an ordinary call it hid the caller's
//! arguments and result. libgcc's are named, and the compiler spec has a
//! call-fixup for each; in a stripped image, or with another compiler's, only
//! their code says what they are.
//!
//! A callee is one when it runs straight to its return and does nothing but move
//! registers its callers want preserved, or the return address, between
//! themselves and words addressed from the stack pointer. One that a function
//! jumps to at its end, `__ld_r13_to_r20_ret`, also drops the frame, whose size
//! is in r12, and returns for the function.

use kuna_base::address::Address;
use kuna_base::space::spacetype;
use kuna_num::opcodes::OpCode;
use kuna_num::pcoderaw::VarnodeData;
use kuna_sleigh::translate::PcodeEmit;

use crate::architecture::Architecture;
use crate::fspec::effect_type;

/// The longest helper: r13 to r25, fp, gp and blink, and the return.
const MAX_INSTRUCTIONS: usize = 18;

#[derive(Default)]
struct Collect(Vec<(OpCode, Option<VarnodeData>, Vec<VarnodeData>)>);

impl PcodeEmit for Collect {
    fn dump(&mut self, _addr: &Address, opc: OpCode, out: Option<&VarnodeData>, ins: &[VarnodeData]) {
        self.0.push((opc, out.cloned(), ins.to_vec()));
    }
}

/// Is the code at `entry` such a helper?
pub(crate) fn is_helper(arch: &Architecture, entry: &Address) -> bool {
    if !arch.archid.starts_with("ARCompact:") {
        return false;
    }
    let Some(model) = arch.default_fp() else { return false };
    let register = |name| arch.translate().get_register_data(name).ok();
    let (Some(sp), Some(blink), Some(pcl), Some(frame)) = (register("sp"), register("blink"), register("pcl"), register("r12")) else { return false };
    let kept = |v: &VarnodeData| {
        *v == blink
            || *v != sp
                && v.size == 4
                && v.space.as_ref().is_some_and(|space| {
                    space.get_type() == spacetype::IPTR_PROCESSOR
                        && model.has_effect(&Address::new(space.clone(), v.offset), 4) == effect_type::UNAFFECTED
                })
    };
    let kind = |v: &VarnodeData| v.space.as_ref().map(|space| space.get_type());
    let constant = |v: &VarnodeData| kind(v) == Some(spacetype::IPTR_CONSTANT);
    let temporary = |v: &VarnodeData| kind(v) == Some(spacetype::IPTR_INTERNAL);
    let mut at = entry.clone();
    let mut moved = false;
    for _ in 0..MAX_INSTRUCTIONS {
        let mut code = Collect::default();
        let Ok(length) = arch.translate().one_instruction(&mut code, &at) else { return false };
        let mut stack = vec![sp.clone()];
        let mut values: Vec<VarnodeData> = Vec::new();
        for (opcode, out, ins) in &code.0 {
            let value = |v: &VarnodeData| kept(v) || values.contains(v);
            match (opcode, out, ins.as_slice()) {
                (OpCode::CPUI_RETURN, _, [to, ..]) => return moved && (*to == blink || values.contains(to)),
                (OpCode::CPUI_STORE, _, [_, to, from]) if stack.contains(to) && value(from) => moved = true,
                (OpCode::CPUI_LOAD, Some(to), [_, from]) if stack.contains(from) && (kept(to) || temporary(to)) => {
                    moved = true;
                    values.push(to.clone());
                }
                (OpCode::CPUI_COPY | OpCode::CPUI_INT_ADD | OpCode::CPUI_INT_SUB, Some(to), [from, rest @ ..])
                    if stack.contains(from) && rest.iter().all(|v| constant(v) || *v == frame) && (temporary(to) || *to == sp) =>
                {
                    stack.push(to.clone());
                }
                (OpCode::CPUI_COPY | OpCode::CPUI_INT_AND, Some(to), [from, rest @ ..])
                    if value(from) && rest.iter().all(constant) && (temporary(to) || *to == pcl || *opcode == OpCode::CPUI_COPY && kept(to)) =>
                {
                    values.push(to.clone());
                }
                _ => return false,
            }
        }
        if code.0.is_empty() || length <= 0 {
            return false;
        }
        at = &at + length as i64;
    }
    false
}
