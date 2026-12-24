//! (kuna) Name the address space of a memory access on a target
//! with several: an 8051 reads code memory (MOVC) and external RAM (MOVX)
//! through the same DPTR, so `*p` alone does not say which. A LOAD or STORE
//! prints `*(xdata char *)p`, and a global in code or external memory is
//! named `code_<addr>` or `xdata_<addr>`; internal RAM stays `dat_<addr>`.
//! A project header declares those globals too ([`global_objects`]).

use std::collections::BTreeSet;

use kuna_base::address::Address;
use kuna_base::space::{spacetype, AddrSpace};
use kuna_num::opcodes::OpCode;

use crate::architecture::Architecture;
use crate::context::OpId;
use crate::decompile_drive::GlobalInfo;
use crate::funcdata::Funcdata;

/// On for the 8051 family only.
pub fn enabled(arch: &Architecture) -> bool {
    ["8051:", "80251:", "80390:"].iter().any(|p| arch.archid.starts_with(p))
}

/// The C51 keyword for a space; other spaces print their own name.
pub fn keyword(space: &AddrSpace) -> String {
    match space.get_name() {
        "CODE" => "code".into(),
        "EXTMEM" => "xdata".into(),
        "INTMEM" => "idata".into(),
        "SFR" => "sfr".into(),
        "BITS" => "bit".into(),
        other => other.to_ascii_lowercase(),
    }
}

/// The keyword to print in front of a LOAD's or STORE's pointer type.
pub fn access_keyword(fd: &Funcdata, arch: &Architecture, op: OpId) -> Option<String> {
    if !enabled(arch) {
        return None;
    }
    let o = fd.obank().get(op)?;
    if !matches!(o.code(), OpCode::CPUI_LOAD | OpCode::CPUI_STORE) {
        return None;
    }
    let idx = fd.vbank().get(o.get_in(0)?)?.get_offset() as i32;
    Some(keyword(arch.manage().get_space(idx)?))
}

/// The prefix replacing `dat` for a global in code or external memory.
pub fn global_prefix(arch: &Architecture, space: &AddrSpace) -> Option<&'static str> {
    enabled(arch).then(|| prefix(space)).flatten()
}

pub fn prefix(space: &AddrSpace) -> Option<&'static str> {
    match space.get_name() {
        "CODE" => Some("code"),
        "EXTMEM" => Some("xdata"),
        _ => None,
    }
}

/// The unnamed globals that `code`, the C just printed for `fd`, names and
/// `known` lacks: [`crate::kuna_globalref`] covers the default data space only,
/// and that one only where the image reports data sections.
/// `GlobalInfo::address` only orders and separates globals, so it holds the
/// space above the offset: one offset is a different object in each space.
pub fn global_objects(fd: &Funcdata, arch: &Architecture, code: &str, known: &[GlobalInfo]) -> Vec<GlobalInfo> {
    let mut out: Vec<GlobalInfo> = Vec::new();
    if !enabled(arch) {
        return out;
    }
    let printed: BTreeSet<&str> =
        code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|word| word.contains('_')).collect();
    let rt = crate::printc::RealTypeCtx::from_arch(arch, arch.print().out_lang());
    for vn in fd.vbank().iter_loc() {
        let Some(v) = fd.vbank().get(vn).filter(|v| !v.is_annotation()) else { continue };
        let Some(space) = v.get_addr().get_space().filter(|s| s.get_type() == spacetype::IPTR_PROCESSOR) else { continue };
        if space.get_name() == "register" {
            continue;
        }
        let name = crate::printc::space_global_name(arch, space, v.get_offset());
        if !printed.contains(name.as_str())
            || known.iter().any(|g| g.name == name)
            || fd.get_arch().query_container_global(v.get_addr(), v.get_size(), &Address::new_invalid()).is_some()
        {
            continue;
        }
        let ty = v.get_type();
        use crate::dtype::type_metatype::{TYPE_STRUCT, TYPE_UNION};
        let object = GlobalInfo {
            address: ((space.get_index() as u64 + 1) << 48) | v.get_offset(),
            declaration: crate::printc::declaration_text(ty, &name, rt.clone()),
            name,
            size: i64::from(ty.get_size()),
            unknown: false,
            direct: true,
            aggregate: matches!(ty.get_metatype(), TYPE_STRUCT | TYPE_UNION),
            elem: false,
            integer: crate::kuna_namedglobals::is_integer(ty),
            read_as: Vec::new(),
        };
        if !out.contains(&object) {
            out.push(object);
        }
    }
    out
}

/// The unnamed volatile locations that `code`, the C just printed for `fd`, names and
/// `known` lacks. A read or a write of one is a user op that names the address, so no
/// Varnode carries it and the other collectors do not see it.
pub fn volatile_objects(fd: &Funcdata, arch: &Architecture, code: &str, known: &[GlobalInfo]) -> Vec<GlobalInfo> {
    use crate::userop::{BUILTIN_VOLATILE_READ, BUILTIN_VOLATILE_WRITE};
    let mut out: Vec<GlobalInfo> = Vec::new();
    let printed: BTreeSet<&str> =
        code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|word| word.contains('_')).collect();
    let rt = crate::printc::RealTypeCtx::from_arch(arch, arch.print().out_lang());
    let default = arch.manage().get_default_data_space().map(|space| space.get_index());
    for id in fd.obank().iter_code(OpCode::CPUI_CALLOTHER) {
        let Some(op) = fd.obank().get(id) else { continue };
        let kind = op.get_in(0).and_then(|vn| fd.vbank().get(vn)).map(|vn| vn.get_offset());
        let value = if kind == Some(u64::from(BUILTIN_VOLATILE_READ)) {
            op.get_out()
        } else if kind == Some(u64::from(BUILTIN_VOLATILE_WRITE)) {
            op.get_in(2)
        } else {
            continue;
        };
        let (Some(value), Some(place)) =
            (value.and_then(|vn| fd.vbank().get(vn)), op.get_in(1).and_then(|vn| fd.vbank().get(vn)))
        else {
            continue;
        };
        let Some(space) = place.get_addr().get_space() else { continue };
        let name = crate::printc::space_global_name(arch, space, place.get_offset());
        if !printed.contains(name.as_str())
            || known.iter().any(|g| g.name == name)
            || fd.get_arch().query_container_global(place.get_addr(), 1, &Address::new_invalid()).is_some()
        {
            continue;
        }
        let ty = value.get_type();
        let high = if Some(space.get_index()) == default { 0 } else { (space.get_index() as u64 + 1) << 48 };
        let object = GlobalInfo {
            address: high | place.get_offset(),
            declaration: format!("volatile {}", crate::printc::declaration_text(ty, &name, rt.clone())),
            name,
            size: i64::from(ty.get_size()),
            unknown: false,
            direct: true,
            aggregate: false,
            elem: false,
            integer: crate::kuna_namedglobals::is_integer(ty),
            read_as: Vec::new(),
        };
        // One declaration for a location read at one type and written at another.
        if !out.iter().any(|seen| seen.name == object.name && seen.size == object.size) {
            out.push(object);
        }
    }
    out
}
