//! (kuna) Label a table by the variable its jump still computes the address from.
//!
//! A re-recovered model labels a table through the guards in front of the jump. In a loop
//! whose cases go straight back to the jump, or in an unrolled one, no single guard is
//! left, and the switch was printed on its address: `switch (dat_402830[v1] + 0x402830)`
//! with `case 0x401920:`. The flow has settled the rows, and the address depends on one
//! variable through additions, extensions and the table's load. Where exactly one run of
//! consecutive values of that variable gives the rows in order, those values are the
//! labels.

use std::rc::Rc;

use kuna_base::address::{calc_mask, sign_extend_sized, Address};
use kuna_base::error::KunaResult;
use kuna_base::space::AddrSpace;
use kuna_base::types::{int4, uint4, uintb};
use kuna_num::opcodes::OpCode::*;

use crate::context::{OpId, VarnodeId};
use crate::funcdata::Funcdata;
use crate::jumptable::{JumpModel, JumpTable, LoadTable};

/// Operations between the variable and the address.
const MAX_STEPS: usize = 16;
/// The first value of the run is looked for up to here on either side of zero.
const MAX_START: i64 = 1024;

#[derive(Clone)]
pub struct JumpModelRows {
    selector: VarnodeId,
    labels: Vec<uintb>,
}

/// The labels of `rows`, the table of the jump `indop`.
pub(crate) fn label_rows(fd: &Funcdata, indop: OpId, rows: &[Address]) -> Option<JumpModelRows> {
    let target = fd.obank().get(indop)?.get_in(0)?;
    let (selector, steps) = address_steps(fd, target)?;
    let distinct = rows.iter().collect::<std::collections::BTreeSet<_>>().len();
    if distinct < 2 {
        return None;
    }
    let mask = calc_mask(fd.vbank().get(selector)?.get_size());
    let space = Rc::clone(rows[0].get_space()?);
    let align = fd.get_arch().funcptr_align;
    let row = |value: uintb| {
        let address = AddrSpace::address_to_byte(compute(fd, &steps, value & mask)?, space.get_word_size());
        Some(Address::new(Rc::clone(&space), address >> align << align))
    };
    let mut starts = (-MAX_START..=MAX_START).filter(|&start| {
        rows.iter().enumerate().all(|(at, address)| row((start + at as i64) as uintb).as_ref() == Some(address))
    });
    let start = starts.next().filter(|_| starts.next().is_none())?;
    let labels = (0..rows.len()).map(|at| (start + at as i64) as uintb & mask).collect();
    Some(JumpModelRows { selector, labels })
}

/// The value of `vn` where it is a constant, or an address spelled with one.
fn fixed(fd: &Funcdata, vn: VarnodeId, depth: u32) -> Option<uintb> {
    let v = fd.vbank().get(vn)?;
    if v.is_constant() {
        return Some(v.get_offset());
    }
    let op = fd.obank().get(v.get_def()?)?;
    let input = |slot| fixed(fd, op.get_in(slot)?, depth + 1);
    match op.code() {
        _ if depth > 3 => None,
        CPUI_COPY | CPUI_CAST => input(0),
        CPUI_PTRSUB | CPUI_INT_ADD => Some(input(0)?.wrapping_add(input(1)?) & calc_mask(v.get_size())),
        _ => None,
    }
}

/// The one variable that `target` is computed from, and the operations from it to `target`.
fn address_steps(fd: &Funcdata, target: VarnodeId) -> Option<(VarnodeId, Vec<OpId>)> {
    let (mut at, mut steps, mut loads) = (target, Vec::new(), 0);
    while let Some(id) = fd.vbank().get(at)?.get_def() {
        let op = fd.obank().get(id)?;
        let constant = |slot| op.get_in(slot).is_some_and(|vn| fixed(fd, vn, 0).is_some());
        let next = match op.code() {
            CPUI_COPY | CPUI_CAST | CPUI_INT_ZEXT | CPUI_INT_SEXT => op.get_in(0),
            CPUI_INT_ADD | CPUI_INT_MULT if constant(1) => op.get_in(0),
            CPUI_INT_ADD | CPUI_INT_MULT | CPUI_PTRSUB if constant(0) => op.get_in(1),
            CPUI_INT_SUB | CPUI_INT_LEFT | CPUI_PTRSUB | CPUI_SUBPIECE if constant(1) => op.get_in(0),
            CPUI_PTRADD if constant(0) && constant(2) => op.get_in(1),
            CPUI_PTRADD if constant(1) && constant(2) => op.get_in(0),
            CPUI_LOAD => {
                loads += 1;
                op.get_in(1)
            }
            _ => break,
        };
        steps.push(id);
        if steps.len() > MAX_STEPS {
            return None;
        }
        at = next?;
    }
    steps.reverse();
    (loads == 1 && fixed(fd, at, 0).is_none()).then_some((at, steps))
}

/// Is `vn` read from a table at the index that a switch of the function selects on, the entry
/// its jump used before the switch was put on the index?
pub(crate) fn is_table_entry(fd: &Funcdata, vn: VarnodeId) -> bool {
    let peel = |mut vn: VarnodeId| {
        while let Some(op) = fd.vbank().get(vn).and_then(|v| v.get_def()).and_then(|def| fd.obank().get(def)) {
            match (op.code(), op.get_in(0)) {
                (CPUI_COPY | CPUI_CAST | CPUI_INT_ZEXT, Some(input)) => vn = input,
                _ => break,
            }
        }
        vn
    };
    let Some((index, _)) = address_steps(fd, vn) else { return false };
    (0..fd.num_jump_tables()).filter_map(|table| fd.obank().get(fd.get_jump_table(table).get_indirect_op()?)).any(|jump| {
        !jump.is_dead() && jump.get_in(0).is_some_and(|selector| peel(selector) == index)
    })
}

fn compute(fd: &Funcdata, steps: &[OpId], mut value: uintb) -> Option<uintb> {
    for &id in steps {
        let op = fd.obank().get(id)?;
        let size = fd.vbank().get(op.get_out()?)?.get_size();
        let input = |slot: int4| op.get_in(slot).and_then(|vn| fd.vbank().get(vn));
        let constant = |slot: int4| fixed(fd, op.get_in(slot)?, 0);
        let other = || constant(1).or_else(|| constant(0));
        value = match op.code() {
            CPUI_COPY | CPUI_CAST | CPUI_INT_ZEXT => value,
            CPUI_INT_SEXT => sign_extend_sized(value, input(0)?.get_size(), size),
            CPUI_INT_ADD | CPUI_PTRSUB => value.wrapping_add(other()?),
            CPUI_INT_MULT => value.wrapping_mul(other()?),
            CPUI_INT_SUB => value.wrapping_sub(constant(1)?),
            CPUI_INT_LEFT => value.checked_shl(constant(1)?.try_into().ok()?).unwrap_or(0),
            CPUI_SUBPIECE => value.checked_shr(8 * u32::try_from(constant(1)?).ok()?).unwrap_or(0),
            CPUI_PTRADD => match constant(0) {
                Some(base) => base.wrapping_add(value.wrapping_mul(constant(2)?)),
                None => value.wrapping_add(constant(1)?.wrapping_mul(constant(2)?)),
            },
            CPUI_LOAD => {
                let space = Rc::clone(fd.get_arch().manage().get_space(constant(0)? as int4)?);
                let offset = AddrSpace::address_to_byte(value, space.get_word_size());
                fd.get_arch().get_load_image_value(&Address::new(space, offset), size).ok()?
            }
            _ => return None,
        } & calc_mask(size);
    }
    Some(value)
}

impl JumpModel for JumpModelRows {
    fn is_override(&self) -> bool {
        false
    }

    fn get_table_size(&self) -> int4 {
        self.labels.len() as int4
    }

    fn recover_model(&mut self, _: &mut Funcdata, _: OpId, _: uint4, _: uint4) -> KunaResult<bool> {
        Ok(false)
    }

    fn build_addresses(&self, _: &Funcdata, _: OpId, _: &mut Vec<Address>, _: Option<&mut Vec<LoadTable>>, _: Option<&mut Vec<int4>>) -> KunaResult<()> {
        Ok(())
    }

    fn find_unnormalized(&mut self, _: &mut Funcdata, _: uint4, _: uint4, _: uint4) -> KunaResult<()> {
        Ok(())
    }

    fn build_labels(&self, _: &mut Funcdata, _: &mut [Address], label: &mut Vec<uintb>, _: &dyn JumpModel) -> KunaResult<()> {
        label.extend(&self.labels);
        Ok(())
    }

    fn fold_in_normalization(&mut self, fd: &mut Funcdata, indop: OpId) -> KunaResult<Option<VarnodeId>> {
        fd.op_set_input(indop, self.selector, 0)?;
        Ok(Some(self.selector))
    }

    fn fold_in_guards(&mut self, _: &mut Funcdata, _: &mut JumpTable) -> KunaResult<bool> {
        Ok(false)
    }

    fn sanity_check(&mut self, _: &mut Funcdata, _: OpId, _: &mut Vec<Address>, _: &mut Vec<LoadTable>, _: Option<&Vec<int4>>) -> KunaResult<bool> {
        Ok(true)
    }

    fn clone_box(&self) -> Box<dyn JumpModel> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
