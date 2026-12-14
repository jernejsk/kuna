//! (kuna) Cortex-M vector tables whose address the caller states, as a memory
//! map does for a headerless image: the handlers such a table holds, by slot.
//!
//! A stated table needs no signature search. The harvest reuses the ELF
//! oracle's `harvest_vector_slots` loop with the `cortexmvectors` relocation
//! relaxation, so a table that lies above its handlers is not cut short, and
//! bounds an unstated scan to the architectural 512-slot limit.
//!
//! A classic ARM exception table (ARMv4 to ARMv7-A/R) holds instructions, not
//! pointers: [`harvest_arm_table`] decodes its `B` and `LDR PC` slots.

/// The most slots a Cortex-M vector table may hold: the initial stack pointer,
/// 15 system exceptions, and 496 interrupts.
pub const CORTEXM_MAX_SLOTS: u32 = 512;

/// The result of harvesting a caller-stated Cortex-M vector table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HarvestedTable {
    /// Accepted `(slot, target)` pairs in table order.
    pub handlers: Vec<(usize, u64)>,
    /// Number of 4-byte slots consumed by the table, counting word 0.
    pub slots: usize,
}

/// Harvest the Cortex-M vector table whose first word (the initial stack
/// pointer) is `data[0..4]` at `address`. A handler is an odd word whose even
/// target `in_exec` accepts and that does not fall inside the table itself:
/// with `slots`, targets inside `[address, address + slots * 4)` are rejected;
/// without `slots`, targets inside `[address, vma + 4)` (word 0, earlier slots,
/// or the current slot) are rejected.
///
/// Without `slots`, the walk reads up to [`CORTEXM_MAX_SLOTS`] slots within
/// `data` and stops at the first word that is neither zero nor a handler, or
/// where the lowest handler at or above `address` starts. With `slots`, the
/// loop reads that many slots (bounded by `data`), skips non-handler words,
/// and ignores the start-of-code stop; callers validating `slots` against
/// `2..=CORTEXM_MAX_SLOTS` enforce that range before calling.
pub fn harvest_cortexm_table(
    address: u64,
    data: &[u8],
    little_endian: bool,
    in_exec: &dyn Fn(u64) -> bool,
    slots: Option<u32>,
) -> HarvestedTable {
    let (max_slots, fixed_slots) = match slots {
        Some(count) => (count as usize, true),
        None => (CORTEXM_MAX_SLOTS as usize, false),
    };
    let (handlers, consumed) = super::harvest_vector_slot_targets(
        address,
        data,
        little_endian,
        in_exec,
        true,
        max_slots,
        fixed_slots,
        true,
    );
    HarvestedTable {
        handlers,
        slots: consumed,
    }
}

/// The slots of a classic ARM exception table: reset, undefined
/// instruction, SVC, prefetch abort, data abort, reserved, IRQ, FIQ.
pub const ARM_VECTOR_SLOTS: usize = 8;

/// The result of harvesting a caller-stated classic ARM exception table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HarvestedArmTable {
    /// `(slot, target, thumb)` for every slot whose instruction reaches a
    /// handler in executable memory, in slot order; `thumb` when an
    /// `LDR PC` literal has bit 0 set, the handler then starting in Thumb.
    pub handlers: Vec<(usize, u64, bool)>,
    /// The addresses of the literal words `LDR PC, [PC, #imm]` slots read.
    pub literals: Vec<u64>,
}

/// Harvest the classic (pre-Cortex-M) ARM exception table at `address`: eight
/// A32 instructions, each `B <handler>` or `LDR PC, [PC, #±imm]` naming a word
/// that holds the handler's address (bit 0 set: a Thumb handler). The FIQ slot,
/// the last, may hold the handler's first instruction instead, as the
/// architecture allows: an unconditional A32 instruction there is an A32
/// handler at the slot itself. Any other slot branching to itself (`B .`) or
/// holding anything else (a reserved word) seeds nothing. `read_insn` reads a slot in
/// the instruction byte order, `read_data` a literal in the data byte order,
/// each `None` past the bytes.
pub fn harvest_arm_table(
    address: u64,
    read_insn: &dyn Fn(u64) -> Option<u32>,
    read_data: &dyn Fn(u64) -> Option<u32>,
    in_exec: &dyn Fn(u64) -> bool,
) -> HarvestedArmTable {
    let mut out = HarvestedArmTable::default();
    for slot in 0..ARM_VECTOR_SLOTS {
        let at = address + slot as u64 * 4;
        let Some(word) = read_insn(at) else { break };
        let pc = at.wrapping_add(8);
        let target = if word & 0xff00_0000 == 0xea00_0000 {
            let offset = i64::from((word << 8) as i32 >> 6);
            let target = pc.wrapping_add_signed(offset) & 0xffff_ffff;
            (target != at).then_some((target, false))
        } else if word & 0xff7f_f000 == 0xe51f_f000 {
            let imm = u64::from(word & 0xfff);
            let literal = if word & 0x0080_0000 != 0 { pc.wrapping_add(imm) } else { pc.wrapping_sub(imm) };
            let Some(value) = read_data(literal) else { continue };
            out.literals.push(literal);
            let value = u64::from(value);
            match value & 3 {
                0 => Some((value, false)),
                1 | 3 => Some((value & !1, true)),
                _ => None,
            }
        } else if slot == ARM_VECTOR_SLOTS - 1 && word >> 28 == 0xe && word & 0x0e00_0000 != 0x0a00_0000 {
            // FIQ code in place: anything unconditional but a branch.
            Some((at, false))
        } else {
            None
        };
        if let Some((target, thumb)) = target.filter(|&(target, _)| in_exec(target)) {
            out.handlers.push((slot, target, thumb));
        }
    }
    out
}

/// The handler name of classic ARM exception `slot` (CMSIS-Core(A) style).
pub fn arm_exception_name(slot: usize) -> Option<&'static str> {
    Some(match slot {
        0 => "Reset_Handler",
        1 => "Undef_Handler",
        2 => "SVC_Handler",
        3 => "PAbt_Handler",
        4 => "DAbt_Handler",
        6 => "IRQ_Handler",
        7 => "FIQ_Handler",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table_le(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    fn table_be(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_be_bytes()).collect()
    }

    fn in_flash(target: u64) -> bool {
        (0x0800_0000..0x0800_1000).contains(&target)
    }

    #[test]
    fn a_stated_count_reads_exactly_that_many_slots() {
        let data = table_le(&[
            0x2000_4000,
            0x0800_0101,
            0x1234_5678,
            0x0800_0111,
            0x0800_0121,
        ]);
        let all = harvest_cortexm_table(0x0800_0000, &data, true, &in_flash, None);
        assert_eq!(all.handlers, vec![(1, 0x0800_0100)]);
        assert_eq!(all.slots, 2);

        let four = harvest_cortexm_table(0x0800_0000, &data, true, &in_flash, Some(4));
        assert_eq!(four.handlers, vec![(1, 0x0800_0100), (3, 0x0800_0110)]);
        assert_eq!(four.slots, 4);
    }

    #[test]
    fn a_table_above_its_handlers_is_not_cut_short() {
        let data = table_le(&[0x2000_4000, 0x0800_0101, 0, 0x0800_0111]);
        let table = harvest_cortexm_table(0x0800_0800, &data, true, &in_flash, None);
        assert_eq!(table.handlers, vec![(1, 0x0800_0100), (3, 0x0800_0110)]);
        assert_eq!(table.slots, 4);
    }

    #[test]
    fn mixed_below_and_above_handlers_still_stop_at_code_after_table() {
        let data = table_le(&[
            0x2000_4000,
            0x0800_0101,
            0x0800_0811,
            0,
            0x0800_0821,
        ]);
        let table = harvest_cortexm_table(0x0800_0800, &data, true, &in_flash, None);
        assert_eq!(table.handlers, vec![(1, 0x0800_0100), (2, 0x0800_0810)]);
        assert_eq!(table.slots, 4);
    }

    #[test]
    fn intra_table_targets_past_header_are_rejected() {
        let data = table_le(&[
            0x2000_4000,
            0x0800_0101,
            0x0800_0009,
            0x0800_0011,
            0x0800_0111,
        ]);
        let unstated = harvest_cortexm_table(0x0800_0000, &data, true, &in_flash, None);
        assert_eq!(unstated.handlers, vec![(1, 0x0800_0100)]);
        assert_eq!(unstated.slots, 2);

        let stated = harvest_cortexm_table(0x0800_0000, &data, true, &in_flash, Some(5));
        assert_eq!(stated.handlers, vec![(1, 0x0800_0100), (4, 0x0800_0110)]);
        assert_eq!(stated.slots, 5);
    }

    #[test]
    fn boundary_slot_counts_two_and_max_work() {
        let mut words = vec![0x2000_4000u32];
        words.resize(CORTEXM_MAX_SLOTS as usize + 8, 0x0800_0f01);
        let data = table_le(&words);

        let two = harvest_cortexm_table(0x0800_0000, &data, true, &in_flash, Some(2));
        assert_eq!(two.handlers, vec![(1, 0x0800_0f00)]);
        assert_eq!(two.slots, 2);

        let unstated = harvest_cortexm_table(0x0800_0000, &data, true, &in_flash, None);
        assert_eq!(unstated.handlers.len(), CORTEXM_MAX_SLOTS as usize - 1);
        assert_eq!(unstated.slots, CORTEXM_MAX_SLOTS as usize);

        let max = harvest_cortexm_table(
            0x0800_0000,
            &data,
            true,
            &in_flash,
            Some(CORTEXM_MAX_SLOTS),
        );
        assert_eq!(max.handlers.len(), CORTEXM_MAX_SLOTS as usize - 1);
        assert_eq!(max.slots, CORTEXM_MAX_SLOTS as usize);
    }

    #[test]
    fn big_endian_words_are_decoded_in_big_endian_order() {
        let data = table_be(&[0x2000_4000, 0x0800_0101, 0, 0x0800_0111]);
        let table = harvest_cortexm_table(0x0800_0000, &data, false, &in_flash, None);
        assert_eq!(table.handlers, vec![(1, 0x0800_0100), (3, 0x0800_0110)]);
    }

    #[test]
    fn zero_based_table_stops_at_lowest_handler_and_rejects_header_pointers() {
        let in_zero_flash = |target: u64| target < 0x100;
        let data = table_le(&[
            0x2000_4000,
            0x0000_0011,
            0x0000_0015,
            0,
            0x0000_0019,
        ]);
        let table = harvest_cortexm_table(0, &data, true, &in_zero_flash, None);
        assert_eq!(table.handlers, vec![(1, 0x10), (2, 0x14)]);
        assert_eq!(table.slots, 4);

        let bad_reset = table_le(&[0x2000_4000, 0x0000_0001, 0x0000_0015]);
        assert!(harvest_cortexm_table(0, &bad_reset, true, &in_zero_flash, None)
            .handlers
            .is_empty());

        let flag_slot = table_le(&[0x2000_4000, 0x0000_0021, 0x0000_0001, 0x0000_0025]);
        let unstated = harvest_cortexm_table(0, &flag_slot, true, &in_zero_flash, None);
        assert_eq!(unstated.handlers, vec![(1, 0x20)]);
        assert_eq!(unstated.slots, 2);
        let stated = harvest_cortexm_table(0, &flag_slot, true, &in_zero_flash, Some(4));
        assert_eq!(stated.handlers, vec![(1, 0x20), (3, 0x24)]);
    }

    #[test]
    fn truncated_and_invalid_slot1_inputs_do_not_panic() {
        let short = [0u8; 7];
        assert!(harvest_cortexm_table(0x0800_0000, &short, true, &in_flash, None)
            .handlers
            .is_empty());
        assert!(harvest_cortexm_table(0x0800_0000, &short, true, &in_flash, Some(2))
            .handlers
            .is_empty());

        for bad_slot1 in [0u32, 0x0800_0100, 0x2000_0101] {
            let data = table_le(&[0x2000_4000, bad_slot1, 0x0800_0101]);
            let table = harvest_cortexm_table(0x0800_0000, &data, true, &in_flash, None);
            assert_ne!(table.handlers.first().map(|&(slot, _)| slot), Some(1));
        }
    }

    #[test]
    fn classic_arm_table_branches_and_literals_in_either_mode() {
        // 0x0: b 0x100; ldr pc,[pc,#0x18] (0x24); b .; ldr pc,[pc,#0x18] (0x2c, Thumb);
        // b 0x100; nop; ldr pc,[pc,#0x10] (0x30); subs pc,lr,#4 (FIQ in place, an A32
        // handler at the slot).
        let words: [u32; 13] = [
            0xea00_003e, 0xe59f_f018, 0xeaff_fffe, 0xe59f_f018, 0xea00_003a, 0xe1a0_0000,
            0xe59f_f010, 0xe25e_f004, 0x0000_0000, 0x0000_0200, 0x0000_0000, 0x0000_0301,
            0x0000_0402,
        ];
        let read = |at: u64| words.get((at / 4) as usize).copied();
        let got = harvest_arm_table(0, &read, &read, &|t| t < 0x1000);
        assert_eq!(
            got.handlers,
            vec![(0, 0x100, false), (1, 0x200, false), (3, 0x300, true), (4, 0x100, false), (7, 0x1c, false)]
        );
        assert_eq!(got.literals, vec![0x24, 0x2c, 0x30]);
        // A literal is read in the data byte order, a slot in the instruction one.
        let swapped = |at: u64| read(at).map(u32::swap_bytes);
        let be8 = harvest_arm_table(0, &read, &|at| swapped(at).map(u32::swap_bytes), &|t| t < 0x1000);
        assert_eq!(be8, got);
        assert!(harvest_arm_table(0, &swapped, &read, &|t| t < 0x1000).handlers.is_empty());
    }
}
