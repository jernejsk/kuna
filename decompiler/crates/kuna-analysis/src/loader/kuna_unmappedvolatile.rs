//! (kuna `unmappedvolatile`) What lies outside a bare-metal image is volatile.
//!
//! Firmware reaches its peripherals at fixed addresses. Read as ordinary memory, the
//! first of two writes to one register is dropped as dead, an unused read of a
//! register disappears, and `*r = c ? v | 1 : v` prints as two writes:
//!
//! ```text
//!   mov r2,#1; str r2,[r3]; mov r2,#2; str r2,[r3]      prints  dat_40021010 = 2;
//! ```
//!
//! and a poll of the register just written folds to the value written, which makes
//! `*r = 0x80000030; while (*r >> 31) {}` an endless loop and drops what follows it.
//!
//! A raw image names no address space beside its own bytes, so nothing tells a
//! device from RAM out there, and an access kept too many is still the program's.
//! An ELF that no dynamic linker loads ([`is_freestanding`]) is the same: an address
//! in none of its sections is a number the source wrote, since a variable of another
//! object is a relocation. What an object file leaves undefined has an address too, one
//! the loader made up behind the sections ([`SYNTHETIC`]); it is no device.

use std::rc::Rc;

use kuna_base::address::Address;
use kuna_base::address::Range;
use kuna_base::space::AddrSpace;
use kuna_decomp::architecture::Architecture;
use kuna_decomp::varnode::varnode_flags;

/// How far behind the last section or data symbol of an object file its synthetic
/// extern, COMMON and import addresses are taken to reach.
const SYNTHETIC: u64 = 0x10_0000;

/// The `mapped` `(vma, size, flags)` ranges of an object file as one, with its `data`
/// symbols `(address, name, size)` and the synthetic addresses behind them.
pub fn object_span(mapped: &[(u64, u64, u32)], data: &[(u64, String, u64)]) -> Vec<(u64, u64, u32)> {
    let ends = mapped.iter().map(|&(vma, size, _)| (vma, size)).chain(data.iter().map(|&(vma, _, size)| (vma, size)));
    let Some(last) = ends.clone().map(|(vma, size)| vma.saturating_add(size)).max() else { return Vec::new() };
    let first = ends.map(|(vma, _)| vma).min().unwrap_or(0);
    vec![(first, last.saturating_add(SYNTHETIC) - first, 0)]
}

/// Whether `bytes` is an ELF object file, or an ELF executable without a dynamic
/// section or an interpreter.
pub fn is_freestanding(bytes: &[u8]) -> bool {
    use object::{Object, ObjectKind};
    let Ok(file) = object::File::parse(bytes) else { return false };
    file.format() == object::BinaryFormat::Elf
        && (file.kind() == ObjectKind::Relocatable
            || file.kind() == ObjectKind::Executable
                && file.section_by_name(".dynamic").is_none()
                && file.section_by_name(".interp").is_none())
}

/// The `[first, last]` ranges below, between and above the `mapped` `(vma, size)`
/// ones, up to `highest`.
fn outside(mapped: &[(u64, u64)], highest: u64) -> Vec<(u64, u64)> {
    let mut mapped: Vec<(u64, u64)> = mapped.iter().copied().filter(|&(_, size)| size != 0).collect();
    mapped.sort_unstable();
    let mut gaps = Vec::new();
    let mut next = Some(0u64);
    for (vma, size) in mapped {
        let Some(first) = next else { break };
        if first < vma {
            gaps.push((first, vma - 1));
        }
        next = vma.checked_add(size).map(|end| end.max(first));
    }
    if let Some(first) = next.filter(|&first| first <= highest) {
        gaps.push((first, highest));
    }
    gaps
}

/// Mark everything in `space` outside the `mapped` `(vma, size, flags)` ranges
/// volatile. Painted before any symbol is mapped, so symbols there take the property.
pub fn paint_volatile(arch: &mut Architecture, space: &Rc<AddrSpace>, mapped: &[(u64, u64, u32)]) {
    let mapped: Vec<(u64, u64)> = mapped.iter().map(|&(vma, size, _)| (vma, size)).collect();
    for (first, last) in outside(&mapped, space.get_highest()) {
        let range = Range::new(Rc::clone(space), first, last);
        let last_open: Address = range.get_last_addr_open(arch.manage());
        arch.symboltab.set_property_range(varnode_flags::volatil, &range.get_first_addr(), &last_open);
    }
}

#[cfg(test)]
mod tests {
    use super::{object_span, outside};

    #[test]
    fn an_object_keeps_the_addresses_behind_its_sections() {
        let data = [(0x9000, "common".to_string(), 0x100)];
        assert_eq!(object_span(&[(0x8000, 0x10, 0), (0x8100, 4, 0)], &data), [(0x8000, 0x10_1100, 0)]);
        assert!(object_span(&[], &[]).is_empty());
    }

    #[test]
    fn the_gaps_are_everything_no_region_covers() {
        assert_eq!(outside(&[(0x100, 0x100)], 0xffff), [(0, 0xff), (0x200, 0xffff)]);
        assert_eq!(outside(&[(0x8000, 0x8000), (0, 0x10)], 0xffff), [(0x10, 0x7fff)]);
        assert_eq!(outside(&[(0, 0x20), (0x10, 0x8), (0x20, 0x10)], 0xff), [(0x30, 0xff)]);
        assert_eq!(outside(&[(u64::MAX - 0xf, 0x10)], u64::MAX), [(0, u64::MAX - 0x10)]);
    }
}
