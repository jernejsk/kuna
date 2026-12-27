//! OpenRISC 1000 relocations of a relocatable object. The GOT, PLT-building and TLS forms
//! need what only the linker makes, and stay reported.

use super::{explicit_plus_implicit, read_u32, require_aligned, require_signed, write_integer, write_u32};
use super::{RelocationFailure, RelocationInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Or1kRelocation {
    Word { bytes: u8, pc: bool },
    /// The 16-bit immediate of an instruction: the low half of the value.
    Low,
    /// The low half where a store splits it.
    LowStore,
    /// The high half, `rounded` for a signed low half.
    High { rounded: bool },
    /// The word displacement of a jump, branch or call.
    Jump,
}

impl Or1kRelocation {
    /// `None`: unsupported. `R_OR1K_NONE` is the caller's.
    pub(super) fn from_type(r_type: u32) -> Option<Self> {
        Some(match r_type {
            1 => Self::Word { bytes: 4, pc: false },
            2 => Self::Word { bytes: 2, pc: false },
            3 => Self::Word { bytes: 1, pc: false },
            4 => Self::Low,
            5 => Self::High { rounded: false },
            6 => Self::Jump,
            9 => Self::Word { bytes: 4, pc: true },
            35 => Self::High { rounded: true },
            39 => Self::LowStore,
            _ => return None,
        })
    }

    pub(super) fn width(self) -> usize {
        if let Self::Word { bytes, .. } = self { usize::from(bytes) } else { 4 }
    }

    pub(super) fn targets_code(self) -> bool {
        self == Self::Jump
    }

    /// Whether `field` is a `l.jal`.
    pub(super) fn calls(self, field: &[u8], le: bool) -> bool {
        self == Self::Jump && read_u32(field, le) >> 26 == 1
    }

    pub(super) fn apply(self, field: &mut [u8], le: bool, reloc: RelocationInfo, symbol: u64, place: u64) -> Result<(), RelocationFailure> {
        // Every OpenRISC table is RELA.
        let target = symbol as i128 + explicit_plus_implicit(reloc, 0);
        let value = target as u32;
        if let Self::Word { pc, .. } = self {
            write_integer(field, le, (target - if pc { i128::from(place) } else { 0 }) as u64);
            return Ok(());
        }
        let insn = read_u32(field, le);
        let insn = match self {
            Self::Low => insn & 0xffff_0000 | value & 0xffff,
            Self::LowStore => insn & !0x03e0_07ff | (value & 0xf800) << 10 | value & 0x7ff,
            Self::High { rounded } => insn & 0xffff_0000 | value.wrapping_add(if rounded { 0x8000 } else { 0 }) >> 16,
            _ => {
                let away = target - i128::from(place);
                require_aligned(away, 4)?;
                require_signed(away, 28)?;
                insn & 0xfc00_0000 | (away >> 2) as u32 & 0x03ff_ffff
            }
        };
        write_u32(field, le, insn);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patched(r_type: u32, insn: u32, symbol: u64) -> u32 {
        let mut field = insn.to_be_bytes();
        Or1kRelocation::from_type(r_type).unwrap().apply(&mut field, false, RelocationInfo::plain(), symbol, 0x2000).unwrap();
        u32::from_be_bytes(field)
    }

    #[test]
    fn the_halves_of_an_address_meet_again() {
        assert_eq!(patched(35, 0x1860_0000, 0x40_9abc), 0x1860_0041, "l.movhi r3,ha(x)");
        assert_eq!(patched(4, 0x9c63_0000, 0x40_9abc), 0x9c63_9abc, "l.addi r3,r3,lo(x)");
        assert_eq!(patched(39, 0xd403_2000, 0x40_9abc), 0xd663_22bc, "l.sw lo(x)(r3),r4");
        assert_eq!(patched(5, 0x1860_0000, 0x40_9abc), 0x1860_0040, "l.movhi r3,hi(x)");
        assert_eq!(patched(6, 0x0400_0000, 0x1ff8), 0x07ff_fffe, "l.jal .-8");
        assert_eq!(patched(1, 0, 0x40_9abc), 0x40_9abc);
    }
}
