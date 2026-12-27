//! (kuna) The instruction set of a stripped ARM section, read off its bytes.
//!
//! A stripped ARM ELF says that a function is Thumb by bit 0 of the pointer to it: a
//! dynamic symbol, `main` in the GOT, the `.init_array` and `.fini_array` slots. The
//! paint at such a function has no end, so it fills up to the next address with a mode
//! of its own. In a Thumb program that is the mode of all the code there, but nothing
//! gives it to the code in front of the first such function. And a toolchain whose C
//! runtime is Thumb links the same crt functions in front of an A32 program, where the
//! fill read all of the code behind them as Thumb: `push {r4,lr}` of each function
//! decoded, for a call showed its mode, and the rest of the function did not.
//!
//! A32 code shows in its bytes: nearly every word starts with the condition `al`, the
//! nibble 0xe. Of 249 images it was over half of the words of `.text` in each A32 one,
//! literal pools included, and under a third in each Thumb one. [`base_modes`] decides
//! a section by that. A Thumb section is Thumb from its start, and in an A32 one the
//! paint of a Thumb function ends where A32 code resumes.

use object::read::{Object, ObjectSection};

use crate::pass::ContextPaint;

/// A section with fewer words is left alone.
const MIN_WORDS: usize = 64;

/// Words of one window, and how many of them have the condition `al` where A32 code resumes.
const WINDOW: usize = 8;
const ALWAYS: usize = 5;

fn always(code: &[u8], le: bool) -> Vec<bool> {
    code.chunks_exact(4).map(|w| super::read_u32(w, le) >> 28 == 0xe).collect()
}

/// The `TMode` value of the code in `code`, unless its bytes leave it open.
fn mode_of(code: &[u8], le: bool) -> Option<u32> {
    let words = always(code, le);
    let share = words.iter().filter(|&&al| al).count() * 100 / words.len().max(1);
    match share {
        _ if words.len() < MIN_WORDS => None,
        0..=35 => Some(1),
        50..=100 => Some(0),
        _ => None,
    }
}

/// `(start, end, TMode)` of each executable section whose bytes say its instruction set,
/// for a linked ARM ELF without mapping symbols.
pub(crate) fn base_modes(file: &object::File) -> Vec<(u64, u64, u32)> {
    if file.architecture() != object::Architecture::Arm
        || file.format() != object::BinaryFormat::Elf
        || file.kind() == object::ObjectKind::Relocatable
        || file.symbols().any(|sym| object::ObjectSymbol::name(&sym).is_ok_and(crate::loader::kuna_armfuncmode::is_mapping_mode_symbol))
    {
        return Vec::new();
    }
    let le = file.is_little_endian();
    file.sections()
        .filter(|s| s.kind() == object::SectionKind::Text)
        .filter_map(|s| {
            let data = s.data().ok()?;
            let skew = (s.address().wrapping_neg() & 3) as usize;
            Some((s.address(), s.address() + data.len() as u64, mode_of(data.get(skew..)?, le)?))
        })
        .collect()
}

/// The paints of the Thumb sections of `modes`. Each fills up to the next address with a
/// mode of its own, so what the walk found out about a function stays, also where the
/// paints are applied again: they start one byte in front of the section, where no
/// instruction starts, and the first function is often the C runtime's one A32 function.
pub(crate) fn section_paints(modes: &[(u64, u64, u32)]) -> Vec<ContextPaint> {
    let mut edges: std::collections::BTreeMap<u64, u32> = modes.iter().filter(|m| m.2 == 1).map(|m| (m.1 - 1, 0)).collect();
    edges.extend(modes.iter().filter(|m| m.2 == 1).map(|m| (m.0.saturating_sub(1), 1)));
    edges.into_iter().map(|(addr, value)| ContextPaint { addr, end: None, var: "TMode", value }).collect()
}

/// The `TMode=1` paint of the Thumb function at `addr`.
pub(crate) fn paint(file: &object::File, modes: &[(u64, u64, u32)], addr: u64) -> ContextPaint {
    let a32 = modes.iter().any(|&(start, end, mode)| mode == 0 && (start..end).contains(&addr));
    let end = a32
        .then(|| super::section_bytes_containing(file, addr))
        .flatten()
        .and_then(|(base, data)| a32_resumes(data.get((addr - base) as usize..)?, addr, file.is_little_endian()));
    ContextPaint { addr, end, var: "TMode", value: 1 }
}

/// The first address behind `addr`, whose bytes are `code`, from which the code is A32.
fn a32_resumes(code: &[u8], addr: u64, le: bool) -> Option<u64> {
    let skew = (addr.wrapping_neg() & 3) as usize;
    let words = always(code.get(skew..)?, le);
    let at = words.windows(WINDOW).position(|w| w[0] && w.iter().filter(|&&al| al).count() >= ALWAYS)?;
    Some(addr + skew as u64 + 4 * at as u64).filter(|&end| end > addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `push {r3,lr}; movs r0,#0; pop {r3,pc}; nop`
    const THUMB: [u8; 8] = [0x08, 0xb5, 0x00, 0x20, 0x08, 0xbd, 0x00, 0xbf];
    /// `mov r0,r0`
    const A32: [u8; 4] = [0x00, 0x00, 0xa0, 0xe1];

    #[test]
    fn a_section_shows_its_instruction_set() {
        assert_eq!(mode_of(&THUMB.repeat(40), true), Some(1));
        assert_eq!(mode_of(&[A32.repeat(70), vec![0; 80]].concat(), true), Some(0));
        assert_eq!(mode_of(&[A32.repeat(40), THUMB.repeat(26)].concat(), true), None, "a mix");
        assert_eq!(mode_of(&A32.repeat(10), true), None, "too short to say");
    }

    #[test]
    fn only_thumb_sections_are_painted() {
        let paints: Vec<_> = section_paints(&[(0x100, 0x200, 0), (0x200, 0x300, 1), (0x300, 0x400, 1)])
            .into_iter()
            .map(|p| (p.addr, p.end, p.value))
            .collect();
        assert_eq!(paints, [(0x1ff, None, 1), (0x2ff, None, 1), (0x3ff, None, 0)]);
    }

    #[test]
    fn the_mode_ends_where_a32_code_begins() {
        let code = [THUMB.repeat(4), A32.repeat(20)].concat();
        assert_eq!(a32_resumes(&code, 0x1000, true), Some(0x1020));
        assert_eq!(a32_resumes(&code[2..], 0x1002, true), Some(0x1020));
        assert_eq!(a32_resumes(&[THUMB.repeat(4), A32.repeat(3), THUMB.repeat(20)].concat(), 0x1000, true), None);
    }
}
