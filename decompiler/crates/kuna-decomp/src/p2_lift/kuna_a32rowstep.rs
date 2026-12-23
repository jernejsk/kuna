//! (kuna) The step of an A32 computed jump into a row of instructions (P2 jump
//! tables).
//!
//! ARM's `memcpy` enters a row of loads with `add pc, r4, ip`, `ip = r0 & 31`.
//! The mask gives 32 values, but A32 instructions are 4-aligned, so only every
//! fourth value is a jump that can happen; the others were cases inside an
//! instruction. The code relies on `r0` being aligned, which the paths that
//! reach the jump do not always show.

use kuna_base::types::{int4, uintb};

/// The rows looked at: more than one instruction, and no more than a table of
/// instructions an index reaches.
pub(crate) const ROWS: std::ops::RangeInclusive<uintb> = 8..=1024;

/// The first of `targets`, those of consecutive index values, from which on
/// every fourth is a 4-aligned address, when the ones between never are (bit 0
/// states a mode, so a target one above an aligned address is that address).
pub(crate) fn first_row(targets: &[uintb]) -> Option<int4> {
    let aligned = |at: usize| targets[at] & 2 == 0;
    let first = (0..4).find(|&r| (0..targets.len()).all(|at| aligned(at) == ((at + 4 - r) % 4 < 2)))?;
    // Two values lead to one aligned address; the even one is the address itself.
    Some(first as int4)
}

#[cfg(test)]
mod tests {
    use super::first_row;

    #[test]
    fn only_a_row_of_single_steps_has_a_first_aligned_target() {
        let row = |from: u64| (from..from + 16).collect::<Vec<_>>();
        assert_eq!(first_row(&row(0x8000)), Some(0));
        assert_eq!(first_row(&row(0x8001).iter().map(|t| t & !1).collect::<Vec<_>>()), Some(3));
        assert_eq!(first_row(&row(0x8002)), Some(2));
        assert_eq!(first_row(&(0..8).map(|i| 0x8000 + 4 * i).collect::<Vec<_>>()), None);
        assert_eq!(first_row(&(0..8).map(|i| 0x8000 + 2 * i).collect::<Vec<_>>()), None);
    }
}
