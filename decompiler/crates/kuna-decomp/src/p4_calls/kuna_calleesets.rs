//! (kuna) A call result the callee states with an explicit flag write
//! (`calleesets="true"` on a `callsite` output `<pentry>`).
//!
//! Hand-written x86 returns a status in the carry: `stc; ret` or `clc; ret`,
//! and the caller branches on it with `jc`/`jnc` right after the call. No
//! compiled convention does, so the entry holds a call's result only where a
//! bounded decode of the callee proves that every path to a return sets the
//! register with an instruction that does nothing else (`stc`, `clc`), or
//! returns straight after a direct call to a function that does.

use std::collections::{BTreeSet, HashSet};

use kuna_base::address::Address;
use kuna_base::error::{KunaError, KunaResult};
use kuna_base::space::spacetype;
use kuna_base::types::{int4, uintb};
use kuna_base::xml::Element;
use kuna_num::opcodes::OpCode;
use kuna_num::pcoderaw::VarnodeData;

use super::fspec::param_entry_flags::CALLEE_SETS;
use crate::architecture::Architecture;
use crate::funcdata::Funcdata;

/// Instructions one probe decodes before it gives up.
const MAX_INSTRUCTIONS: usize = 1024;
/// How deep a return through a call is followed.
const MAX_DEPTH: u32 = 4;

pub(crate) fn decode(entry: &Element) -> KunaResult<u32> {
    for i in 0..entry.get_num_attributes() {
        match (entry.get_attribute_name(i), entry.get_attribute_value_at(i)) {
            ("calleesets", b"true") => return Ok(CALLEE_SETS),
            ("calleesets", b"false") => return Ok(0),
            ("calleesets", _) => return Err(KunaError::lowlevel("invalid calleesets attribute on pentry")),
            _ => {}
        }
    }
    Ok(0)
}

/// The `calleesets` output entries of `model`, as register storage.
pub(crate) fn gated_entries(model: &crate::fspec::ProtoModel) -> Vec<(Address, int4)> {
    model
        .output_list()
        .into_iter()
        .flat_map(|output| output.get_entry())
        .filter(|e| e.is_callee_sets())
        .map(|e| (Address::new(std::rc::Rc::clone(e.get_space()), e.get_base()), e.get_size()))
        .collect()
}

fn gated(proto: &crate::fspec::FuncProto) -> Vec<(Address, int4)> {
    if proto.has_model() { gated_entries(proto.model()) } else { Vec::new() }
}

/// May the function return `[addr, addr+size)` itself: is it a `calleesets`
/// entry its own body is proven to set before each return?
pub fn own_result(data: &Funcdata, addr: &Address, size: int4) -> bool {
    is_gated(data.get_func_proto(), addr, size) && proven(data, data.get_address(), addr, size)
}

/// Is `[addr, addr+size)` exactly a `calleesets` entry of the call's model?
pub fn is_gated(proto: &crate::fspec::FuncProto, addr: &Address, size: int4) -> bool {
    gated(proto).iter().any(|(a, s)| a == addr && *s == size)
}

/// Does the callee at `entry` set `[addr, addr+size)` before each return?
pub fn proven(data: &Funcdata, entry: &Address, addr: &Address, size: int4) -> bool {
    let (Some(sp), Some(reg)) = (entry.get_space(), addr.get_space()) else { return false };
    data.kuna_callee_sets().contains(&(sp.get_index(), entry.get_offset(), reg.get_index(), addr.get_offset(), size))
}

/// Take the probe for each direct call whose model has a `calleesets` entry,
/// while the translator is reachable.
pub fn seed(arch: &mut Architecture, data: &mut Funcdata) {
    let mut found = BTreeSet::new();
    for i in 0..data.num_calls() {
        let fc = data.get_call_specs(i);
        let entry = fc.get_entry_address().clone();
        if entry.is_invalid() {
            continue;
        }
        // A call spec takes its model later, from the defaults.
        let entries = if fc.proto().has_model() {
            gated(fc.proto())
        } else {
            arch.default_fp().map(|m| gated_entries(m)).unwrap_or_default()
        };
        for (addr, size) in entries {
            let (Some(sp), Some(reg)) = (entry.get_space(), addr.get_space()) else { continue };
            if sets_before_return(arch, &entry, &addr, size, 0) {
                found.insert((sp.get_index(), entry.get_offset(), reg.get_index(), addr.get_offset(), size));
            }
        }
    }
    // The function's own result, under the model its callers' calls take.
    let own = data.get_address().clone();
    if !own.is_invalid() {
        let entries = arch.default_fp().map(|m| gated_entries(m)).unwrap_or_default();
        for (addr, size) in entries {
            let (Some(sp), Some(reg)) = (own.get_space(), addr.get_space()) else { continue };
            if sets_before_return(arch, &own, &addr, size, 0) {
                found.insert((sp.get_index(), own.get_offset(), reg.get_index(), addr.get_offset(), size));
            }
        }
    }
    data.kuna_set_callee_sets(found);
}

type Key = (int4, uintb, int4, uintb, int4);

fn sets_before_return(arch: &mut Architecture, entry: &Address, addr: &Address, size: int4, depth: u32) -> bool {
    let (Some(sp), Some(reg)) = (entry.get_space(), addr.get_space()) else { return false };
    let key: Key = (sp.get_index(), entry.get_offset(), reg.get_index(), addr.get_offset(), size);
    if let Some(&known) = arch.kuna_callee_sets_cache.get(&key) {
        return known;
    }
    if depth > MAX_DEPTH || arch.kuna_is_import_slot(entry) {
        return false;
    }
    // A cycle reads as unproven.
    arch.kuna_callee_sets_cache.insert(key, false);
    let verdict = match walk(arch, entry, addr, size) {
        Some(Walk { through, used, explicit }) => {
            (explicit || !used.is_empty())
                && used.iter().all(|&i| sets_before_return(arch, &through[i], addr, size, depth + 1))
        }
        None => false,
    };
    arch.kuna_callee_sets_cache.insert(key, verdict);
    verdict
}

#[derive(Default)]
struct Emit {
    ops: Vec<(OpCode, Option<VarnodeData>, Vec<VarnodeData>)>,
}

impl kuna_sleigh::translate::PcodeEmit for Emit {
    fn dump(&mut self, _addr: &Address, opc: OpCode, outvar: Option<&VarnodeData>, vars: &[VarnodeData]) {
        self.ops.push((opc, outvar.cloned(), vars.to_vec()));
    }
}

/// What the register holds on a path.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Held {
    /// Set by an instruction that only sets it.
    Explicit,
    /// What the direct call at this index of [`Walk::through`] left.
    Call(usize),
    Other,
}

struct Walk {
    /// The direct calls the walk passed.
    through: Vec<Address>,
    /// The indices into [`Self::through`] of the calls a return follows.
    used: BTreeSet<usize>,
    /// Did some return follow an explicit write?
    explicit: bool,
}

/// Every path from `entry` to a return, or `None` when one returns with
/// anything else in the register or the walk cannot follow it.
fn walk(arch: &Architecture, entry: &Address, addr: &Address, size: int4) -> Option<Walk> {
    let tr = arch.translate();
    let mut out = Walk { through: Vec::new(), used: BTreeSet::new(), explicit: false };
    let mut todo = vec![(entry.clone(), Held::Other)];
    let mut seen: HashSet<(uintb, Held)> = HashSet::new();
    let mut budget = MAX_INSTRUCTIONS;
    let lo = addr.get_offset();
    let hi = lo + size as uintb;
    let overlaps = |v: &VarnodeData| {
        v.space.as_ref().zip(addr.get_space()).is_some_and(|(a, b)| a.get_index() == b.get_index())
            && v.offset < hi
            && lo < v.offset + uintb::from(v.size)
    };
    while let Some((at, mut held)) = todo.pop() {
        if !seen.insert((at.get_offset(), held)) {
            continue;
        }
        budget = budget.checked_sub(1)?;
        let mut emit = Emit::default();
        let len = match tr.one_instruction(&mut emit, &at) {
            Ok(n) if n > 0 => n,
            _ => return None,
        };
        let only = emit.ops.len() == 1;
        let mut falls = true;
        for (opc, outv, ins) in &emit.ops {
            if outv.as_ref().is_some_and(&overlaps) {
                let constant = ins.first().and_then(|v| v.space.as_ref()).is_some_and(|s| s.get_type() == spacetype::IPTR_CONSTANT);
                let exact = outv.as_ref().is_some_and(|v| v.offset == lo && v.size as int4 == size);
                held = if only && *opc == OpCode::CPUI_COPY && constant && exact { Held::Explicit } else { Held::Other };
            }
            let target = || {
                ins.first()
                    .filter(|v| v.space.as_ref().is_some_and(|s| s.get_type() == spacetype::IPTR_PROCESSOR))
                    .map(|v| Address::new(v.space.clone().unwrap(), v.offset))
            };
            match opc {
                OpCode::CPUI_RETURN => {
                    match held {
                        Held::Explicit => out.explicit = true,
                        Held::Call(i) => {
                            out.used.insert(i);
                        }
                        Held::Other => return None,
                    }
                    falls = false;
                    break;
                }
                OpCode::CPUI_CALL => {
                    let t = target()?;
                    held = Held::Call(out.through.len());
                    out.through.push(t);
                }
                OpCode::CPUI_BRANCH => {
                    // A branch inside the instruction ends the walk.
                    let t = target()?;
                    todo.push((t, held));
                    falls = false;
                    break;
                }
                OpCode::CPUI_CBRANCH => {
                    let t = target()?;
                    todo.push((t, held));
                }
                OpCode::CPUI_BRANCHIND => {
                    // A jump whose destinations are stated, or read off a
                    // relocated table, continues at each of them.
                    let stated = arch.stated_jump_targets.get(&at).or_else(|| arch.kuna_reloc_jump_labels.get(&at))?;
                    todo.extend(stated.targets.iter().map(|t| (t.clone(), held)));
                    falls = false;
                    break;
                }
                OpCode::CPUI_CALLIND | OpCode::CPUI_CALLOTHER => return None,
                _ => {}
            }
        }
        if falls {
            todo.push((&at + len as i64, held));
        }
    }
    Some(out)
}
