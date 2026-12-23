//! (kuna) A register that holds a constant and is computed with behind a call was kept by
//! the call.
//!
//! ```text
//!   lea r8, table ; call g ; .. ; movslq (%r8,%rax,4),%rax ; add %r8,%rax ; jmp *%rax
//! ```
//!
//! gcc keeps a value in a register that a call may change when it knows that the callee
//! leaves it alone. The effect of the call hid the constant, no table was found at the
//! jump, and every case of the switch was lost. Nothing writes the register between the
//! call and the operation, which would compute with garbage had the call changed it.
//!
//! Only the operand is replaced. A call behind the first one still sees the effect, so the
//! constant becomes no argument of it.

use kuna_base::space::spacetype;
use kuna_num::opcodes::OpCode::{self, *};

use crate::action::{ActionGroupList, Rule};
use crate::context::{OpId, VarnodeId};
use crate::funcdata::Funcdata;

/// Values followed from an operand.
const MAX_VALUES: usize = 32;

pub struct RuleKeptConst {
    group: String,
}

impl RuleKeptConst {
    pub fn new(group: impl Into<String>) -> Self {
        Self { group: group.into() }
    }
}

/// The constant the register `vn` was loaded with on every path, where at least one call
/// lies between.
fn kept(data: &Funcdata, vn: VarnodeId) -> Option<u64> {
    let first = data.vbank().get(vn)?;
    if first.get_space().get_type() != spacetype::IPTR_PROCESSOR || first.is_addr_tied() || first.is_persist() {
        return None;
    }
    let (mut work, mut seen) = (vec![vn], Vec::new());
    let (mut value, mut call) = (None, false);
    while let Some(vn) = work.pop() {
        if seen.contains(&vn) {
            continue;
        }
        seen.push(vn);
        let v = data.vbank().get(vn)?;
        if v.is_constant() {
            if value.is_some_and(|value| value != v.get_offset()) {
                return None;
            }
            value = Some(v.get_offset());
            continue;
        }
        if seen.len() > MAX_VALUES || v.get_addr() != first.get_addr() || v.get_size() != first.get_size() {
            return None;
        }
        let op = data.obank().get(v.get_def()?)?;
        match op.code() {
            CPUI_COPY => work.extend(op.get_in(0)),
            CPUI_MULTIEQUAL => work.extend((0..op.num_input()).filter_map(|slot| op.get_in(slot))),
            CPUI_INDIRECT if !op.is_indirect_creation() => {
                call = true;
                work.extend(op.get_in(0));
            }
            _ => return None,
        }
    }
    value.filter(|_| call)
}

impl Rule for RuleKeptConst {
    fn get_op_list(&self) -> Vec<OpCode> {
        vec![CPUI_INT_ADD, CPUI_LOAD]
    }

    fn clone_rule(&self, groups: &ActionGroupList) -> Option<Box<dyn Rule>> {
        groups.contains(&self.group).then(|| Box::new(Self::new(self.group.clone())) as Box<dyn Rule>)
    }

    fn apply_op(&mut self, op: OpId, data: &mut Funcdata) -> i32 {
        let Some(slots) = data.obank().get(op).map(|op| op.num_input()) else { return 0 };
        for slot in 0..slots {
            let Some(vn) = data.obank().get(op).and_then(|op| op.get_in(slot)) else { continue };
            let Some(value) = data.vbank().get(vn).filter(|v| v.is_written()).and_then(|_| kept(data, vn)) else { continue };
            let size = data.vbank().get(vn).map_or(1, |v| v.get_size());
            let constant = data.new_constant(size, value);
            return i32::from(data.op_set_input(op, constant, slot).is_ok());
        }
        0
    }
}
