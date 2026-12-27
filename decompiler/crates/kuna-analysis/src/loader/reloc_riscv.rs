//! RISC-V relocations of a relocatable object.
//!
//! The assembler leaves every branch, call and label difference to the linker,
//! which may shorten code, so an unlinked field is not trustworthy even inside one
//! section. `R_RISCV_PCREL_LO12_*` names the `auipc` it completes, not the data:
//! [`HighParts`] finds the `R_RISCV_PCREL_HI20` or `R_RISCV_GOT_HI20` there. An object
//! has no GOT, so a load through one becomes the `addi` that the linker relaxes it to.
//! The TLS forms need what only the linker makes, and stay reported.

use super::{explicit_plus_implicit, read_u32, read_u16, read_signed, require_aligned, require_signed};
use super::{write_integer, write_u16, write_u32, RelocationFailure, RelocationInfo};
use object::elf::*;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RiscvRelocation {
    Word { bytes: u8, pc: bool },
    /// The field plus or minus the symbol: the two halves of a label difference.
    Add { bytes: u8 },
    Sub { bytes: u8 },
    /// The low six bits of a byte.
    Set6,
    Sub6,
    Branch,
    Jal,
    /// `auipc` and the `jalr` after it.
    Call,
    ShortBranch,
    ShortJump,
    /// The upper 20 bits, rounded for the signed low 12.
    High { pc: bool },
    LowLoad,
    LowStore,
}

/// `Some(None)`: only a note to the linker.
pub(super) fn from_type(r_type: u32) -> Option<Option<RiscvRelocation>> {
    use RiscvRelocation::*;
    Some(Some(match r_type {
        R_RISCV_NONE | R_RISCV_RELAX | R_RISCV_ALIGN => return Some(None),
        R_RISCV_32 => Word { bytes: 4, pc: false },
        R_RISCV_64 => Word { bytes: 8, pc: false },
        R_RISCV_32_PCREL => Word { bytes: 4, pc: true },
        R_RISCV_SET8 => Word { bytes: 1, pc: false },
        R_RISCV_SET16 => Word { bytes: 2, pc: false },
        R_RISCV_SET32 => Word { bytes: 4, pc: false },
        R_RISCV_ADD8 => Add { bytes: 1 },
        R_RISCV_ADD16 => Add { bytes: 2 },
        R_RISCV_ADD32 => Add { bytes: 4 },
        R_RISCV_ADD64 => Add { bytes: 8 },
        R_RISCV_SUB8 => Sub { bytes: 1 },
        R_RISCV_SUB16 => Sub { bytes: 2 },
        R_RISCV_SUB32 => Sub { bytes: 4 },
        R_RISCV_SUB64 => Sub { bytes: 8 },
        R_RISCV_SET6 => Set6,
        R_RISCV_SUB6 => Sub6,
        R_RISCV_BRANCH => Branch,
        R_RISCV_JAL => Jal,
        R_RISCV_CALL | R_RISCV_CALL_PLT => Call,
        R_RISCV_RVC_BRANCH => ShortBranch,
        R_RISCV_RVC_JUMP => ShortJump,
        R_RISCV_HI20 => High { pc: false },
        R_RISCV_PCREL_HI20 | R_RISCV_GOT_HI20 => High { pc: true },
        R_RISCV_LO12_I | R_RISCV_PCREL_LO12_I => LowLoad,
        R_RISCV_LO12_S | R_RISCV_PCREL_LO12_S => LowStore,
        _ => return None,
    }))
}

impl RiscvRelocation {
    pub(super) fn width(self) -> usize {
        match self {
            Self::Word { bytes, .. } | Self::Add { bytes } | Self::Sub { bytes } => usize::from(bytes),
            Self::Set6 | Self::Sub6 => 1,
            Self::ShortBranch | Self::ShortJump => 2,
            Self::Call => 8,
            _ => 4,
        }
    }

    pub(super) fn is_call(self) -> bool {
        self == Self::Call
    }

    pub(super) fn targets_code(self) -> bool {
        matches!(self, Self::Call | Self::Branch | Self::Jal | Self::ShortBranch | Self::ShortJump)
    }

    pub(super) fn apply(
        self,
        field: &mut [u8],
        le: bool,
        reloc: RelocationInfo,
        symbol: u64,
        place: u64,
    ) -> Result<(), RelocationFailure> {
        let target = symbol as i128 + explicit_plus_implicit(reloc, 0);
        let away = i128::from((target as u64).wrapping_sub(place) as i64);
        match self {
            Self::Word { pc, .. } => write_integer(field, le, if pc { away } else { target } as u64),
            Self::Add { .. } => write_integer(field, le, (read_signed(field, le) + target) as u64),
            Self::Sub { .. } => write_integer(field, le, (read_signed(field, le) - target) as u64),
            Self::Set6 => field[0] = field[0] & 0xc0 | target as u8 & 0x3f,
            Self::Sub6 => field[0] = field[0] & 0xc0 | field[0].wrapping_sub(target as u8) & 0x3f,
            Self::Branch => {
                expect(read_u32(field, le) & 0x7f == 0x63)?;
                let v = displacement(away, 13)?;
                let bits = (v >> 12 & 1) << 31 | (v >> 5 & 0x3f) << 25 | (v >> 1 & 0xf) << 8 | (v >> 11 & 1) << 7;
                write_u32(field, le, read_u32(field, le) & !0xfe00_0f80 | bits);
            }
            Self::Jal => {
                expect(read_u32(field, le) & 0x7f == 0x6f)?;
                let v = displacement(away, 21)?;
                let bits = (v >> 20 & 1) << 31 | (v >> 1 & 0x3ff) << 21 | (v >> 11 & 1) << 20 | v & 0xf_f000;
                write_u32(field, le, read_u32(field, le) & 0xfff | bits);
            }
            Self::Call => {
                let (auipc, jalr) = field.split_at_mut(4);
                expect(read_u32(auipc, le) & 0x7f == 0x17 && read_u32(jalr, le) & 0x707f == 0x67)?;
                write_u32(auipc, le, read_u32(auipc, le) & 0xfff | high(away)?);
                write_u32(jalr, le, read_u32(jalr, le) & 0xf_ffff | (away as u32) << 20);
            }
            Self::ShortBranch => {
                expect(read_u16(field, le) & 0xc003 == 0xc001)?;
                let v = displacement(away, 9)? as u16;
                let bits = (v >> 8 & 1) << 12 | (v >> 3 & 3) << 10 | (v >> 6 & 3) << 5 | (v >> 1 & 3) << 3 | (v >> 5 & 1) << 2;
                write_u16(field, le, read_u16(field, le) & !0x1c7c | bits);
            }
            Self::ShortJump => {
                expect(read_u16(field, le) & 0x6003 == 0x2001)?;
                let v = displacement(away, 12)? as u16;
                let bits = (v >> 11 & 1) << 12
                    | (v >> 4 & 1) << 11
                    | (v >> 8 & 3) << 9
                    | (v >> 10 & 1) << 8
                    | (v >> 6 & 1) << 7
                    | (v >> 7 & 1) << 6
                    | (v >> 1 & 7) << 3
                    | (v >> 5 & 1) << 2;
                write_u16(field, le, read_u16(field, le) & 0xe003 | bits);
            }
            Self::High { pc } => {
                expect(matches!(read_u32(field, le) & 0x7f, 0x17 | 0x37))?;
                let value = if pc { away } else { i128::from(target as i64) };
                write_u32(field, le, read_u32(field, le) & 0xfff | high(value)?);
            }
            Self::LowLoad => write_u32(field, le, read_u32(field, le) & 0xf_ffff | (target as u32) << 20),
            Self::LowStore => {
                expect(matches!(read_u32(field, le) & 0x7f, 0x23 | 0x27))?;
                let v = target as u32;
                write_u32(field, le, read_u32(field, le) & !0xfe00_0f80 | (v >> 5 & 0x7f) << 25 | (v & 0x1f) << 7);
            }
        }
        Ok(())
    }
}

fn expect(encoding: bool) -> Result<(), RelocationFailure> {
    if encoding { Ok(()) } else { Err(RelocationFailure::InvalidEncoding) }
}

fn displacement(away: i128, bits: u8) -> Result<u32, RelocationFailure> {
    require_aligned(away, 2)?;
    require_signed(away, bits)?;
    Ok(away as u32)
}

fn high(value: i128) -> Result<u32, RelocationFailure> {
    require_signed(value + 0x800, 33)?;
    // On RV32 the address space wraps, on RV64 `lui` extends the sign.
    Ok((value + 0x800) as u32 & 0xffff_f000)
}

/// What the `auipc` instructions of one section compute.
#[derive(Default)]
pub struct HighParts(HashMap<u64, (u64, bool)>);

impl HighParts {
    /// Whether `r_type` belongs in [`Self::insert`].
    pub fn is_high(r_type: Option<u32>) -> bool {
        matches!(r_type, Some(R_RISCV_PCREL_HI20 | R_RISCV_GOT_HI20))
    }

    /// Whether `r_type` is completed by [`Self::complete`].
    pub fn is_low(r_type: Option<u32>) -> bool {
        matches!(r_type, Some(R_RISCV_PCREL_LO12_I | R_RISCV_PCREL_LO12_S))
    }

    /// The `auipc` at `place` forms the address `target`.
    pub fn insert(&mut self, r_type: Option<u32>, place: u64, target: u64) {
        self.0.insert(place, (target, r_type == Some(R_RISCV_GOT_HI20)));
    }

    /// Write the low part of the `auipc` at `label` into the instruction `field`.
    pub fn complete(&self, r_type: Option<u32>, field: &mut [u8], le: bool, label: u64) -> Result<(), RelocationFailure> {
        let &(target, got) = self.0.get(&label).ok_or(RelocationFailure::UnresolvedTarget)?;
        let low = target.wrapping_sub(label);
        let kind = if r_type == Some(R_RISCV_PCREL_LO12_S) { RiscvRelocation::LowStore } else { RiscvRelocation::LowLoad };
        if got {
            // `ld rd,lo(rs)` or `lw rd,lo(rs)` to `addi rd,rs,lo`.
            let load = read_u32(field, le);
            expect(kind == RiscvRelocation::LowLoad && load & 0x7f == 3)?;
            write_u32(field, le, load & !0x707f | 0x13);
        }
        kind.apply(field, le, RelocationInfo::plain(), low, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patched(r_type: u32, insn: u32, symbol: u64, place: u64) -> u32 {
        let kind = from_type(r_type).unwrap().unwrap();
        let mut field = insn.to_le_bytes();
        kind.apply(&mut field[..kind.width()], true, RelocationInfo::plain(), symbol, place).unwrap();
        u32::from_le_bytes(field)
    }

    /// Encodings of GNU as for the same displacements.
    #[test]
    fn branches_and_jumps_hold_their_displacement() {
        assert_eq!(patched(R_RISCV_BRANCH, 0x0000_0063, 0x1000 - 0x54e, 0x1000), 0xaa00_09e3);
        assert_eq!(patched(R_RISCV_JAL, 0x0000_00ef, 0x1000 + 0x1234, 0x1000), 0x2340_10ef);
        assert_eq!(patched(R_RISCV_RVC_BRANCH, 0xc901, 0x1010, 0x1000) & 0xffff, 0xc901);
        assert_eq!(patched(R_RISCV_RVC_JUMP, 0xa001, 0x0ffe, 0x1000) & 0xffff, 0xbffd);
    }

    #[test]
    fn a_label_difference_is_the_sum_of_its_halves() {
        let table = patched(R_RISCV_ADD32, 0, 0x40_0010, 0);
        assert_eq!(patched(R_RISCV_SUB32, table, 0x40_0100, 0) as i32, -0xf0);
    }

    #[test]
    fn a_low_part_takes_the_target_of_its_auipc() {
        let mut parts = HighParts::default();
        parts.insert(Some(R_RISCV_PCREL_HI20), 0x1000, 0x2804);
        assert_eq!(patched(R_RISCV_PCREL_HI20, 0x0000_0517, 0x2804, 0x1000), 0x0000_2517);
        let mut addi = 0x0005_0513u32.to_le_bytes();
        parts.complete(Some(R_RISCV_PCREL_LO12_I), &mut addi, true, 0x1000).unwrap();
        assert_eq!(u32::from_le_bytes(addi), 0x8045_0513);
        let mut store = 0x00a5_2023u32.to_le_bytes();
        parts.complete(Some(R_RISCV_PCREL_LO12_S), &mut store, true, 0x1000).unwrap();
        assert_eq!(u32::from_le_bytes(store), 0x80a5_2223);
        assert!(parts.complete(Some(R_RISCV_PCREL_LO12_I), &mut addi, true, 0x1004).is_err());
    }

    /// `ld a0,0(a0)` from a GOT slot forms the address itself.
    #[test]
    fn a_got_load_becomes_the_address() {
        let mut parts = HighParts::default();
        parts.insert(Some(R_RISCV_GOT_HI20), 0x1000, 0x1010);
        let mut load = 0x0005_3503u32.to_le_bytes();
        parts.complete(Some(R_RISCV_PCREL_LO12_I), &mut load, true, 0x1000).unwrap();
        assert_eq!(u32::from_le_bytes(load), 0x0105_0513);
    }

    #[test]
    fn a_wrong_instruction_is_refused() {
        let mut field = 0x0000_0013u32.to_le_bytes();
        let branch = RiscvRelocation::Branch.apply(&mut field, true, RelocationInfo::plain(), 0x10, 0);
        assert_eq!(branch, Err(RelocationFailure::InvalidEncoding));
        assert_eq!(field, 0x0000_0013u32.to_le_bytes());
    }
}
