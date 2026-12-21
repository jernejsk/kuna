//! (kuna) Name the address space of a memory access on a target
//! with several: an 8051 reads code memory (MOVC) and external RAM (MOVX)
//! through the same DPTR, so `*p` alone does not say which. A LOAD or STORE
//! prints `*(xdata char *)p`, and a global in code or external memory is
//! named `code_<addr>` or `xdata_<addr>`; internal RAM stays `dat_<addr>`.

use kuna_base::space::AddrSpace;
use kuna_num::opcodes::OpCode;

use crate::architecture::Architecture;
use crate::context::OpId;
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
