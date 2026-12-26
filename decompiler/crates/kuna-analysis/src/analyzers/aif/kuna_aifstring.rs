//! (kuna) No AIF gap entry starts inside a string (P1 code/data partition).
//!
//! Firmware linkers place read-only strings between the functions of `.text`.
//! The Listing walk never decodes them, so the gap walk probes them, and text
//! decodes as Thumb: `movs`, `adds` and a register branch are all printable, so a
//! tail of a string matches a common prologue and validates as a routine.
//!
//! An accepted entry is dropped when its byte lies in a run of at least
//! [`MIN_TEXT`] printable bytes that ends at a NUL and starts after one (or at
//! the start of the executable range). Thumb code can be printable too
//! (`movs r0,#0x42; adds r0,#0x41; bx lr` is `B A0pG`), so on ARM32 a run that
//! ends with `bx lr` stays code. Only the entry goes: the gap walk has claimed
//! its body, so no other candidate takes its place.
//!
//! A string at an odd address is a Thumb code pointer to the byte before it,
//! the NUL of the string before. An ARM32 entry on such a NUL is dropped too,
//! and so are those a memory map's words name ([`super::kuna_mapgaps`]).

use std::collections::BTreeSet;
use std::rc::Rc;

use kuna_base::address::Address;
use kuna_base::space::AddrSpace;
use kuna_decomp::architecture::Architecture;

/// The shortest printable run that reads as a string.
const MIN_TEXT: usize = 5;
/// How far a run is followed on either side of an entry.
const MAX_REACH: u64 = 4096;
/// The shortest string no routine runs through: real code holds shorter
/// printable runs between two zero bytes.
const MIN_CROSSED_TEXT: usize = 16;
/// `bx lr`, little-endian Thumb.
const THUMB_RETURN: &[u8] = b"pG";

/// Drop the `entries` inside a string of `exec_ranges`.
pub(crate) fn drop_string_entries(
    entries: &mut Vec<u64>,
    arch: &Architecture,
    code_space: &Rc<AddrSpace>,
    exec_ranges: &[(u64, u64)],
) {
    let arm32 = crate::loadimage_object::is_arm32_language(&arch.archid);
    let read = reader(arch, code_space);
    entries.retain(|&entry| {
        let Some(&range) = exec_ranges.iter().find(|&&(lo, hi)| lo <= entry && entry < hi) else { return true };
        !(in_string(&read, range, entry, arm32)
            || arm32 && read(entry) == Some(0) && in_string(&read, range, entry + 1, true))
    });
}

/// Whether the routine with the instructions at `body` runs through a string of
/// at least [`MIN_CROSSED_TEXT`] bytes. A pointer to a table of bytes at an odd
/// address reads as a Thumb pointer, and small bytes decode as shifts on through
/// the text behind it to some `bx lr`.
pub(crate) fn runs_through_text(
    body: &BTreeSet<u64>,
    arch: &Architecture,
    code_space: &Rc<AddrSpace>,
    exec_ranges: &[(u64, u64)],
) -> bool {
    let arm32 = crate::loadimage_object::is_arm32_language(&arch.archid);
    let read = reader(arch, code_space);
    let mut past = 0;
    for &vma in body {
        let Some(&range) = exec_ranges.iter().find(|&&(lo, hi)| lo <= vma && vma < hi) else { continue };
        if vma < past {
            continue;
        }
        match string_around(&read, range, vma, arm32) {
            Some((start, end)) if (end - start) as usize >= MIN_CROSSED_TEXT => return true,
            Some((_, end)) => past = end,
            None => {}
        }
    }
    false
}

fn reader<'a>(arch: &'a Architecture, code_space: &'a Rc<AddrSpace>) -> impl Fn(u64) -> Option<u8> + 'a {
    move |at| arch.read_loadimage_value(&Address::new(Rc::clone(code_space), at), 1).ok().map(|value| value as u8)
}

/// The length of the string `entry` lies in, 0 where it lies in none.
pub(super) fn string_length(arch: &Architecture, code_space: &Rc<AddrSpace>, range: (u64, u64), entry: u64) -> u64 {
    string_around(reader(arch, code_space), range, entry, false).map_or(0, |(start, end)| end - start)
}

fn in_string(read: impl Fn(u64) -> Option<u8>, range: (u64, u64), entry: u64, arm32: bool) -> bool {
    string_around(read, range, entry, arm32).is_some_and(|(start, end)| (end - start) as usize >= MIN_TEXT)
}

/// The printable run around `entry`, when NULs (or the range's start) bound it.
fn string_around(
    read: impl Fn(u64) -> Option<u8>,
    (lo, hi): (u64, u64),
    entry: u64,
    arm32: bool,
) -> Option<(u64, u64)> {
    let printable = |at: u64| read(at).filter(|&b| (0x20..0x7f).contains(&b) || matches!(b, b'\t' | b'\n' | b'\r'));
    let mut text = Vec::new();
    let mut end = entry;
    while let Some(byte) = printable(end).filter(|_| end < hi && end - entry < MAX_REACH) {
        text.push(byte);
        end += 1;
    }
    if text.is_empty() || end >= hi || read(end) != Some(0) || (arm32 && text.ends_with(THUMB_RETURN)) {
        return None;
    }
    let mut start = entry;
    while start > lo && entry - start < MAX_REACH && printable(start - 1).is_some() {
        start -= 1;
    }
    (start == lo || read(start - 1) == Some(0)).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(bytes: &[u8], entry: u64, arm32: bool) -> bool {
        in_string(|a| bytes.get(a as usize).copied(), (0, bytes.len() as u64), entry, arm32)
    }

    #[test]
    fn only_a_nul_bounded_run_is_a_string() {
        assert!(at(b"\0\0mode B A0(G) on\0", 8, true));
        assert!(at(b"mode B A0\0", 0, true));
        assert!(!at(b"\x01mode B A0\0", 4, true));
        assert!(!at(b"\0mode B A0\x01", 4, true));
        assert!(!at(b"\0mode B A0", 4, true));
        assert!(!at(b"\0ab c\0", 2, true));
        assert!(!at(b"\0mode\0\x02\0", 6, true));
    }

    #[test]
    fn a_printable_thumb_routine_is_code() {
        assert!(!at(b"\0\0B A0pG\0\0", 2, true));
        assert!(at(b"\0\0B A0pG\0\0", 2, false));
    }
}
