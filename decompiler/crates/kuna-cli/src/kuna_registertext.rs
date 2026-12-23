//! A plain list of register blocks, for a device that has no SVD.
//!
//! ```text
//! # name, address and size of a block, then the registers it is known to hold
//! PHY 0x40020000+0x1000
//!     0x190 PGCR0
//!     0x194 LANE[4] 8
//! ```

use kuna_console::assertions::{Body, Directive};

/// Is `text` such a list and no XML?
pub(crate) fn is_list(text: &str) -> bool {
    !text.trim_start_matches('\u{feff}').trim_start().starts_with('<')
}

pub(crate) fn directives(text: &str, path: &str) -> Result<Vec<Directive>, String> {
    let mut out = Vec::new();
    let mut block: Option<(String, u64, u64)> = None;
    let mut names = std::collections::BTreeSet::new();
    let mut add = |raw: String, body| out.push(Directive { raw: format!("--svd {path}: {raw}"), body });
    for (at, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let bad = |what: &str| format!("line {}: {what}", at + 1);
        let words: Vec<&str> = line.split('#').next().unwrap_or("").split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        if !line.starts_with([' ', '\t']) {
            let form = || bad("a block is <name> <hex address>+<hex size>");
            let [name, range] = words[..] else { return Err(form()) };
            let (addr, size) = range.split_once('+').ok_or_else(form)?;
            let (addr, size) = (hex(addr).ok_or_else(form)?, hex(size).ok_or_else(form)?);
            if !is_identifier(name) || size == 0 || size > i32::MAX as u64 || addr.checked_add(size).is_none() {
                return Err(form());
            }
            if !names.insert(name.to_owned()) {
                return Err(bad(&format!("{name} is named twice")));
            }
            add(format!("volatile {addr:#x}+{size:#x}"), Body::Volatile { addr, size: size as i32 });
            add(format!("block {addr:#x}+{size:#x} {name}"), Body::Block { addr, size: size as i32, name: name.to_owned() });
            block = Some((name.to_owned(), addr, size));
            continue;
        }
        let form = || bad("a register is <hex offset> <name>, then [count] and the width in bits where they apply");
        let (name, base, size) = block.as_ref().ok_or_else(|| bad("a register comes before the first block"))?;
        let (offset, register, bits) = match words[..] {
            [offset, register] => (offset, register, "32"),
            [offset, register, bits] => (offset, register, bits),
            _ => return Err(form()),
        };
        let offset = hex(offset).ok_or_else(form)?;
        let bytes = match bits {
            "8" | "16" | "32" | "64" => bits.parse::<u64>().unwrap_or(32) / 8,
            _ => return Err(form()),
        };
        let (register, count) = match register.split_once('[') {
            Some((register, count)) => {
                (register, count.strip_suffix(']').and_then(|n| n.parse::<u64>().ok()).filter(|&n| n > 0).ok_or_else(form)?)
            }
            None => (register, 1),
        };
        if !is_identifier(&format!("_{register}")) {
            return Err(form());
        }
        let end = count.checked_mul(bytes).and_then(|length| offset.checked_add(length));
        if end.is_none_or(|end| end > *size) {
            return Err(bad(&format!("{register} ends outside {name}")));
        }
        let register = format!("{name}_{register}");
        if !names.insert(register.clone()) {
            return Err(bad(&format!("{register} is named twice")));
        }
        let addr = base + offset;
        let array = if count > 1 { format!("[{count}]") } else { String::new() };
        let decl = format!("volatile uint{bytes} {register}{array}");
        add(format!("data {addr:#x} {decl}"), Body::Data { addr, space: None, decl });
    }
    if out.is_empty() {
        return Err("no register block".into());
    }
    Ok(out)
}

fn hex(text: &str) -> Option<u64> {
    let digits = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")).unwrap_or(text);
    digits.bytes().all(|b| b.is_ascii_hexdigit()).then(|| u64::from_str_radix(digits, 16).ok()).flatten()
}

fn is_identifier(text: &str) -> bool {
    !text.starts_with(|c: char| c.is_ascii_digit()) && !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
