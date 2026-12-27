//! Xtensa relocations of a relocatable object.
//!
//! `R_XTENSA_SLOT0_OP` names the one PC-relative operand of an instruction, which
//! says itself where the operand lies. `R_XTENSA_32` adds to the word it relocates.
//! An operand of a FLIX bundle, whose encoding is the core's own, stays reported.

use super::{explicit_plus_implicit, read_signed, require_aligned, require_signed, write_integer};
use super::{RelocationFailure, RelocationInfo};
use object::elf::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum XtensaRelocation {
    Word,
    /// `code`: the operand is a branch or call target, which [`Self::refine`] finds.
    Operand { code: bool },
}

/// `Some(None)`: only a note to the linker.
pub(super) fn from_type(r_type: u32) -> Option<Option<XtensaRelocation>> {
    Some(match r_type {
        R_XTENSA_32 => Some(XtensaRelocation::Word),
        R_XTENSA_SLOT0_OP => Some(XtensaRelocation::Operand { code: false }),
        // `R_XTENSA_ASM_*` and the differences that the linker adjusts when it shortens code.
        R_XTENSA_NONE | R_XTENSA_ASM_EXPAND | R_XTENSA_ASM_SIMPLIFY | R_XTENSA_DIFF8..=R_XTENSA_DIFF32 | 57..=62 => None,
        _ => return None,
    })
}

/// How an instruction holds its PC-relative operand.
enum Form {
    /// `l32r`: words behind the instruction.
    Literal,
    /// `call0` to `call12`: words.
    Call,
    /// Bytes from the instruction's end, signed in `bits` bits from bit `at`.
    Near { at: u8, bits: u8 },
    /// `loop`: bytes forward.
    Loop,
    /// `beqz.n`: bytes forward, in two fields.
    Narrow,
}

fn form(insn: u32) -> Option<Form> {
    Some(match (insn & 0xf, insn >> 4 & 3, insn >> 6 & 3, insn >> 12 & 0xf) {
        (1, ..) => Form::Literal,
        (5, ..) => Form::Call,
        (6, 0, ..) => Form::Near { at: 6, bits: 18 },
        (6, 1, ..) => Form::Near { at: 12, bits: 12 },
        (6, 3, 1, 8..=10) => Form::Loop,
        (6, 2, ..) | (6, 3, 2 | 3, _) | (6, 3, 1, 0 | 1) | (7, ..) => Form::Near { at: 16, bits: 8 },
        (12, _, 2 | 3, _) => Form::Narrow,
        _ => return None,
    })
}

fn insn(field: &[u8]) -> u32 {
    u32::from_le_bytes([field[0], field[1], field[2], 0])
}

impl XtensaRelocation {
    pub(super) fn width(self) -> usize {
        if self == Self::Word { 4 } else { 3 }
    }

    pub(super) fn targets_code(self) -> bool {
        self == Self::Operand { code: true }
    }

    /// What the instruction in `field` makes of the operand, and whether it is a call.
    pub(super) fn refine(self, field: &[u8], le: bool) -> (Self, bool) {
        if self == Self::Word || !le {
            return (self, false);
        }
        let form = form(insn(field));
        let code = form.as_ref().is_some_and(|form| !matches!(form, Form::Literal));
        (Self::Operand { code }, matches!(form, Some(Form::Call)))
    }

    pub(super) fn apply(self, field: &mut [u8], le: bool, reloc: RelocationInfo, symbol: u64, place: u64) -> Result<(), RelocationFailure> {
        if self == Self::Word {
            let value = symbol as i128 + i128::from(reloc.addend) + read_signed(field, le);
            write_integer(field, le, value as u64);
            return Ok(());
        }
        if !le {
            return Err(RelocationFailure::Unsupported);
        }
        let old = insn(field);
        let target = symbol as i128 + explicit_plus_implicit(reloc, 0);
        let near = target - i128::from(place) - 4;
        let forward = |bits: u8| if (0..1 << bits).contains(&near) { Ok(near as u32) } else { Err(RelocationFailure::OutOfRange) };
        let new = match form(old).ok_or(RelocationFailure::Unsupported)? {
            Form::Literal => {
                let back = target - i128::from((place + 3) & !3);
                require_aligned(back, 4)?;
                // The upper bits are ones: the literal is always behind.
                if !(-0x4_0000..0).contains(&back) {
                    return Err(RelocationFailure::OutOfRange);
                }
                old & 0xff | ((back >> 2) as u32 & 0xffff) << 8
            }
            Form::Call => {
                let away = target - i128::from(place & !3) - 4;
                require_aligned(away, 4)?;
                require_signed(away, 20)?;
                old & 0x3f | ((away >> 2) as u32 & 0x3_ffff) << 6
            }
            Form::Near { at, bits } => {
                require_signed(near, bits)?;
                let mask = (1u32 << bits) - 1;
                old & !(mask << at) | (near as u32 & mask) << at
            }
            Form::Loop => old & 0xffff | forward(8)? << 16,
            Form::Narrow => {
                let v = forward(6)?;
                old & !0xf030 | (v & 0xf) << 12 | v & 0x30
            }
        };
        field.copy_from_slice(&new.to_le_bytes()[..3]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patched(old: u32, symbol: u64, place: u64) -> Result<u32, RelocationFailure> {
        let mut field = old.to_le_bytes();
        let kind = from_type(R_XTENSA_SLOT0_OP).unwrap().unwrap();
        kind.apply(&mut field[..3], true, RelocationInfo::plain(), symbol, place)?;
        Ok(u32::from_le_bytes(field))
    }

    /// The linked encodings of GNU ld.
    #[test]
    fn each_instruction_takes_its_operand_where_it_holds_it() {
        assert_eq!(patched(0x00_0021, 0x1000, 0x1103), Ok(0xff_bf21), "l32r a2");
        assert_eq!(patched(0x00_0005, 0x1100, 0x1036), Ok(0x00_0c85), "call0");
        assert_eq!(patched(0x00_0006, 0x1043, 0x103d), Ok(0x00_0086), "j");
        assert_eq!(patched(0x00_af97, 0x1040, 0x102d), Ok(0x0f_af97), "bge");
        assert_eq!(patched(0x00_9fc7, 0x1028, 0x1045), Ok(0xdf_9fc7), "bne, back");
        assert_eq!(patched(0x00_039c, 0x1022, 0x1000), Ok(0x00_e39c), "beqz.n");
    }

    #[test]
    fn the_instruction_says_whether_the_operand_is_code() {
        let refined = |old: u32| from_type(R_XTENSA_SLOT0_OP).unwrap().unwrap().refine(&old.to_le_bytes()[..3], true);
        assert_eq!(refined(0x05), (XtensaRelocation::Operand { code: true }, true));
        assert_eq!(refined(0x06), (XtensaRelocation::Operand { code: true }, false));
        assert_eq!(refined(0x21), (XtensaRelocation::Operand { code: false }, false));
    }

    #[test]
    fn a_literal_ahead_and_a_bundle_are_refused() {
        assert_eq!(patched(0x00_0021, 0x2000, 0x1000), Err(RelocationFailure::OutOfRange));
        assert_eq!(patched(0x00_000e, 0x1010, 0x1000), Err(RelocationFailure::Unsupported));
    }
}
