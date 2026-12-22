//! (kuna) The gap scans of a memory map's Thumb code (P1 code/data partition).
//!
//! An object image's Listing is followed by the Thumb frame scan
//! (`kuna_thumbframes`) and the scan for code pointers in undecoded bytes
//! ([`super::kuna_ptrentry`]). A memory map's raw discovery read pointers only
//! from regions without execute permission, so a function that only a table in
//! `.text` or nothing at all names was missing, and the frame push inside a
//! shrink-wrapped one was listed in place of its start.
//!
//! The scans read a partition of their own, which follows the cases of a
//! `tbb`/`tbh`: the raw one leaves them undecoded, where a case body looks like
//! a function. The gap walk (`aif`) does not run here. A map does not say where
//! `.text` ends, and on one compiled by armcc nearly all it added was literal
//! pools.

use std::collections::BTreeMap;
use std::rc::Rc;

use kuna_base::space::AddrSpace;
use kuna_decomp::architecture::Architecture;

use crate::kuna_imageview::ImageView;
use crate::listing::kuna_rawdiscover::SweepMemo;
use crate::listing::Listing;

/// The partition the scans read, walked from the discovered `entries`.
pub struct MapGaps<'a> {
    arch: &'a Architecture,
    code_space: &'a Rc<AddrSpace>,
    listing: Listing,
}

impl<'a> MapGaps<'a> {
    /// `memo` shares the decodes of the discovery that found `entries`.
    pub fn new(
        arch: &'a Architecture,
        view: &dyn ImageView,
        code_space: &'a Rc<AddrSpace>,
        exec_ranges: &[(u64, u64)],
        entries: &[u64],
        memo: &SweepMemo,
    ) -> Self {
        let translate = arch.translate();
        let _probe = super::arm_gap_probe_scope(translate);
        let listing = Listing::build_raw_with_tables(
            arch, view, translate, code_space, exec_ranges, entries, &memo.decodes(exec_ranges),
        );
        MapGaps { arch, code_space, listing }
    }

    pub fn listing(&self) -> &Listing {
        &self.listing
    }

    /// The `push {..,lr}` starts in the undecoded bytes of `regions` that
    /// `thumb` places in Thumb code.
    pub fn frame_starts(&self, regions: &[(u64, Vec<u8>)], thumb: impl Fn(u64) -> bool) -> Vec<u64> {
        let translate = self.arch.translate();
        let _probe = super::arm_gap_probe_scope(translate);
        let regions = regions.iter().map(|(vma, data)| (*vma, &data[..]));
        let mut starts = super::kuna_thumbframes::seeds_in(
            regions, &self.listing, translate, Rc::clone(self.code_space), self.listing.exec_ranges(),
        );
        starts.retain(|&vma| thumb(vma));
        starts
    }

    /// The Thumb functions that an odd word in the undecoded bytes of `regions`
    /// points at, checked as an object image's are.
    pub fn pointer_starts(&self, regions: &[(u64, Vec<u8>)], thumb: impl Fn(u64) -> bool) -> Vec<u64> {
        let translate = self.arch.translate();
        let _probe = super::arm_gap_probe_scope(translate);
        let exec = self.listing.exec_ranges();
        let mut sites: BTreeMap<u64, (Vec<u64>, Option<u32>)> = BTreeMap::new();
        for (base, data) in regions {
            let skip = (base.wrapping_neg() % 4) as usize;
            for (i, word) in data.get(skip..).unwrap_or_default().chunks_exact(4).enumerate() {
                let word = [word[0], word[1], word[2], word[3]];
                let value = if self.code_space.is_big_endian() { u32::from_be_bytes(word) } else { u32::from_le_bytes(word) };
                let target = u64::from(value & !1);
                if value & 1 == 1 && target >= super::kuna_ptrentry::MIN_SCANNED_POINTER
                    && exec.iter().any(|&(lo, hi)| lo <= target && target < hi) && thumb(target)
                {
                    let slot = base + skip as u64 + 4 * i as u64;
                    sites.entry(target).or_insert_with(|| (Vec::new(), None)).0.push(slot);
                }
            }
        }
        let mut starts: Vec<u64> =
            super::kuna_ptrentry::region_entry_seeds_where(
                &self.listing, translate, Rc::clone(self.code_space), exec, &sites,
                |body| !super::kuna_aifstring::runs_through_text(body, self.arch, self.code_space, exec),
            )
                .into_iter()
                .map(|(target, _)| target)
                .collect();
        super::kuna_aifstring::drop_string_entries(&mut starts, self.arch, self.code_space, exec);
        starts
    }
}
