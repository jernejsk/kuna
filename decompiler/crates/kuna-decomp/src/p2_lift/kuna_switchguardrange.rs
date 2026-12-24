//! Retry exact switch-guard intersections after the candidate domain narrows.

use crate::context::VarnodeId;
use crate::funcdata::Funcdata;
use crate::jumptable::GuardRecord;
use crate::rangeutil::CircleRange;
use kuna_num::opcodes::OpCode;

/// Leave in `range` the values of `vn` that pass the guards.
pub(crate) fn intersect(
    fd: &Funcdata,
    guards: &[GuardRecord],
    vn: VarnodeId,
    range: &mut CircleRange,
) {
    let mut bits_preserved = 0;
    let base_vn = GuardRecord::quasi_copy(fd, vn, &mut bits_preserved);
    for guard in guards {
        if guard.value_match(fd, vn, base_vn, bits_preserved) != 0 {
            let before = range.clone();
            range.intersect(guard.get_range());
            // The nearest guard comes first. One in front of it that rules out the rest is on
            // the only path known so far, behind another table that is not recovered yet.
            if range.is_empty() && !before.is_empty() {
                *range = before;
                break;
            }
        }
    }
    if let Some(shifted) = shifted_guard(fd, guards, vn) {
        range.intersect(&shifted);
    }
}

/// The range that a guard on `x` gives `vn = x >> c`: `cmp $0xbfffffff,%eax; ja` in front of
/// `shr $0x1d,%eax` leaves 0 to 5. Without one the shift itself leaves 0 to 7.
fn shifted_guard(fd: &Funcdata, guards: &[GuardRecord], vn: VarnodeId) -> Option<CircleRange> {
    let op = fd.obank().get(fd.vbank().get(vn)?.get_def()?).filter(|op| op.code() == OpCode::CPUI_INT_RIGHT)?;
    let x = op.get_in(0)?;
    let count = fd.vbank().get(op.get_in(1)?).filter(|vn| vn.is_constant())?.get_offset();
    let size = fd.vbank().get(x)?.get_size();
    if size > 8 || count >= 8 * size as u64 {
        return None;
    }
    let mut bits_preserved = 0;
    let base_vn = GuardRecord::quasi_copy(fd, x, &mut bits_preserved);
    let mut range = CircleRange::new(0, 0, size, 1);
    for guard in guards {
        if guard.value_match(fd, x, base_vn, bits_preserved) != 0 {
            range.intersect(guard.get_range());
        }
    }
    let (low, high) = (range.get_min(), range.get_max());
    if range.is_empty() || count == 0 {
        return None;
    }
    // A range that wraps around says nothing about the upper bits.
    let (low, high) = if range.is_full() || low > high { (0, range.get_mask()) } else { (low, high) };
    Some(CircleRange::new(low >> count, (high >> count) + 1, size, 1))
}
