//! (kuna `poolconst`) A literal pool word of a raw ARM32 image is its value.
//!
//! ARM code keeps the constants an instruction cannot hold in pools beside it and
//! loads them PC-relatively, so the address of a peripheral register is a word in
//! the image. In an object file the word lies in read-only `.text` and folds. A
//! raw image is one region that states no permission, and everything it touches
//! printed through an unnamed global:
//!
//! ```text
//!   *(unsigned int *)(v27 + dat_8110) = v1;     *(unsigned int *)(v27 + 0x40021058) = v1;
//! ```
//!
//! A compiler has one use for a PC-relative load: it reads a variable through the
//! variable's address, which is itself a pool word. Hand-written code can keep a
//! variable beside itself, and the image shows it: a PC-relative store to the word,
//! an `adr` to it or to the block it lies in, or its address in another word.
//! [`PoolWords::scan`] finds those once per image and they stay loads.

use std::collections::BTreeSet;
use std::rc::Rc;

use kuna_base::address::Address;
use kuna_base::error::KunaResult;
use kuna_num::opcodes::OpCode;

use crate::architecture::Architecture;
use crate::context::OpId;
use crate::funcdata::Funcdata;

/// How far past an `adr` target the block it names is taken to reach.
const ADR_BLOCK: u64 = 64;

/// The words of a raw image that code may write.
#[derive(Debug, Default, Clone)]
pub struct PoolWords {
    /// Addresses something stores to or takes the address of.
    written: BTreeSet<u64>,
    /// Starts of blocks an `adr` names.
    blocks: BTreeSet<u64>,
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// `base` plus or minus `offset`, by the `U` bit of `insn`.
fn displaced(base: u64, insn: u32, offset: u32) -> u64 {
    let offset = u64::from(offset);
    (if insn >> 23 & 1 != 0 { base.wrapping_add(offset) } else { base.wrapping_sub(offset) }) & 0xffff_ffff
}

/// The value of an A32 modified immediate.
fn a32_immediate(insn: u32) -> u32 {
    (insn & 0xff).rotate_right((insn >> 8 & 0xf) * 2)
}

impl PoolWords {
    /// Read the little-endian code `regions`, each `(address, bytes)`.
    pub fn scan(regions: &[(u64, Vec<u8>)]) -> Self {
        let mut found = Self::default();
        let inside = |vma: u64| regions.iter().any(|(lo, bytes)| (*lo..*lo + bytes.len() as u64).contains(&vma));
        for (lo, bytes) in regions {
            let skip = (lo.wrapping_neg() & 3) as usize;
            for (at, chunk) in bytes.get(skip..).unwrap_or(&[]).chunks_exact(4).enumerate() {
                let (vma, insn) = (lo + skip as u64 + at as u64 * 4, word(chunk));
                if inside(insn.into()) {
                    found.written.insert(insn.into());
                }
                if insn >> 28 == 0xf {
                    continue;
                }
                let pc = vma + 8;
                if insn & 0x0f3f_0000 == 0x050f_0000 {
                    found.written.insert(displaced(pc, insn, insn & 0xfff)); // str rX,[pc,#n]
                } else if insn & 0x0fff_0000 == 0x028f_0000 {
                    found.blocks.insert(displaced(pc, 1 << 23, a32_immediate(insn))); // adr
                } else if insn & 0x0fff_0000 == 0x024f_0000 {
                    found.blocks.insert(displaced(pc, 0, a32_immediate(insn)));
                }
            }
        }
        found
    }

    fn may_change(&self, vma: u64, size: u64) -> bool {
        self.written.range(vma..vma + size).next().is_some()
            || self.blocks.range(vma.saturating_sub(ADR_BLOCK - 1)..vma + size).next().is_some()
    }
}

/// The `(address, size)` the literal load at `vma` reads, decoded as Thumb or A32.
fn literal_load(vma: u64, bytes: [u8; 4], thumb: bool) -> Option<(u64, u64)> {
    let a32 = word(&bytes);
    if !thumb {
        let pc = vma + 8;
        return match a32 {
            _ if a32 >> 28 == 0xf => None,
            _ if a32 & 0x0f7f_0000 == 0x051f_0000 => Some((displaced(pc, a32, a32 & 0xfff), 4)),
            _ if a32 & 0x0f3f_0e00 == 0x0d1f_0a00 => {
                Some((displaced(pc, a32, (a32 & 0xff) * 4), if a32 & 0x100 != 0 { 8 } else { 4 })) // vldr
            }
            _ if a32 & 0x0f7f_00f0 == 0x014f_00d0 => Some((displaced(pc, a32, a32 >> 4 & 0xf0 | a32 & 0xf), 8)), // ldrd
            _ => None,
        };
    }
    let pc = (vma + 4) & !3;
    let (first, second) = (a32 & 0xffff, a32 >> 16);
    match first {
        _ if first & 0xf800 == 0x4800 => Some((pc + u64::from(first & 0xff) * 4, 4)),
        _ if first & 0xff7f == 0xf85f => Some((displaced(pc, first << 16, second & 0xfff), 4)),
        _ if first & 0xff3f == 0xed1f && second & 0x0e00 == 0x0a00 => {
            Some((displaced(pc, first << 16, (second & 0xff) * 4), if second & 0x100 != 0 { 8 } else { 4 }))
        }
        _ => None,
    }
}

/// Replace what each literal load of `fd` reads by the word in the image. The
/// instruction itself says the address, which may still be in a temporary here.
pub(crate) fn fold(arch: &Architecture, fd: &mut Funcdata) -> KunaResult<()> {
    let Some(pool) = arch.kuna_pool_words.as_ref().filter(|_| arch.pool_const) else { return Ok(()) };
    let Some(space) = arch.manage().get_default_code_space() else { return Ok(()) };
    let loader = arch.translate().loader_rc();
    // A32 loads through a temporary; a Thumb load reads the word directly.
    let loads: Vec<OpId> = fd
        .obank()
        .iter_all()
        .map(|(_, id)| id)
        .filter(|&id| fd.obank().get(id).is_some_and(|op| matches!(op.code(), OpCode::CPUI_LOAD | OpCode::CPUI_COPY)))
        .collect();
    let mut folds: Vec<(OpId, i32, u64)> = Vec::new();
    for id in loads {
        let Some(op) = fd.obank().get(id) else { continue };
        let direct = (op.code() == OpCode::CPUI_COPY).then(|| op.get_in(0).and_then(|vn| fd.vbank().get(vn))).flatten();
        if op.code() == OpCode::CPUI_COPY && direct.is_none_or(|vn| vn.get_space().get_index() != space.get_index()) {
            continue;
        }
        let Some(size) = op.get_out().and_then(|vn| fd.vbank().get(vn)).map(|vn| vn.get_size()) else { continue };
        let at = op.get_addr();
        let mut insn = [0u8; 4];
        // The last halfword of a region has nothing behind it.
        if loader.borrow_mut().load_fill(&mut insn, at).is_err() && loader.borrow_mut().load_fill(&mut insn[..2], at).is_err() {
            continue;
        }
        let thumb = arch.with_context_db(|db| db.get_variable_value(b"TMode", at).ok()) == Some(1);
        let Some((vma, span)) = literal_load(at.get_offset(), insn, thumb) else { continue };
        let mut value = [0u8; 8];
        let place = Address::new(Rc::clone(space), vma);
        if size as u64 == span
            && direct.is_none_or(|vn| vn.get_offset() == vma)
            && !pool.may_change(vma, span)
            && loader.borrow_mut().load_fill(&mut value[..span as usize], &place).is_ok()
        {
            folds.push((id, size, u64::from_le_bytes(value)));
        }
    }
    for (id, size, value) in folds {
        let constant = fd.new_constant(size, value);
        if fd.obank().get(id).is_some_and(|op| op.num_input() > 1) {
            fd.op_remove_input(id, 1);
        }
        fd.op_set_opcode(id, crate::typeop::seam_type_op_for(OpCode::CPUI_COPY));
        fd.op_set_input(id, constant, 0)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(words: &[u32]) -> Vec<(u64, Vec<u8>)> {
        vec![(0x8000, words.iter().flat_map(|w| w.to_le_bytes()).collect())]
    }

    #[test]
    fn each_encoding_names_its_word() {
        let load = |vma, insn: u32, thumb| literal_load(vma, insn.to_le_bytes(), thumb);
        // ldr r0,[pc,#4]; ldr r0,[pc,#-4]; vldr d0,[pc,#8]; vldr s0,[pc,#8]; ldrd r0,r1,[pc,#8]
        assert_eq!(load(0x8000, 0xe59f_0004, false), Some((0x800c, 4)));
        assert_eq!(load(0x8000, 0xe51f_0004, false), Some((0x8004, 4)));
        assert_eq!(load(0x8000, 0xed9f_0b02, false), Some((0x8010, 8)));
        assert_eq!(load(0x8000, 0xed9f_0a02, false), Some((0x8010, 4)));
        assert_eq!(load(0x8000, 0xe1cf_00d8, false), Some((0x8010, 8)));
        // Thumb ldr r1,[pc,#8] at a halfword address, and ldr.w r1,[pc,#8]
        assert_eq!(load(0x8002, 0x4902, true), Some((0x800c, 4)));
        assert_eq!(load(0x8002, 0x1008_f8df, true), Some((0x800c, 4)));
        // The other mode's bytes, str r0,[pc,#4] and ldr r0,[r1,#4]
        assert_eq!(load(0x8000, 0xe59f_0004, true), None);
        assert_eq!(load(0x8000, 0xe58f_0004, false), None);
        assert_eq!(load(0x8000, 0xe591_0004, false), None);
    }

    #[test]
    fn a_word_the_image_can_write_is_no_constant() {
        // str r0,[pc,#4] -> 0x800c; adr r1,0x8050 at 0x8004; a word naming 0x8010
        let pool = PoolWords::scan(&image(&[0xe58f_0004, 0xe28f_1044, 0x0000_8010, 0, 0, 0]));
        assert!(pool.may_change(0x800c, 4) && pool.may_change(0x8010, 4));
        assert!(pool.may_change(0x8050, 4) && pool.may_change(0x808c, 4));
        assert!(!pool.may_change(0x8014, 4) && !pool.may_change(0x8090, 4) && !pool.may_change(0x804c, 4));
    }
}
