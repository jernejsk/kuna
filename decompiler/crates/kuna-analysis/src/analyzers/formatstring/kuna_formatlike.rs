//! (kuna `formatstring`) Format functions that no symbol names.
//!
//! Firmware has its own `printf`, and a raw image has no name for it. Two facts give it
//! away. A variadic ARM function first saves the argument registers after its last named
//! parameter next to the arguments on the stack, `push {r0,r1,r2,r3}`, so that `va_arg`
//! walks them as one array. And its callers pass a literal with conversions in one
//! argument register, each time a string and never another constant.
//!
//! With both, the calls are typed like those of `printf`: the literal says how many
//! arguments a call has, where the registers alone cannot. A value that the caller uses
//! again is dropped from the list otherwise, and a register that an earlier call left
//! behind is added to it.

use std::collections::HashSet;

use kuna_base::address::Address;
use kuna_decomp::architecture::Architecture;

use super::kuna_fmtstatic::{unnamed_callees, Source};
use crate::listing::Listing;
use crate::pass::{AnalysisCtx, AnalysisOutput, AnalysisPass, Phase};

/// Records the unnamed format functions; the decompile step corrects their calls.
pub struct FormatLikePass;

impl AnalysisPass for FormatLikePass {
    fn phase(&self) -> Phase {
        Phase::P1
    }

    fn id(&self) -> &'static str {
        "formatlike"
    }

    fn run(&self, ctx: &AnalysisCtx) -> AnalysisOutput {
        let mut out = AnalysisOutput::default();
        let Some(listing) = ctx.listing.filter(|listing| listing.has_refs()) else { return out };
        let mut known: HashSet<u64> =
            crate::protos::resolved_import_addrs(ctx.file, ctx.bytes).into_iter().map(|(_, addr)| addr).collect();
        known.extend(listing.library_names().iter().map(|(addr, _)| *addr));
        let constant = |vma, len| super::kuna_fmtstatic::in_readonly_section(ctx.file, vma, len);
        let src = Source { arch: ctx.arch, constant: &constant };
        out.format_functions = unnamed_callees(&src, listing, &known).unwrap_or_default();
        out
    }
}

/// [`FormatLikePass`] for an image without an object file: `entries` are the functions
/// found in `exec_ranges`, and `constant` answers for the bytes nothing writes.
pub fn find_raw(
    arch: &Architecture,
    view: &dyn crate::kuna_imageview::ImageView,
    code_space: &std::rc::Rc<kuna_base::space::AddrSpace>,
    exec_ranges: &[(u64, u64)],
    entries: &[u64],
    memo: &crate::listing::kuna_rawdiscover::SweepMemo,
    constant: &dyn Fn(u64, u64) -> bool,
) -> Vec<(u64, usize)> {
    let listing = Listing::build_raw_with_tables(
        arch, view, arch.translate(), code_space, exec_ranges, entries, &memo.decodes(exec_ranges),
    );
    unnamed_callees(&Source { arch, constant }, &listing, &HashSet::new()).unwrap_or_default()
}

/// The argument registers of the base AAPCS.
const REGISTERS: u32 = 4;

/// How many call sites have to pass a literal with conversions.
const MIN_FORMATS: usize = 2;

/// The first argument register that the function at `entry` saves for `va_arg`.
fn saved_from(arch: &Architecture, entry: u64, length: u64) -> Option<u32> {
    let space = std::rc::Rc::clone(arch.manage().get_default_code_space()?);
    let word = arch.read_loadimage_value(&Address::new(space, entry), length as i32).ok()? as u32;
    // push {..} in Thumb, stmdb sp!,{..} in ARM and, halfwords swapped, in Thumb-2.
    let mask = match length {
        2 if word & 0xff00 == 0xb400 => word & 0xff,
        4 if word & 0xffff_0000 == 0xe92d_0000 => word & 0xffff,
        4 if word & 0xffff == 0xe92d => word >> 16,
        _ => return None,
    };
    let first = mask.trailing_zeros();
    (mask != 0 && first < REGISTERS && mask == 0xf & (0xf << first)).then_some(first)
}

/// Does `text` read as a message, with nothing a program would not print?
fn printable(text: &str) -> bool {
    text.chars().all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t' | '\x1b' | '\x07' | '\x08'))
}

/// The variadic functions of the image that are not in `known`, each with the index of
/// its format parameter. `literal` reads the string that a call site passes in a
/// parameter, `None` for no constant and `Some(None)` for one that points at no string.
pub(super) fn find(
    arch: &Architecture,
    listing: &Listing,
    known: &dyn Fn(u64) -> bool,
    literal: &mut dyn FnMut(u64, usize) -> Option<Option<String>>,
) -> Vec<(u64, usize)> {
    let mut found = Vec::new();
    for (&entry, _) in listing.functions() {
        let Some(length) = listing.instruction_at(entry).map(|insn| u64::from(insn.len)) else { continue };
        let Some(first) = saved_from(arch, entry, length).filter(|_| !known(entry)) else { continue };
        let sites: Vec<u64> = listing
            .refs_to(entry)
            .iter()
            .filter(|edge| edge.kind == crate::listing::RefKind::Call)
            .map(|edge| edge.from)
            .collect();
        // The format is the last named parameter, which some compilers save as well.
        let first = first as usize;
        let format = [first.checked_sub(1), Some(first)].into_iter().flatten().find(|&slot| {
            let mut formats = std::collections::BTreeSet::new();
            let strings = sites.iter().filter_map(|&site| literal(site, slot)).all(|text| {
                let Some(text) = text.filter(|text| printable(text)) else { return false };
                if !super::parse_output_types(&text).is_empty() {
                    formats.insert(text);
                }
                true
            });
            strings && formats.len() >= MIN_FORMATS
        });
        if let Some(slot) = format {
            found.push((entry, slot));
        }
    }
    found
}
