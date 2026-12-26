//! (kuna) The small-data base of ARCompact code.
//!
//! Code built with `-msdata`, the default of the bare-metal toolchains, reaches
//! its small variables at a signed offset from `gp`, which holds one value for
//! the life of the program. The one `mov gp,limm` of a linked image's startup
//! code states it, or else the symbol the linker counts from, `__SDATA_BEGIN__`
//! with GNU ld. An object file has neither; its layout makes the base
//! ([`super::reloc_object`]).

use object::read::{Object, ObjectSymbol};

/// The base of a linked image that kept its symbols.
pub fn symbol_value(file: &object::File) -> Option<u64> {
    file.symbols()
        .find(|sym| !sym.is_undefined() && matches!(sym.name(), Ok("__SDATA_BEGIN__" | "_SDA_BASE_")))
        .map(|sym| sym.address())
}

/// The value every `mov gp,limm` in `code` sets. `None` without one, or when two differ: then
/// `gp` is no constant, or data was read as an instruction.
pub fn startup_value<'a>(code: impl IntoIterator<Item = &'a [u8]>, little_endian: bool) -> Option<u64> {
    // Major 4, format 0, operation 0x0a, b = 26, c = 62: the long immediate follows.
    const MOV_GP_LIMM: [u16; 2] = [0x220a, 0x3f80];
    let mut value = None;
    for bytes in code {
        let half = |at: usize| {
            let pair = [bytes[at], bytes[at + 1]];
            if little_endian { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) }
        };
        for at in (0..bytes.len().saturating_sub(7)).step_by(2) {
            if [half(at), half(at + 2)] != MOV_GP_LIMM {
                continue;
            }
            let found = u64::from(half(at + 4)) << 16 | u64::from(half(at + 6));
            if value.is_some_and(|known| known != found) {
                return None;
            }
            value = Some(found);
        }
    }
    value
}

#[cfg(test)]
mod tests {
    use super::startup_value;

    /// `mov gp,0x2100; nop_s; mov gp,limm`.
    fn code(second: u8) -> Vec<u8> {
        vec![0x0a, 0x22, 0x80, 0x3f, 0, 0, 0, 0x21, 0xe0, 0x78, 0x0a, 0x22, 0x80, 0x3f, 0, 0, second, 0x21]
    }

    #[test]
    fn one_value_is_the_base() {
        assert_eq!(startup_value([&code(0)[..]], true), Some(0x2100));
        assert_eq!(startup_value([&code(4)[..]], true), None, "two values");
        assert_eq!(startup_value([&code(0)[8..10]], true), None);
        let big: Vec<u8> = code(0).chunks(2).flat_map(|pair| [pair[1], pair[0]]).collect();
        assert_eq!(startup_value([&big[..]], false), Some(0x2100));
    }
}
