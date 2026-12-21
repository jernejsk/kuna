//! (kuna) An output `<pentry callsite="true">` is a result only of a call.
//!
//! Keil C51's common-code helpers leave more than one register for the code
//! that called them: R7 and ACC, or a flag in PSW's carry. A function's own
//! return cannot tell those apart from registers it merely used, so such an
//! entry never holds a function's own result and no declared type is assigned
//! to it. A call site whose code reads the registers after the call picks the
//! entry, as any other output, when it covers more of what the caller reads.

use super::fspec::param_entry_flags::CALL_SITE;
use kuna_base::address::Address;
use kuna_base::error::{KunaError, KunaResult};
use kuna_base::types::int4;
use kuna_base::xml::Element;

pub(crate) fn decode(entry: &Element) -> KunaResult<u32> {
    for i in 0..entry.get_num_attributes() {
        match (entry.get_attribute_name(i), entry.get_attribute_value_at(i)) {
            ("callsite", b"true") => return Ok(CALL_SITE),
            ("callsite", b"false") => return Ok(0),
            ("callsite", _) => return Err(KunaError::lowlevel("invalid callsite attribute on pentry")),
            _ => {}
        }
    }
    Ok(0)
}

/// May `[addr, addr+size)` hold the function's own result: does an entry that
/// is not call-site-only contain it or lie inside it? Without this a register
/// only a call-site entry names (PSW) becomes a return trial, which the
/// fill-in then cannot place and a forced return drops the whole result for.
pub fn own_output(proto: &crate::fspec::FuncProto, addr: &Address, size: int4) -> bool {
    if proto.is_output_locked() || !proto.has_model() {
        return true;
    }
    proto.model().output().get_entry().iter().any(|e| {
        !e.is_call_site() && (e.justified_contain(addr, size) >= 0 || e.contained_by(addr, size))
    })
}

/// Is the call output `vn` read only by RETURNs, directly or through COPY,
/// MULTIEQUAL and INDIRECT? Such a register is the function's own result at
/// most, which never takes a `callsite` entry, so a join for it would only
/// split the result the function passes on.
pub fn returned_only(data: &crate::funcdata::Funcdata, vn: crate::context::VarnodeId) -> bool {
    use kuna_num::opcodes::OpCode;
    let mut work = vec![vn];
    let mut seen = std::collections::BTreeSet::new();
    let mut any = false;
    while let Some(v) = work.pop() {
        if !seen.insert(v) || seen.len() > 64 {
            return false;
        }
        let Some(var) = data.vbank().get(v) else { return false };
        for op in var.descend_iter() {
            let Some(o) = data.obank().get(op) else { return false };
            match o.code() {
                OpCode::CPUI_RETURN => any = true,
                OpCode::CPUI_COPY | OpCode::CPUI_MULTIEQUAL | OpCode::CPUI_INDIRECT => match o.get_out() {
                    Some(out) => work.push(out),
                    None => return false,
                },
                _ => return false,
            }
        }
    }
    any
}

/// Is `vn`, the output of `call`, held in a `callsite` entry? Such a result
/// is no return value the callee's prototype states, so it is not folded
/// into its use: its variable's storage comment (`// psw`, `// acc:r7`)
/// says what the call left.
pub fn is_call_site_result(data: &crate::funcdata::Funcdata, call: crate::context::OpId, vn: crate::context::VarnodeId) -> bool {
    let (Some(idx), Some(v)) = (data.get_call_specs_index(call), data.vbank().get(vn)) else { return false };
    let proto = data.get_call_specs(idx).proto();
    proto.has_model()
        && proto.model().output().get_entry().iter().any(|e| e.is_call_site() && e.get_size() == v.get_size() && e.justified_contain(v.get_addr(), v.get_size()) == 0)
}

/// The storage a caller's read of the call result `[addr, addr+size)` claims
/// as the callee's own return. A `callsite` entry is no own result, so a read
/// of one claims its least significant piece an own entry holds (ACC of
/// PSW:ACC, R7 of ACC:R7), or nothing (PSW). Other storage claims itself.
pub fn own_claim(
    data: &crate::funcdata::Funcdata,
    proto: &crate::fspec::FuncProto,
    addr: Address,
    size: int4,
) -> Option<(Address, int4)> {
    // `justified_contain` matches a join entry's pieces, not the join address.
    let names = |e: &crate::fspec::ParamEntry| {
        e.justified_contain(&addr, size) == 0
            || addr.get_space().is_some_and(|s| s.get_index() == e.get_space().get_index() && addr.get_offset() == e.get_base())
    };
    let callsite = proto.has_model()
        && proto.model().output().get_entry().iter().any(|e| e.is_call_site() && e.get_size() == size && names(e));
    if !callsite {
        return Some((addr, size));
    }
    let pieces: Vec<(Address, int4)> = match addr.get_space().map(|s| s.get_type()) {
        Some(kuna_base::space::spacetype::IPTR_JOIN) => {
            let rec = data.get_arch().manage().find_join(addr.get_offset()).ok()?;
            (0..rec.num_pieces())
                .filter_map(|i| {
                    let p = rec.get_piece(i);
                    p.space.clone().map(|s| (Address::new(s, p.offset), p.size as int4))
                })
                .collect()
        }
        _ => vec![(addr, size)],
    };
    pieces.into_iter().rev().find(|(a, s)| {
        proto.model().output().get_entry().iter().any(|e| !e.is_call_site() && e.get_size() == *s && e.justified_contain(a, *s) == 0)
    })
}
