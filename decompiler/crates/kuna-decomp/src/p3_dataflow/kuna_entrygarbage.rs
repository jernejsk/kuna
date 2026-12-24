//! (kuna) What stands in the upper part of `eax`, `ecx` or `edx` when an i386 function
//! starts is nothing the function was given.
//!
//! ```text
//!   setbe al              eax = PIECE(eax_in(1,3), a0 <= 10)
//!   shl   eax, 3          return eax << 3
//! ```
//!
//! gcc writes the low part alone, computes with all of it, and returns a byte. The rest
//! of the register is garbage that the result does not show, the caller's or what a call
//! left there, and it became a parameter:
//! `f(a0, a1) { return CONCAT31(a0 >> 8, a1 <= 10) << 3; }`, with the real one behind it.
//! Such a rest reads as zero. A register whose low part is read too can be an argument
//! passed in it, and what a call left in a joined value that is returned as it is has its
//! own handling. `movsbw %bl,%ax; ret` returns the caller's rest.
//!
//! On either x86, a rest that is on some path what a switch jumped to is no value either:
//! `jmp *%rax; ..; mov al, 2; ret` returned
//! `(dat_401c08[v1 & 7] + 0x401c08) & 0xffffffffffffff00 | 2`.

use kuna_base::space::spacetype;
use kuna_num::opcodes::OpCode::{self, *};

use crate::action::{ActionGroupList, Rule};
use crate::context::{OpId, VarnodeId};
use crate::funcdata::Funcdata;
use crate::kuna_divnarrow::constant;

/// One past `edx`: `eax`, `ecx` and `edx` are the first three registers.
const SCRATCH_END: u64 = 12;

pub struct RuleEntryGarbage {
    group: String,
}

impl RuleEntryGarbage {
    pub fn new(group: impl Into<String>) -> Self {
        Self { group: group.into() }
    }
}

/// Is `vn` an upper part of a scratch register's entry value whose low part nothing reads,
/// or of what a call left there, or a choice between two such?
fn is_garbage(data: &Funcdata, vn: VarnodeId, seen: &mut Vec<VarnodeId>) -> bool {
    if seen.contains(&vn) {
        return true;
    }
    if seen.len() > 16 {
        return false;
    }
    seen.push(vn);
    let Some(node) = data.vbank().get(vn) else { return false };
    let scratch = |vn: VarnodeId| {
        data.vbank().get(vn).filter(|v| v.is_input() && !v.is_type_lock()).is_some_and(|v| {
            v.get_space().get_type() == spacetype::IPTR_PROCESSOR && v.get_space().get_name() == "register" && v.get_offset() < SCRATCH_END
        })
    };
    // Every reader of a whole register takes an upper part of it.
    let upper_only = |vn: VarnodeId| {
        let mut readers = data.vbank().get(vn).into_iter().flat_map(|v| v.descend_iter()).filter_map(|op| data.obank().get(op));
        readers.all(|op| op.is_dead() || op.code() == CPUI_SUBPIECE && op.get_in(1).and_then(|c| constant(data, c)).is_some_and(|cut| cut > 0))
    };
    if !node.is_input() {
        let Some(op) = node.get_def().and_then(|def| data.obank().get(def)) else { return false };
        let left_by_a_call = |vn: VarnodeId| {
            let Some(node) = data.vbank().get(vn) else { return false };
            node.get_space().get_name() == "register"
                && node.get_offset() < SCRATCH_END
                && node.get_def().and_then(|def| data.obank().get(def)).is_some_and(|def| {
                    // Where the call may return something the rest can be the high half of it.
                    def.code() == CPUI_INDIRECT
                        && def.is_indirect_creation()
                        && (def.get_in(0).and_then(|vn| data.vbank().get(vn)).is_some_and(|vn| vn.is_indirect_zero())
                            || returns_elsewhere(data, def, node))
                })
        };
        return match op.code() {
            CPUI_SUBPIECE => {
                let upper = op.get_in(1).and_then(|cut| constant(data, cut)).is_some_and(|cut| cut > 0);
                upper && op.get_in(0).is_some_and(|whole| (scratch(whole) || left_by_a_call(whole)) && upper_only(whole))
            }
            CPUI_INDIRECT => left_by_a_call(vn) && node.get_offset() & 3 != 0,
            CPUI_MULTIEQUAL => (0..op.num_input()).all(|i| op.get_in(i).is_some_and(|input| is_garbage(data, input, seen))),
            _ => false,
        };
    }
    let start = node.get_offset() & !3;
    scratch(vn)
        && node.get_offset() != start
        && (1..=4).all(|size| {
            let low = kuna_base::address::Address::new(std::rc::Rc::clone(node.get_space()), start);
            data.find_varnode_input(size, &low).is_none_or(upper_only)
        })
}

/// Is `vn` the upper part of a register that on some path still holds the address a switch
/// jumped to, or on i386 what the caller left in it?
fn is_leftover(data: &Funcdata, vn: VarnodeId) -> bool {
    let def = |vn: VarnodeId| data.vbank().get(vn).and_then(|v| v.get_def()).and_then(|def| data.obank().get(def));
    let Some(cut) = def(vn).filter(|op| op.code() == CPUI_SUBPIECE && op.get_in(1).and_then(|cut| constant(data, cut)).is_some_and(|cut| cut > 0)) else {
        return false;
    };
    let (mut work, mut seen, mut entry) = (Vec::from_iter(cut.get_in(0)), Vec::new(), None);
    while let Some(vn) = work.pop() {
        if seen.contains(&vn) || seen.len() > 32 {
            continue;
        }
        seen.push(vn);
        let jumps = |op: OpId| data.obank().get(op).is_some_and(|op| !op.is_dead() && op.code() == CPUI_BRANCHIND);
        let Some(v) = data.vbank().get(vn) else { continue };
        if v.is_written() && v.descend_iter().any(jumps) && is_loaded(data, vn) {
            return true;
        }
        if v.is_input() && !v.is_type_lock() && v.get_space().get_name() == "register" && v.get_offset() < SCRATCH_END {
            entry = Some(vn);
        }
        let Some(op) = def(vn) else { continue };
        match op.code() {
            CPUI_MULTIEQUAL => work.extend((0..op.num_input()).filter_map(|slot| op.get_in(slot))),
            CPUI_COPY => work.extend(op.get_in(0)),
            _ => {}
        }
    }
    // An argument in the register would be read for itself, not only where paths join.
    data.get_arch().x86_32_slots
        && seen.len() > 1
        && entry.and_then(|entry| data.vbank().get(entry)).is_some_and(|v| {
            v.descend_iter().filter_map(|reader| data.obank().get(reader)).all(|reader| {
                reader.is_dead() || matches!(reader.code(), CPUI_MULTIEQUAL | CPUI_COPY) && reader.get_out().is_some_and(|out| seen.contains(&out))
            })
        })
}

/// Is `vn` computed from a table entry? A switch made of comparisons jumps with the number
/// itself, which is a value like any other.
fn is_loaded(data: &Funcdata, vn: VarnodeId) -> bool {
    let mut work = vec![(vn, 0)];
    while let Some((vn, depth)) = work.pop() {
        let Some(op) = data.vbank().get(vn).and_then(|v| v.get_def()).and_then(|def| data.obank().get(def)) else { continue };
        match op.code() {
            CPUI_LOAD => return true,
            CPUI_COPY | CPUI_INT_ADD | CPUI_INT_ZEXT | CPUI_INT_SEXT | CPUI_PTRADD | CPUI_PTRSUB if depth < 5 => {
                work.extend((0..op.num_input()).filter_map(|slot| op.get_in(slot)).map(|input| (input, depth + 1)));
            }
            _ => {}
        }
    }
    false
}

/// Does the INDIRECT `effect` belong to a call whose callee's recovered result leaves
/// `register` out, or that was recovered to return nothing?
fn returns_elsewhere(data: &Funcdata, effect: &crate::op::PcodeOp, register: &crate::varnode::Varnode) -> bool {
    let call = effect
        .get_in(1)
        .and_then(|cause| data.vbank().get(cause))
        .filter(|cause| cause.get_space().get_type() == spacetype::IPTR_IOP)
        .map(|cause| OpId::from(slotmap::KeyData::from_ffi(cause.get_offset())));
    let Some(entry) = call.and_then(|call| data.get_call_specs_index(call)).map(|at| data.get_call_specs(at).get_entry_address()) else { return false };
    let key = entry.get_space().map(|space| (space.get_index(), entry.get_offset()));
    if key.is_some_and(|key| data.kuna_callee_returns(key) == Some(crate::p4_calls::kuna_voidret::Returns::Void)) {
        return true;
    }
    let stated = data.kuna_protoorder_types(entry);
    stated.and_then(|stated| stated.result.as_ref()).is_some_and(|(at, size)| {
        at.get_space().is_some_and(|space| space.get_index() == register.get_space().get_index())
            && (register.get_offset() >= at.get_offset() + *size as u64 || register.get_offset() + register.get_size() as u64 <= at.get_offset())
    })
}

/// Does the function return `vn`, or its upper part, as it is?
fn is_returned(data: &Funcdata, vn: VarnodeId) -> bool {
    let (mut work, mut seen) = (vec![vn], Vec::new());
    while let Some(vn) = work.pop() {
        if seen.contains(&vn) {
            continue;
        }
        seen.push(vn);
        if seen.len() > 16 {
            return true;
        }
        for op in data.vbank().get(vn).into_iter().flat_map(|v| v.descend_iter()).filter_map(|op| data.obank().get(op)) {
            match op.code() {
                CPUI_RETURN => return true,
                CPUI_COPY | CPUI_MULTIEQUAL | CPUI_INDIRECT => work.extend(op.get_out()),
                // `mov dl,[m]; xor dl,1`: the upper part goes on beside the next low one,
                // or as the high half of `edx:eax`.
                CPUI_SUBPIECE if op.get_in(1).and_then(|cut| constant(data, cut)).is_some_and(|cut| cut > 0) => work.extend(op.get_out()),
                CPUI_PIECE if op.get_in(0) == Some(vn) => work.extend(op.get_out()),
                _ => {}
            }
        }
    }
    false
}

/// Is `vn` the upper part of what `eax` held when the function started?
fn from_entry_eax(data: &Funcdata, vn: VarnodeId) -> bool {
    let Some(node) = data.vbank().get(vn) else { return false };
    let whole = match node.get_def().and_then(|def| data.obank().get(def)) {
        Some(op) if op.code() == CPUI_SUBPIECE => op.get_in(0).and_then(|whole| data.vbank().get(whole)),
        Some(_) => None,
        None => Some(node),
    };
    whole.is_some_and(|whole| whole.is_input() && whole.get_space().get_name() == "register" && whole.get_offset() < 4)
}

/// The upper part `high` is a call's result on one path, and what `eax` held at entry on
/// another, where it says nothing: it reads as zero there.
fn clear_entry_paths(data: &mut Funcdata, high: VarnodeId) -> i32 {
    if !data.get_arch().x86_32_slots {
        return 0;
    }
    let def = |vn: VarnodeId| data.vbank().get(vn).and_then(|v| v.get_def()).and_then(|def| data.obank().get(def).map(|op| (def, op)));
    let Some((_, join)) = def(high).filter(|(_, op)| op.code() == CPUI_MULTIEQUAL) else { return 0 };
    let parts: Vec<OpId> = (0..join.num_input())
        .filter_map(|slot| join.get_in(slot))
        .filter(|&part| from_entry_eax(data, part) && is_garbage(data, part, &mut Vec::new()))
        .filter_map(|part| def(part).map(|(id, _)| id))
        .collect();
    for &part in &parts {
        let size = data.obank().get(part).and_then(|op| op.get_out()).and_then(|out| data.vbank().get(out)).map_or(1, |v| v.get_size());
        let zero = data.new_constant(size, 0);
        data.op_remove_input(part, 1);
        data.op_set_opcode(part, crate::typeop::seam_type_op_for(CPUI_COPY));
        if data.op_set_input(part, zero, 0).is_err() {
            return 0;
        }
    }
    i32::from(!parts.is_empty())
}

impl Rule for RuleEntryGarbage {
    fn get_op_list(&self) -> Vec<OpCode> {
        vec![CPUI_PIECE]
    }

    fn clone_rule(&self, groups: &ActionGroupList) -> Option<Box<dyn Rule>> {
        groups.contains(&self.group).then(|| Box::new(Self::new(self.group.clone())) as Box<dyn Rule>)
    }

    fn apply_op(&mut self, op: OpId, data: &mut Funcdata) -> i32 {
        let Some((high, out)) = data.obank().get(op).and_then(|op| Some((op.get_in(0)?, op.get_out()?))) else { return 0 };
        // A joined value that something computes with is no leftover beside the result.
        let works = data.vbank().get(out).is_some_and(|value| {
            value.descend_iter().filter_map(|reader| data.obank().get(reader)).any(|reader| {
                !matches!(reader.code(), CPUI_SUBPIECE | CPUI_RETURN | CPUI_INDIRECT) && !(reader.code() == CPUI_PIECE && reader.get_in(0) == Some(out))
            })
        });
        let entry = data.get_arch().x86_32_slots && is_garbage(data, high, &mut Vec::new()) && (works || from_entry_eax(data, high) || !is_returned(data, out));
        if !entry && !is_leftover(data, high) {
            return clear_entry_paths(data, high);
        }
        let size = data.vbank().get(high).map_or(1, |v| v.get_size());
        let zero = data.new_constant(size, 0);
        i32::from(data.op_set_input(op, zero, 0).is_ok())
    }
}
