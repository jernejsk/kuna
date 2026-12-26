//! ARCompact (`EM_ARC_COMPACT`) relocations of a relocatable object.
//!
//! An instruction, and a long immediate, is two halfwords with the high one
//! first in either byte order ("middle-endian" in a little-endian file); a data
//! word is plain. A displacement counts from the word-aligned address of its
//! instruction. The small-data forms count from a base that the layout
//! makes as the linker would. The GOT, PLT-building and TLS forms need what only
//! the linker makes, and stay reported.

use super::{explicit_plus_implicit, read_signed, require_aligned, require_signed, write_integer};
use super::{RelocationFailure, RelocationInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArcRelocation {
    Data { bytes: u8, pc: bool },
    /// The long immediate of an instruction; PC-relative ones follow a `pcl` operand.
    Limm { pc: bool },
    /// `b<cc>` (21 bits) and `b` (25 bits), in halfwords.
    Branch { bits: u8 },
    /// `bl<cc>` (21 bits) and `bl` (25 bits), in words.
    Call { bits: u8 },
    /// `bl_s`, in words.
    ShortCall,
    /// The signed 9-bit offset from `gp` of a load or store, in units of `1 << scale` bytes.
    Small { scale: u8 },
    /// The same of a 16-bit `ld_s r0,[gp,..]`.
    ShortSmall { scale: u8 },
    /// The signed 12-bit offset from `gp` of `add r,gp,..`.
    SmallAddress,
    /// The offset from `gp` in a long immediate.
    SmallLimm,
}

impl ArcRelocation {
    /// `None`: unsupported. `R_ARC_NONE` is the caller's.
    pub(super) fn from_type(r_type: u32) -> Option<Self> {
        Some(match r_type {
            1 => Self::Data { bytes: 1, pc: false },
            2 => Self::Data { bytes: 2, pc: false },
            4 => Self::Data { bytes: 4, pc: false },
            49 => Self::Data { bytes: 4, pc: true },
            27 | 105 => Self::Limm { pc: false },
            50 => Self::Limm { pc: true },
            14 | 77 => Self::Branch { bits: 21 },
            16 | 61 => Self::Branch { bits: 25 },
            15 | 60 => Self::Call { bits: 21 },
            17 | 76 => Self::Call { bits: 25 },
            25 => Self::ShortCall,
            19..=21 => Self::Small { scale: r_type as u8 - 19 },
            22..=24 => Self::ShortSmall { scale: r_type as u8 - 22 },
            45 => Self::SmallAddress,
            30 => Self::SmallLimm,
            _ => return None,
        })
    }

    pub(super) fn width(self) -> usize {
        match self {
            Self::Data { bytes, .. } => usize::from(bytes),
            Self::ShortCall | Self::ShortSmall { .. } => 2,
            _ => 4,
        }
    }

    pub(super) fn is_call(self) -> bool {
        matches!(self, Self::Call { .. } | Self::ShortCall)
    }

    pub(super) fn targets_code(self) -> bool {
        self.is_call() || matches!(self, Self::Branch { .. })
    }

    /// The widest offset from the small-data base, in bytes, or `None` for any other form.
    pub(super) fn small_reach(self) -> Option<u32> {
        match self {
            Self::Small { scale } | Self::ShortSmall { scale } => Some(255 << scale),
            Self::SmallAddress => Some(2047),
            Self::SmallLimm => Some(u32::MAX),
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply(
        self,
        field: &mut [u8],
        le: bool,
        reloc: RelocationInfo,
        symbol: u64,
        place: u64,
        small_base: Option<u64>,
    ) -> Result<(), RelocationFailure> {
        let implicit = match self {
            Self::Data { .. } => read_signed(field, le),
            Self::Limm { .. } => i128::from(read_insn(field, le) as i32),
            // Every ARC table is RELA: a branch states no addend of its own.
            _ => 0,
        };
        let target = symbol as i128 + explicit_plus_implicit(reloc, implicit);
        let from = i128::from(place & !3);
        let offset = match self.small_reach() {
            Some(_) => target - i128::from(small_base.ok_or(RelocationFailure::UnresolvedTarget)?),
            None => 0,
        };
        match self {
            Self::Data { pc, .. } => {
                write_integer(field, le, (target - if pc { i128::from(place) } else { 0 }) as u64)
            }
            Self::Limm { pc } => {
                let base = if pc { i128::from(place.wrapping_sub(4) & !3) } else { 0 };
                write_insn(field, le, (target - base) as u32);
            }
            Self::Branch { bits } | Self::Call { bits } => {
                let insn = read_insn(field, le);
                let call = self.is_call();
                let major = if call { 0x0800_0000 } else { 0 };
                let far = if call { 0x0002_0000 } else { 0x0001_0000 };
                let compare = call && insn & 0x0001_0000 != 0;
                if insn & 0xf800_0000 != major || compare || (insn & far != 0) != (bits == 25) {
                    return Err(RelocationFailure::InvalidEncoding);
                }
                let value = target - from;
                require_aligned(value, if call { 4 } else { 2 })?;
                require_signed(value, bits)?;
                // Halfword bits 1..10, 11..20 and 21..24; a call has no bit 1.
                let half = (value >> 1) as u32;
                let mut mask = (0x3ff << 17) | (0x3ff << 6);
                let mut placed = ((half & 0x3ff) << 17) | (((half >> 10) & 0x3ff) << 6);
                if bits == 25 {
                    mask |= 0xf;
                    placed |= (half >> 20) & 0xf;
                }
                if call {
                    mask &= !far;
                }
                write_insn(field, le, (insn & !mask) | (placed & mask));
            }
            Self::Small { scale } => {
                require_aligned(offset, 1 << scale)?;
                require_signed(offset >> scale, 9)?;
                let units = (offset >> scale) as u32;
                let insn = read_insn(field, le) & !0x00ff_8000;
                write_insn(field, le, insn | (units & 0xff) << 16 | (units >> 8 & 1) << 15);
            }
            Self::SmallAddress => {
                require_signed(offset, 12)?;
                let insn = read_insn(field, le) & !0xfff;
                write_insn(field, le, insn | (offset as u32 & 0x3f) << 6 | (offset as u32 >> 6) & 0x3f);
            }
            Self::SmallLimm => write_insn(field, le, offset as u32),
            Self::ShortSmall { scale } => {
                require_aligned(offset, 1 << scale)?;
                require_signed(offset >> scale, 9)?;
                let bytes = [field[0], field[1]];
                let insn = if le { u16::from_le_bytes(bytes) } else { u16::from_be_bytes(bytes) };
                let insn = insn & !0x1ff | (offset >> scale) as u16 & 0x1ff;
                field.copy_from_slice(&if le { insn.to_le_bytes() } else { insn.to_be_bytes() });
            }
            Self::ShortCall => {
                let bytes = [field[0], field[1]];
                let insn = if le { u16::from_le_bytes(bytes) } else { u16::from_be_bytes(bytes) };
                if insn & 0xf800 != 0xf800 {
                    return Err(RelocationFailure::InvalidEncoding);
                }
                let value = target - from;
                require_aligned(value, 4)?;
                require_signed(value, 13)?;
                let insn = (insn & !0x7ff) | ((value >> 2) as u16 & 0x7ff);
                field.copy_from_slice(&if le { insn.to_le_bytes() } else { insn.to_be_bytes() });
            }
        }
        Ok(())
    }
}

/// Do the bytes `before` a long immediate end in `j` or `jl` of that immediate?
pub(super) fn jumps_to_limm(before: &[u8], le: bool) -> bool {
    let Some(insn) = before.last_chunk::<4>() else { return false };
    let insn = read_insn(insn, le);
    let format = (insn >> 22) & 3;
    insn >> 27 == 4
        && (0x20..=0x23).contains(&((insn >> 16) & 0x3f))
        && (format == 0 || format == 3 && insn & 0x20 == 0)
        && (insn >> 6) & 0x3f == 62
}

fn read_insn(field: &[u8], le: bool) -> u32 {
    let word = super::read_u32(field, le);
    if le { word.rotate_left(16) } else { word }
}

fn write_insn(field: &mut [u8], le: bool, insn: u32) {
    super::write_u32(field, le, if le { insn.rotate_left(16) } else { insn });
}
