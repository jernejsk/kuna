//! (kuna) `ptrentry` — pointer-referenced ARM function entries (P1 code/data
//! partition, ARM discovery Stage 3b).
//!
//! Step 2 of the ARM entry-recall sequence (`[PROPOSAL]` PR #239). That proposal
//! measured **2,026 of 2,061 live recall misses as function-entry granularity on
//! embedded ARM Cortex-M**, and found that its single largest sub-class — 1,671
//! addresses, 56.8% of the whole gap — is reachable only through a code-pointer
//! word that the shipped Stage-3 scan
//! ([`super::code_pointer_table_seeds`]) *already finds and then throws away*.
//!
//! # What the shipped Stage-3 scan rejects, and why it is wrong to
//!
//! Stage 3 accepts a code pointer's target only if it (a) lands in an undefined
//! gap, (b) opens with a stack-frame prologue
//! ([`super::is_thumb_function_prologue`]) and (c) disassembles into a
//! `check_valid_subroutine` of **more than two instructions**
//! (`MIN_SUBROUTINE_INSNS`). Predicates (b) and (c) reject 1,632 of the 1,671
//! missed addresses, because on this corpus
//!
//! * **93.3% of the missed entries have no canonical Thumb frame prologue** — a
//!   leaf callback establishes no frame at all, and
//! * **41% are ≤ 8-byte leaves** — `movs r0,#0 ; bx lr`, `mov r0,r2 ; bx lr`, or a
//!   bare `bx lr`. A one-instruction `bx lr` IS a valid Cortex-M exception handler
//!   (`nuttx`'s `devnull_read`, cleanflight's three distinct `NMI_Handler` /
//!   `PendSV_Handler` / `DebugMon_Handler` stubs), and every rival decompiler
//!   recovers them.
//!
//! Simply deleting the two predicates is measured and **not shippable**: 560 new
//! entries at 62% ground truth, 117 of them (21%) splitting a real function body.
//! decbench scores per ground-truth function, so those splits cost nothing on the
//! benchmark and everything in real use. The design work is therefore entirely the
//! precision model, and this module is that model.
//!
//! # The precision model: containment, not shape
//!
//! The 21% mid-body splits are dominated by `ldr pc,[pc,r]`-style **switch
//! tables**, whose slots point *into* the very function that holds the table.
//! Two containment facts separate them from a real vtable / fops struct / ISR
//! table, and between them they are decisive (measured over 3,462 validated
//! candidates on the 48-binary Cortex-M corpus):
//!
//! | guard | candidates | ground truth | splits a real body |
//! |---|---|---|---|
//! | validated candidates | 3,462 | 2,009 (58.0%) | 1,261 |
//! | + no site shares the target's function | 2,184 | 1,997 (91.4%) | 8 |
//! | + no site is instruction bytes | 2,143 | 1,992 (**93.0%**) | **0** |
//!
//! 1. **[`Guard::SameFunction`]** — reject a target when any pointer word that
//!    references it falls in the same discovered kuna function as the target
//!    itself. This is the switch table exactly: table and cases share a body. It
//!    removes 1,253 of the 1,261 splits and costs 12 ground-truth entries.
//! 2. **[`Guard::SiteIsInstruction`]** — reject a target when any referencing word
//!    overlaps a decoded instruction. Such a "pointer" is an instruction's operand
//!    bytes read four-aligned, not a table slot. It removes the remaining 8 splits
//!    and costs 5 ground-truth entries.
//!
//! This is the kuna form of the guard Ghidra draws between
//! `OperandReferenceAnalyzer` (creates functions, from **instruction operands**)
//! and `DataOperandReferenceAnalyzer`, which overrides `createFunctions` to a
//! no-op — *"don't ever create a function from a data pointer"*. kuna cannot use
//! Ghidra's version directly: the Listing tier records only control-flow
//! references (`RefKind::Call`/`Code`; the design leaves the data kinds
//! unpopulated), so "which instruction loaded this word" is not available. The
//! containment pair recovers the same discrimination from the code/data partition
//! the walk already leaves behind.
//!
//! **Table-run corroboration was measured and is dominated.** The proposal's other
//! candidate guard — require a run of ≥ 2 consecutive stride-4 code-pointer words
//! — was implemented and measured on the same candidates: it removes only 3 of the
//! 8 splits the two containment guards do not, and costs **196 ground-truth
//! entries** (1,796 vs 1,992). The switch tables it was meant to catch are runs
//! themselves, so a run test cannot separate them; the lone in-`.text` pointers it
//! rejects are ordinary `ldr rN,=func` literal-pool constants. It is therefore not
//! part of the shipped predicate — see `docs/features/ptrentry/analysis.md` §3.
//!
//! # Terminating-routine validity replaces the length floor
//!
//! [`check_terminating_routine`] is `check_valid_subroutine` **without
//! `MIN_SUBROUTINE_INSNS`**: follow the speculatively-decoded flow from the
//! target, reject an undecodable byte, a flow that leaves the executable image, or
//! an escape into another undecoded region, and require the walk to reach a clean
//! `RET` / computed jump (or a call into already-discovered code) inside the
//! `MAX_FOLLOW_INSNS` bound. A single `bx lr` passes; a random data word that
//! happens to decode does not. The slot an A32 `add pc,pc,...` dispatch skips is
//! refused before the decode ([`Guard::DispatchSlot`]).
//!
//! # Wiring: entry facts only, deliberately not walk seeds
//!
//! The accepted targets are emitted as an additive `entries` fact stream and are
//! **not** fed back into the recursive-descent walk, even though the shipped
//! Stages 2 and 3 do re-seed it. Both wirings were built and measured (analysis
//! §5): re-seeding gains 13 more ground-truth entries but drops 734 already
//! -recovered ones (15 of them ground truth) and splits 974 real function bodies,
//! taking precision from 95.2% to 59.5%. The mechanism is the one step 1
//! (`cortexmvectors`) traced —
//! `listing/walk.rs` treats an unconditional `B` as same-function flow, so seeding
//! a two-instruction ISR stub that tail-calls a shared handler makes the walk
//! absorb that handler, whose own entry then fails the `is_undefined` guard here
//! and in the AIF gap scan. That is proposal step 3's tail-call split, which has
//! not shipped. Until it does, the additive wiring is strictly better on every
//! axis, and it makes **"this option never removes an entry" a property of the
//! wiring rather than of a heuristic**.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use kuna_base::space::AddrSpace;
use kuna_sleigh::translate::Translate;

use crate::listing::{CodeUnit, FlowKind, Insn, Listing};

use super::{GapDecoder, MAX_FOLLOW_INSNS};

/// Why a pointer-referenced candidate was rejected (the measured precision model;
/// see the module docs for the per-guard contribution).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Guard {
    /// The target is not in an undefined gap, or is inside a routine an earlier
    /// candidate already claimed.
    NotUndefined,
    /// A referencing word overlaps a decoded instruction — it is operand bytes
    /// read four-aligned, not a table slot.
    SiteIsInstruction,
    /// A referencing word lies in the same discovered function as the target — the
    /// `ldr pc,[pc,r]` switch-table shape, whose slots point into their own body.
    SameFunction,
    /// The speculative decode is not a terminating routine.
    NotTerminating,
    /// The target is the word an A32 `add pc,pc,...` dispatch skips. The PC
    /// reads 8 bytes past the dispatch, so nothing jumps to that slot.
    DispatchSlot,
}

/// Every 4-byte-aligned Thumb code-pointer word in the object's allocated
/// sections, as `target -> referencing site VMAs` (address-ordered).
///
/// A word qualifies when bit 0 is set (the Thumb bit) and the masked value points
/// into an executable range. Scanning *all* allocated sections — not just the
/// non-executable ones — is what reaches the literal pools and vector tables that
/// bare-metal firmware links inside `.text`.
pub(crate) fn code_pointer_sites(
    file: &object::File,
    exec_ranges: &[(u64, u64)],
) -> BTreeMap<u64, Vec<u64>> {
    use object::read::{Object, ObjectSection};
    let little = file.is_little_endian();
    let in_exec = |vma: u64| exec_ranges.iter().any(|&(lo, hi)| vma >= lo && vma < hi);

    let mut out: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for sec in file.sections() {
        let sec_addr = sec.address();
        if sec_addr == 0 || !may_hold_code_pointers(&sec) {
            continue;
        }
        let Ok(data) = sec.data() else { continue };
        let mut off = (4 - (sec_addr as usize & 3)) & 3;
        while off + 4 <= data.len() {
            let w = if little {
                u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
            } else {
                u32::from_be_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
            } as u64;
            if (w & 1) != 0 && in_exec(w & !1) {
                out.entry(w & !1).or_default().push(sec_addr + off as u64);
            }
            off += 4;
        }
    }
    out
}

/// Whether a section's words can be code pointers: not a relocation, symbol,
/// string, hash, version or dynamic table, a note or an uninitialised section.
/// Their words are offsets, sizes and packed indices; an `R_ARM_GLOB_DAT`
/// `r_info` word `(sym << 8) | 0x15` is odd and can land in `.text`.
pub(crate) fn may_hold_code_pointers(sec: &object::Section) -> bool {
    use object::read::ObjectSection;
    use object::SectionKind;
    match sec.kind() {
        SectionKind::Metadata
        | SectionKind::Note
        | SectionKind::Debug
        | SectionKind::DebugString
        | SectionKind::Linker
        | SectionKind::UninitializedData
        | SectionKind::UninitializedTls
        | SectionKind::Common => false,
        SectionKind::Elf(sh_type) => !matches!(
            sh_type,
            object::elf::SHT_GNU_HASH
                | object::elf::SHT_GNU_VERSYM
                | object::elf::SHT_GNU_VERDEF
                | object::elf::SHT_GNU_VERNEED
                | object::elf::SHT_GNU_ATTRIBUTES
                | object::elf::SHT_ARM_ATTRIBUTES
                | object::elf::SHT_ARM_EXIDX
        ),
        _ => true,
    }
}

/// The whole acceptance predicate for one candidate: the accepted routine's body
/// VMAs, or the [`Guard`] that rejected it.
fn probe_target(
    decoder: &mut GapDecoder,
    listing: &Listing,
    claimed: &BTreeSet<u64>,
    target: u64,
    sites: &[u64],
    escape_ok: bool,
    data_slots: bool,
) -> Result<BTreeSet<u64>, Guard> {
    if !listing.is_undefined(target) || claimed.contains(&target) {
        return Err(Guard::NotUndefined);
    }
    if follows_pc_dispatch(listing, target) {
        return Err(Guard::DispatchSlot);
    }
    // `data_slots`: the caller vetted each site (i386 PE), and a slot outside the
    // executable ranges is in no function's body, though the entry-ordered
    // lookup names the last function before it.
    let target_fn = listing.function_containing(target).map(|f| f.entry);
    for &site in sites.iter().filter(|_| !data_slots) {
        if matches!(listing.code_unit_at(site), CodeUnit::Instruction(_)) {
            return Err(Guard::SiteIsInstruction);
        }
        if let (Some(a), Some(b)) = (listing.function_containing(site).map(|f| f.entry), target_fn) {
            if a == b {
                return Err(Guard::SameFunction);
            }
        }
    }
    let gap_hi = listing.next_instruction_start_after(target).unwrap_or(u64::MAX);
    check_terminating_routine(decoder, listing, target, gap_hi, escape_ok).ok_or(Guard::NotTerminating)
}

/// Whether `target` is the slot right after an unconditional A32 `add pc,pc,...`.
fn follows_pc_dispatch(listing: &Listing, target: u64) -> bool {
    let Some(insn) = target.checked_sub(4).and_then(|at| listing.instruction_at(at)) else {
        return false;
    };
    insn.len == 4
        && insn.fall_through.is_none()
        && insn.flow.is_computed
        && insn.flow.is_jump
        && insn.mnemonic.eq_ignore_ascii_case("add")
        && insn.operands.to_ascii_lowercase().starts_with("pc,pc,")
}

/// [`super::check_valid_subroutine`] **without the `MIN_SUBROUTINE_INSNS` floor**:
/// follow the speculatively-decoded flow from `entry` and accept when it reaches a
/// clean `RET` / computed jump, or calls into already-discovered code, inside
/// `MAX_FOLLOW_INSNS`.
///
/// Rejects an undecodable byte, a flow leaving the executable image, and an escape
/// into an undecoded region outside `[entry, gap_hi)` — the strict escape policy
/// the pointer-root validator already uses, since an uncorroborated jump into
/// another dark region is the signature of a misread data word. With
/// `escape_ok` such a jump counts as a tail call instead (a target the
/// relocations name). Returns the body VMAs so the caller can claim them.
pub(super) fn check_terminating_routine(
    decoder: &mut GapDecoder,
    listing: &Listing,
    entry: u64,
    gap_hi: u64,
    escape_ok: bool,
) -> Option<BTreeSet<u64>> {
    let mut body: BTreeSet<u64> = BTreeSet::new();
    let mut worklist: Vec<u64> = vec![entry];
    let mut did_terminate = false;
    let mut adds_info = false;
    let mut steps = 0usize;

    while let Some(vma) = worklist.pop() {
        if body.contains(&vma) {
            continue;
        }
        steps += 1;
        if steps > MAX_FOLLOW_INSNS {
            return None;
        }
        if vma < entry || vma >= gap_hi {
            if listing.is_instruction_start(vma) || (escape_ok && decoder.in_exec(vma)) {
                adds_info = true;
                continue;
            }
            return None;
        }
        let insn = decoder.probe(vma)?;
        body.insert(vma);
        if insn.is_terminal || matches!(insn.kind, FlowKind::ComputedJump) {
            did_terminate = true;
            continue;
        }
        for &target in insn.calls() {
            if !decoder.in_exec(target) {
                return None;
            }
            if listing.is_instruction_start(target) {
                adds_info = true;
            }
        }
        for &target in insn.branches() {
            if !decoder.in_exec(target) {
                return None;
            }
            worklist.push(target);
        }
        if let Some(fall) = insn.fall_through {
            worklist.push(fall);
        }
    }

    if body.is_empty() || !(did_terminate || adds_info) {
        return None;
    }
    Some(body)
}

/// (kuna, ARM discovery Stage 3b) The `ptrentry` scan: the accepted
/// pointer-referenced function entries, address-sorted and deduped, ready to emit
/// as [`crate::pass::AnalysisOutput::entries`].
///
/// ARM-gated (Thumb code pointers are an ARM-only notion), so a strict no-op on
/// every other architecture. Purely additive: it reads the built Listing and emits
/// entries, and never re-seeds the walk — see the module docs.
pub fn pointer_entry_seeds(
    file: &object::File,
    listing: &Listing,
    translate: &dyn Translate,
    code_space: Rc<AddrSpace>,
    exec_ranges: &[(u64, u64)],
) -> Vec<u64> {
    use object::read::Object;
    if file.architecture() != object::Architecture::Arm {
        return Vec::new();
    }

    let mut sites = code_pointer_sites(file, exec_ranges);
    // A small integer in data can look like a pointer into the PLT, where the
    // bytes beside a stub's Thumb entry decode and run into the entry.
    let stubs = crate::loader::elf_plt::arm_thumb_entries(file);
    sites.retain(|&target, _| !crate::loader::elf_plt::beside_arm_thumb_entry(&stubs, target));
    // An offset in A32 code decodes as `andeq pc,..`, a computed jump: a word that code
    // loads as a constant is data, whatever else holds its address.
    let literals = literal_words(listing);
    sites.retain(|target, _| !literals.contains(target));
    let mut decoder = GapDecoder::new(translate, code_space, exec_ranges);
    let mut accepted: BTreeSet<u64> = BTreeSet::new();
    let mut claimed: BTreeSet<u64> = BTreeSet::new();

    // Ascending target order, so the body-claim dedup sees a routine's entry before
    // any pointer into its interior (the same ordering guarantee Stages 2-3 use).
    for (&target, sites) in &sites {
        if let Ok(body) = probe_target(&mut decoder, listing, &claimed, target, sites, false, false) {
            accepted.insert(target);
            claimed.extend(body);
        }
    }

    accepted.into_iter().collect()
}

/// The words that decoded instructions load at a fixed address, `ldr r0,[0x8000200]`.
fn literal_words(listing: &Listing) -> BTreeSet<u64> {
    listing
        .instructions()
        .filter(|(_, insn)| insn.mnemonic.as_str().starts_with("ldr"))
        .filter_map(|(_, insn)| super::kuna_poolentry::absolute_literal_target(&insn.operands))
        .collect()
}

/// Ghidra's `AddressTableAnalyzer` default minimum pointer value: a smaller
/// word is a count or an offset far more often than a code address.
pub(super) const MIN_SCANNED_POINTER: u64 = 0x1024;

/// From here on a 64-bit word that holds a code address is no count or size.
pub const MIN_WIDE_POINTER: u64 = 0x1_0000;

/// The instruction alignment a function entry has on `arch`.
fn entry_alignment(arch: object::Architecture) -> u64 {
    use object::Architecture as A;
    match arch {
        A::Aarch64 | A::Aarch64_Ilp32 | A::Mips | A::Mips64 | A::Mips64_N32 | A::PowerPc | A::PowerPc64
        | A::Sparc | A::Sparc32Plus | A::Sparc64 | A::LoongArch32 | A::LoongArch64 => 4,
        A::Riscv32 | A::Riscv64 => 2,
        _ => 1,
    }
}

/// Every data word of a non-ARM image that holds an entry-aligned address in
/// an executable range, as `target -> slot VMAs`: the image's relocation
/// metadata ([`crate::loader::kuna_dataptrs::data_pointers`]) where it lists
/// them all, else that plus a scan of the pointer-width, pointer-aligned
/// words of its allocated non-executable sections (the non-executable
/// `PT_LOAD` segments of an image without sections). A scanned word below
/// [`MIN_SCANNED_POINTER`] is not taken. The flag is true when the relocations
/// list every pointer.
pub(crate) fn data_pointer_sites(
    file: &object::File,
    bytes: &[u8],
    exec_ranges: &[(u64, u64)],
) -> (BTreeMap<u64, Vec<u64>>, bool) {
    use object::read::{Object, ObjectSection, ObjectSegment};
    use crate::loader::kuna_dataptrs::{data_pointers, Coverage};
    let align = entry_alignment(file.architecture());
    let in_exec = |vma: u64| exec_ranges.iter().any(|&(lo, hi)| vma >= lo && vma < hi);
    let mut out: BTreeMap<u64, Vec<u64>> = BTreeMap::new();

    let listed = data_pointers(file, bytes);
    for pointer in &listed.pointers {
        if pointer.target % align == 0 && in_exec(pointer.target) {
            out.entry(pointer.target).or_default().push(pointer.slot);
        }
    }
    if matches!(listed.coverage, Coverage::Complete(_)) {
        return (out, true);
    }

    let width: u64 = if file.is_64() { 8 } else { 4 };
    let little = file.is_little_endian();
    let mut scan = |addr: u64, data: &[u8]| {
        let mut off = ((width - addr % width) % width) as usize;
        while off + width as usize <= data.len() {
            let word = &data[off..off + width as usize];
            let value = match (width, little) {
                (8, true) => u64::from_le_bytes(word.try_into().unwrap()),
                (8, false) => u64::from_be_bytes(word.try_into().unwrap()),
                (_, true) => u64::from(u32::from_le_bytes(word.try_into().unwrap())),
                (_, false) => u64::from(u32::from_be_bytes(word.try_into().unwrap())),
            };
            let slot = addr + off as u64;
            if value >= MIN_SCANNED_POINTER && value % align == 0 && in_exec(value) && !in_exec(slot) {
                let sites = out.entry(value).or_default();
                if !sites.contains(&slot) {
                    sites.push(slot);
                }
            }
            off += width as usize;
        }
    };
    let mut sectioned = false;
    for sec in file.sections() {
        if sec.address() == 0 {
            continue;
        }
        sectioned = true;
        if sec.kind() == object::SectionKind::Text || !may_hold_code_pointers(&sec) {
            continue;
        }
        if let Ok(data) = sec.data() {
            scan(sec.address(), data);
        }
    }
    if !sectioned {
        for seg in file.segments() {
            let exec = matches!(seg.flags(), object::SegmentFlags::Elf { p_flags } if p_flags & object::elf::PF_X != 0);
            if !exec {
                if let Ok(data) = seg.data() {
                    scan(seg.address(), data);
                }
            }
        }
    }
    (out, false)
}

/// (kuna `ptrentry`, AArch64, RISC-V and LoongArch) The function entries only
/// a data pointer reaches: a struct of callbacks, a handler array, an
/// `.init_array` slot. Each target passes the same containment model as an
/// ARM code pointer ([`probe_target`]), except that a target the relocations
/// name may leave its gap: a relocation names an address, not a misread word,
/// so a branch out of the gap is a tail call rather than the sign of data. ARM keeps [`pointer_entry_seeds`],
/// whose Thumb-bit test is its alignment rule; see [`data_pointers_read`] for
/// the architectures left out.
pub fn data_entry_seeds(
    file: &object::File,
    bytes: &[u8],
    listing: &Listing,
    translate: &dyn Translate,
    code_space: Rc<AddrSpace>,
    exec_ranges: &[(u64, u64)],
) -> Vec<u64> {
    use object::read::Object;
    use object::Architecture as A;
    let i386_pe = is_i386_pe(file);
    if !i386_pe
        && !matches!(
            file.architecture(),
            A::Aarch64 | A::Aarch64_Ilp32 | A::Riscv32 | A::Riscv64 | A::LoongArch32 | A::LoongArch64
        )
    {
        return Vec::new();
    }
    let mut eh = Vec::new();
    let (sites, relocated, labels) = if i386_pe {
        let Some((sites, mut labels, slots)) = i386_pe_data_sites(file, bytes, exec_ranges) else {
            return Vec::new();
        };
        let in_exec = |vma: u64| exec_ranges.iter().any(|&(lo, hi)| vma >= lo && vma < hi);
        eh = msvc_eh_labels(file, &slots, &in_exec);
        let called = called_rel32(file, exec_ranges, &eh);
        eh.retain(|label| !called.contains(label));
        labels.extend(eh.iter().copied());
        labels.extend(register_jump_labels(file, listing, &slots, &in_exec));
        (sites, true, labels)
    } else {
        let (sites, relocated) = data_pointer_sites(file, bytes, exec_ranges);
        let labels = label_tables(listing, &sites);
        (sites, relocated, labels)
    };
    let mut decoder = GapDecoder::new(translate, code_space, exec_ranges);
    let mut accepted: BTreeSet<u64> = BTreeSet::new();
    let mut claimed: BTreeSet<u64> = BTreeSet::new();
    for (&target, sites) in &sites {
        if labels.contains(&target) {
            continue;
        }
        if let Ok(body) = probe_target(&mut decoder, listing, &claimed, target, sites, relocated, i386_pe) {
            accepted.insert(target);
            claimed.extend(body);
        }
    }
    for target in eh_exits(&mut decoder, &eh) {
        if !labels.contains(&target) && !accepted.contains(&target) {
            if let Ok(body) = probe_target(&mut decoder, listing, &claimed, target, &[], true, true) {
                accepted.insert(target);
                claimed.extend(body);
            }
        }
    }
    accepted.into_iter().collect()
}

/// An i386 PE, whose base relocations name every absolute address. An x86-64
/// PE has `.pdata` and the `addrtakenentry` pass instead.
pub(crate) fn is_i386_pe(file: &object::File) -> bool {
    use object::read::Object;
    file.format() == object::BinaryFormat::Pe && file.architecture() == object::Architecture::I386
}

/// (i386 PE) The code pointers in data a function may be reached through, as
/// `target -> slot VMAs`, and the targets that are switch labels instead.
/// Only the base relocations count, so `None` without a complete list: i386
/// operands are absolute addresses too, so a scanned word is no evidence.
/// A relocated slot inside an executable section is an instruction operand or
/// an MSVC jump table placed after its function, never a callback slot. The
/// run of relocated code pointers that a `jmp [table + index*4]`, decoded or
/// not, indexes holds the labels of that jump (a hand-written dispatcher keeps its
/// table in `.data`); a `call` through a table keeps its targets. So do the
/// SEH scope tables ([`seh_scope_labels`]). Also all relocated words,
/// `slot -> target`.
#[allow(clippy::type_complexity)]
fn i386_pe_data_sites(
    file: &object::File,
    bytes: &[u8],
    exec_ranges: &[(u64, u64)],
) -> Option<(BTreeMap<u64, Vec<u64>>, BTreeSet<u64>, BTreeMap<u64, u64>)> {
    use crate::loader::kuna_dataptrs::{data_pointers, Coverage};
    let listed = data_pointers(file, bytes);
    if !matches!(listed.coverage, Coverage::Complete(_)) {
        return None;
    }
    let in_exec = |vma: u64| exec_ranges.iter().any(|&(lo, hi)| vma >= lo && vma < hi);
    let slots: BTreeMap<u64, u64> = listed.pointers.iter().map(|p| (p.slot, p.target)).collect();
    let mut labels: BTreeSet<u64> = indexed_jump_tables(file, &slots, &in_exec)
        .into_values()
        .filter(|(base, _)| !in_exec(*base))
        .flat_map(|(_, run)| run)
        .collect();
    let taken: BTreeSet<u64> = slots.iter().filter(|(&slot, &value)| in_exec(slot) && !in_exec(value)).map(|(_, &v)| v).collect();
    labels.extend(seh_scope_labels(file, &slots, &taken, &in_exec));
    let mut out: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for (&slot, &target) in &slots {
        if !in_exec(slot) && in_exec(target) {
            out.entry(target).or_default().push(slot);
        }
    }
    Some((out, labels, slots))
}

/// The MSVC C++ EH code of an i386 PE that runs on the frame of the function
/// that registered it: the handler thunk the frame pushes (`mov eax, offset
/// FuncInfo` (B8) then a `jmp`), and the unwind actions of that FuncInfo
/// (magic 0x19930520-0x19930522, then maxState and pUnwindMap; entries
/// `{toState, action}`). An action some `call` names (MSVC calls a funclet on
/// the normal path as well) stays a function, and so does what they call or
/// jump to ([`eh_exits`]). A catch block holds the program's own code and
/// stays a function.
fn msvc_eh_labels(file: &object::File, slots: &BTreeMap<u64, u64>, in_exec: &dyn Fn(u64) -> bool) -> Vec<u64> {
    let word = |vma: u64| image_bytes(file, vma, 4).and_then(|raw| Some(u32::from_le_bytes(raw.try_into().ok()?)));
    let byte = |vma: u64| image_bytes(file, vma, 1).map(|raw| raw[0]);
    let mut infos = BTreeSet::new();
    let mut out = Vec::new();
    for (&slot, &info) in slots {
        if !in_exec(slot) || in_exec(info) || !matches!(word(info), Some(0x1993_0520..=0x1993_0522)) {
            continue;
        }
        if slot > 0 && byte(slot - 1) == Some(0xb8) && matches!(byte(slot + 4), Some(0xe9 | 0xeb)) {
            out.push(slot - 1);
        }
        infos.insert(info);
    }
    for info in infos {
        let Some(&map) = slots.get(&(info + 8)) else { continue };
        for state in 0..u64::from(word(info + 4).unwrap_or(0).min(0x1_0000)) {
            out.extend(slots.get(&(map + 8 * state + 4)).copied().filter(|&t| in_exec(t)));
        }
    }
    out
}

/// Which of `targets` some `call rel32` (E8) in the executable sections names,
/// decoded or not.
fn called_rel32(file: &object::File, exec_ranges: &[(u64, u64)], targets: &[u64]) -> BTreeSet<u64> {
    use object::read::{Object, ObjectSegment};
    let wanted: BTreeSet<u64> = targets.iter().copied().collect();
    let mut out = BTreeSet::new();
    for seg in file.segments() {
        let (lo, Ok(code)) = (seg.address(), seg.data()) else { continue };
        for (at, window) in code.windows(5).enumerate() {
            let site = lo + at as u64;
            if window[0] == 0xe8 && exec_ranges.iter().any(|&(l, h)| site >= l && site < h) {
                let rel = i32::from_le_bytes([window[1], window[2], window[3], window[4]]);
                let target = (site + 5).wrapping_add(rel as i64 as u64) & 0xffff_ffff;
                if wanted.contains(&target) {
                    out.insert(target);
                }
            }
        }
    }
    out
}

/// The direct calls and the final direct jump of each label's straight-line
/// code (at most 32 instructions): the frame handler a thunk jumps to, the
/// destructor a funclet calls or jumps to.
fn eh_exits(decoder: &mut GapDecoder, labels: &[u64]) -> BTreeSet<u64> {
    let mut out = BTreeSet::new();
    for &label in labels {
        let mut at = label;
        for _ in 0..32 {
            let Some(insn) = decoder.probe(at) else { break };
            out.extend(insn.calls().iter().copied().filter(|&t| decoder.in_exec(t)));
            let Some(next) = insn.fall_through else {
                out.extend(insn.branches().iter().copied().filter(|&t| decoder.in_exec(t)));
                break;
            };
            at = next;
        }
    }
    out
}

/// (i386 PE) The labels of a computed jump through a register: walked code
/// loads `mov r32, [table + index*4]` (8B) from a relocated table outside the
/// code, and an unresolved `jmp` reads that register, or the `[ebp + disp]`
/// frame slot it was stored to, before a `call` does (within 32 instructions
/// in address order). Each label is a relocated code address of the run from
/// the table on, up to the next address code takes. A `call` through the
/// table keeps its targets.
fn register_jump_labels(
    file: &object::File,
    listing: &Listing,
    slots: &BTreeMap<u64, u64>,
    in_exec: &dyn Fn(u64) -> bool,
) -> Vec<u64> {
    let taken: BTreeSet<u64> = slots.iter().filter(|(&slot, &value)| in_exec(slot) && !in_exec(value)).map(|(_, &v)| v).collect();
    let mut out = Vec::new();
    for (&slot, &table) in slots {
        if !in_exec(slot) || in_exec(table) || slot < 3 {
            continue;
        }
        let Some(insn) = listing.instruction_at(slot - 3).filter(|insn| insn.len == 7) else { continue };
        let Some(&[0x8b, modrm, sib]) = image_bytes(file, insn.addr, 3).as_deref() else { continue };
        if modrm & 0xc7 != 0x04 || sib & 7 != 5 || !jumps_through(file, listing, insn.addr + 7, (modrm >> 3) & 7) {
            continue;
        }
        let mut at = table;
        while let Some(&target) = slots.get(&at).filter(|&&t| in_exec(t) && (at == table || !taken.contains(&at))) {
            out.push(target);
            at += 4;
        }
    }
    out
}

/// Whether the walked code from `from` reaches an unresolved `jmp` through
/// `reg` (or a frame slot it stores `reg` to) before a `call` through either
/// or a `ret`.
fn jumps_through(file: &object::File, listing: &Listing, from: u64, reg: u8) -> bool {
    let mut frame = BTreeSet::new();
    for (_, insn) in listing.instructions_in_range(from, None).take(32) {
        let Some(code) = image_bytes(file, insn.addr, insn.len as usize) else { return false };
        match code.as_slice() {
            [0x89, modrm, rest @ ..] if (modrm >> 3) & 7 == reg => {
                frame.extend(frame_disp(*modrm, rest));
            }
            [0xff, modrm, rest @ ..] if matches!((modrm >> 3) & 7, 2 | 4) => {
                if (modrm >> 6 == 3 && modrm & 7 == reg) || frame_disp(*modrm, rest).is_some_and(|disp| frame.contains(&disp)) {
                    return (modrm >> 3) & 7 == 4 && insn.flows.is_empty();
                }
            }
            [0xc2 | 0xc3, ..] => return false,
            _ => {}
        }
    }
    false
}

/// The displacement of an i386 `[ebp + disp8/32]` ModRM operand.
fn frame_disp(modrm: u8, rest: &[u8]) -> Option<i32> {
    match (modrm >> 6, modrm & 7) {
        (1, 5) => rest.first().map(|&d| i32::from(d as i8)),
        (2, 5) => Some(i32::from_le_bytes(rest.get(..4)?.try_into().ok()?)),
        _ => None,
    }
}

/// The filter and handler addresses of the MSVC i386 SEH scope tables code
/// takes (`push offset scopetable`): records `{enclosing, filter, handler}`
/// from the taken address, or after the 16-byte cookie header of
/// `_except_handler4`, the first record's enclosing level TOPMOST (-1 or -2),
/// each later one TOPMOST or an earlier record, the handler a code pointer and
/// the filter one or zero (`__finally`). Those are blocks of the function that
/// owns the frame, not functions.
fn seh_scope_labels(
    file: &object::File,
    slots: &BTreeMap<u64, u64>,
    taken: &BTreeSet<u64>,
    in_exec: &dyn Fn(u64) -> bool,
) -> Vec<u64> {
    let word = |vma: u64| image_bytes(file, vma, 4).and_then(|raw| Some(u32::from_le_bytes(raw.try_into().ok()?)));
    let code = |vma: u64| slots.get(&vma).copied().filter(|&t| in_exec(t));
    let mut out = Vec::new();
    for &base in taken {
        for start in [base, base + 16] {
            let mut found = Vec::new();
            let mut at = start;
            for index in 0u32.. {
                let Some(level) = word(at).filter(|_| !slots.contains_key(&at)) else { break };
                if !(level >= 0xffff_fffe || level < index) {
                    break;
                }
                let filter = match code(at + 4) {
                    Some(target) => Some(target),
                    None if word(at + 4) == Some(0) && !slots.contains_key(&(at + 4)) => None,
                    None => break,
                };
                let Some(handler) = code(at + 8) else { break };
                found.extend(filter);
                found.push(handler);
                at += 12;
            }
            if !found.is_empty() {
                out.extend(found);
                break;
            }
        }
    }
    out
}

/// The targets that are labels of a computed `goto` or a switch: each lies in
/// the region of a function with an unresolved computed jump, up to the next
/// function, and the nearest address below its table word that code takes (the
/// table's base) is taken in that region.
fn label_tables(listing: &Listing, sites: &BTreeMap<u64, Vec<u64>>) -> BTreeSet<u64> {
    let taken = code_taken_sites(listing);
    let label = |target: u64, at: &[u64]| {
        let Some(owner) = listing.function_containing(target).map(|f| f.entry) else {
            return false;
        };
        let end = listing.next_function_after(owner).map_or(u64::MAX, |f| f.entry);
        let inside = |vma: u64| owner <= vma && vma < end;
        owner < target
            && listing
                .instructions_in_range(owner, Some(end))
                .any(|(_, insn)| insn.flow.kind == FlowKind::ComputedJump && insn.flows.is_empty())
            && at.iter().any(|&site| {
                taken.range(..=site).next_back().is_some_and(|(_, takers)| takers.iter().any(|&by| inside(by)))
            })
    };
    sites.iter().filter(|(&target, at)| label(target, at)).map(|(&target, _)| target).collect()
}

/// (kuna `ptrentry`, AArch64 and RISC-V) The function entries only walked code
/// names, by taking their address (`adr`, `adrp`+`add`, `auipc`+`addi`) to
/// store or pass it. A label of the taker ([`in_taker_region`]) is none; the
/// rest pass the containment model of [`data_entry_seeds`]. An AArch64 vector
/// table the code installs adds its slots ([`super::kuna_a64vectors`]).
/// Each round of the inventory closure reads the code it walked anew.
pub fn code_taken_entries(
    file: &object::File,
    bytes: &[u8],
    listing: &Listing,
    translate: &dyn Translate,
    code_space: Rc<AddrSpace>,
) -> Vec<u64> {
    use object::read::Object;
    use object::Architecture as A;
    if is_i386_pe(file) {
        return i386_pe_operand_entries(file, bytes, listing, translate, code_space);
    }
    if !matches!(file.architecture(), A::Aarch64 | A::Aarch64_Ilp32 | A::Riscv32 | A::Riscv64) {
        return Vec::new();
    }
    let aarch64 = matches!(file.architecture(), A::Aarch64 | A::Aarch64_Ilp32);
    taken_entries(listing, translate, code_space, entry_alignment(file.architecture()), aarch64)
}

/// [`code_taken_entries`] of a raw image or memory map of the language `archid`.
pub(crate) fn raw_code_taken_entries(
    archid: &str,
    listing: &Listing,
    translate: &dyn Translate,
    code_space: Rc<AddrSpace>,
) -> Vec<u64> {
    if !raw_code_taken(archid) {
        return Vec::new();
    }
    let aarch64 = archid.to_ascii_lowercase().starts_with("aarch64:");
    taken_entries(listing, translate, code_space, entry_alignment_of(archid), aarch64)
}

/// Does [`raw_code_taken_entries`] read images of `archid`?
pub(crate) fn raw_code_taken(archid: &str) -> bool {
    let processor = archid.split(':').next().unwrap_or("").to_ascii_lowercase();
    matches!(processor.as_str(), "aarch64" | "risc-v" | "riscv")
}

fn taken_entries(
    listing: &Listing,
    translate: &dyn Translate,
    code_space: Rc<AddrSpace>,
    align: u64,
    aarch64: bool,
) -> Vec<u64> {
    let mut decoder = GapDecoder::new(translate, code_space, listing.exec_ranges());
    let mut accepted = Vec::new();
    let mut claimed: BTreeSet<u64> = BTreeSet::new();
    let sites = code_taken_sites(listing);
    for (&target, takers) in &sites {
        if target % align != 0 || !decoder.in_exec(target) || takers.iter().any(|&at| in_taker_region(listing, at, target)) {
            continue;
        }
        let Ok(body) = probe_target(&mut decoder, listing, &claimed, target, &[], false, false) else {
            continue;
        };
        // A data object in an executable section reads as code up to its first
        // zero word, the permanently undefined `udf #0` / `c.unimp`.
        if body.iter().any(|&vma| decoder.probe(vma).is_some_and(|insn| {
            matches!(insn.mnemonic.to_ascii_lowercase().as_str(), "udf" | "unimp" | "c.unimp")
        })) {
            continue;
        }
        accepted.push(target);
        claimed.extend(body);
    }
    if aarch64 {
        let padding = |mnemonic: &str| ["nop", "udf"].iter().any(|p| mnemonic.eq_ignore_ascii_case(p));
        let slots = super::kuna_a64vectors::vector_slots(listing, &sites, |at| {
            decoder.probe(at).is_some_and(|insn| insn.fall_through.is_some() && !padding(&insn.mnemonic))
        });
        accepted.extend(slots.into_iter().filter(|&slot| {
            decoder.probe(slot).is_some_and(|insn| !insn.mnemonic.eq_ignore_ascii_case("udf"))
        }));
    }
    accepted
}

/// (i386 PE) The function entries walked code passes or stores: the relocated
/// immediate of a decoded `push imm32` (`push offset callback`) that is not a
/// return address (no unconditional jump right before the target follows the
/// push), or of a `mov [mem], imm32` whose destination is not in the stack
/// frame (`mov [esi+0xa0], offset update`; a frame slot is an SJLJ landing
/// pad's), except an MSVC C++ EH handler thunk ([`msvc_eh_labels`]). Each
/// passes the containment model of [`data_entry_seeds`].
fn i386_pe_operand_entries(
    file: &object::File,
    bytes: &[u8],
    listing: &Listing,
    translate: &dyn Translate,
    code_space: Rc<AddrSpace>,
) -> Vec<u64> {
    use crate::loader::kuna_dataptrs::{data_pointers, Coverage};
    let listed = data_pointers(file, bytes);
    if !matches!(listed.coverage, Coverage::Complete(_)) {
        return Vec::new();
    }
    let mut decoder = GapDecoder::new(translate, code_space, listing.exec_ranges());
    let slots: BTreeMap<u64, u64> = listed.pointers.iter().map(|p| (p.slot, p.target)).collect();
    let eh: Vec<u64> = msvc_eh_labels(file, &slots, &|vma| decoder.in_exec(vma));
    let mut candidates: BTreeSet<u64> = BTreeSet::new();
    for pointer in &listed.pointers {
        if pointer.width != 4 || !decoder.in_exec(pointer.slot) || !decoder.in_exec(pointer.target) {
            continue;
        }
        let Some(insn) = listing.instruction_covering(pointer.slot) else { continue };
        let end = insn.addr + u64::from(insn.len);
        if pointer.slot + 4 != end || !listing.is_undefined(pointer.target) {
            continue;
        }
        let Some(code) = image_bytes(file, insn.addr, insn.len as usize) else { continue };
        let passed = match code.as_slice() {
            [0x68, ..] => !listing.instruction_at(end).is_some_and(|next| {
                next.fall_through.is_none() && end + u64::from(next.len) == pointer.target
            }),
            [0xc7, modrm, rest @ ..] => outside_frame(*modrm, rest.first().copied()),
            _ => false,
        };
        if passed && !eh.contains(&pointer.target) {
            candidates.insert(pointer.target);
        }
    }
    let exits = eh_exits(&mut decoder, &eh);
    candidates.extend(exits.into_iter().filter(|&t| listing.is_undefined(t) && !eh.contains(&t)));
    let mut accepted = Vec::new();
    let mut claimed: BTreeSet<u64> = BTreeSet::new();
    for target in candidates {
        if let Ok(body) = probe_target(&mut decoder, listing, &claimed, target, &[], true, true) {
            accepted.push(target);
            claimed.extend(body);
        }
    }
    accepted
}

/// The `jmp [table + index*4]` sites of an i386 PE whose table address is
/// relocated, each with the run of relocated code addresses from the table on,
/// in table order: `site -> (table, labels)`.
fn indexed_jump_tables(
    file: &object::File,
    slots: &BTreeMap<u64, u64>,
    in_exec: &dyn Fn(u64) -> bool,
) -> BTreeMap<u64, (u64, Vec<u64>)> {
    let mut out = BTreeMap::new();
    for (&slot, &base) in slots {
        if !in_exec(slot) || slot < 3 || !indexed_jump(image_bytes(file, slot - 3, 3).as_deref()) {
            continue;
        }
        let mut run = Vec::new();
        let mut at = base;
        while let Some(&target) = slots.get(&at).filter(|&&t| in_exec(t)) {
            run.push(target);
            at += 4;
        }
        if !run.is_empty() {
            out.insert(slot - 3, (base, run));
        }
    }
    out
}

/// (`switchextent`) The jump tables of an i386 PE with a complete base
/// relocation list that [`indexed_jump_tables`] names: the rows of each table,
/// `table -> rows`, and the destinations of each site, `site -> labels`. A
/// table ends where its run of relocated code addresses does, or at the next
/// such table.
#[allow(clippy::type_complexity)]
pub fn reloc_jump_tables(file: &object::File, bytes: &[u8]) -> (BTreeMap<u64, u64>, BTreeMap<u64, Vec<u64>>) {
    use crate::loader::kuna_dataptrs::{data_pointers, Coverage};
    use object::read::{Object, ObjectSection};
    if !is_i386_pe(file) {
        return Default::default();
    }
    let listed = data_pointers(file, bytes);
    if !matches!(listed.coverage, Coverage::Complete(_)) {
        return Default::default();
    }
    let exec: Vec<(u64, u64)> = file
        .sections()
        .filter(|s| s.kind() == object::SectionKind::Text)
        .map(|s| (s.address(), s.address() + s.size()))
        .collect();
    let in_exec = |vma: u64| exec.iter().any(|&(lo, hi)| vma >= lo && vma < hi);
    let slots: BTreeMap<u64, u64> = listed.pointers.iter().map(|p| (p.slot, p.target)).collect();
    let sites = indexed_jump_tables(file, &slots, &in_exec);
    let runs: BTreeMap<u64, u64> = sites.values().map(|(base, run)| (*base, run.len() as u64)).collect();
    let rows: BTreeMap<u64, u64> = runs
        .iter()
        .map(|(&base, &rows)| (base, rows.min(runs.range(base + 1..).next().map_or(u64::MAX, |(&n, _)| (n - base) / 4))))
        .collect();
    let labels = sites
        .into_iter()
        .map(|(site, (base, mut run))| {
            run.truncate(rows[&base] as usize);
            run.sort_unstable();
            run.dedup();
            (site, run)
        })
        .collect();
    (rows, labels)
}

/// Whether `code` (the three bytes before a relocated displacement) is the
/// opcode, ModRM and SIB of `jmp dword ptr [disp32 + index*scale]`.
fn indexed_jump(code: Option<&[u8]>) -> bool {
    matches!(code, Some(&[0xff, modrm, sib]) if modrm & 0xf8 == 0x20 && modrm & 7 == 4 && sib & 7 == 5)
}

/// Whether the i386 ModRM (and SIB) memory operand addresses no stack-frame
/// slot: no `[ebp+disp]`, no `[esp+...]`.
fn outside_frame(modrm: u8, sib: Option<u8>) -> bool {
    let (mode, rm) = (modrm >> 6, modrm & 7);
    match (mode, rm) {
        (3, _) => false,
        (_, 4) => sib.is_some_and(|sib| {
            let base = sib & 7;
            base != 4 && !(base == 5 && mode != 0)
        }),
        (0, 5) => true,
        (_, 5) => false,
        _ => true,
    }
}

/// `len` image bytes at `vma`, from the file's segments.
fn image_bytes(file: &object::File, vma: u64, len: usize) -> Option<Vec<u8>> {
    use object::read::{Object, ObjectSegment};
    file.segments().find_map(|seg| {
        let off = usize::try_from(vma.checked_sub(seg.address())?).ok()?;
        Some(seg.data().ok()?.get(off..off.checked_add(len)?)?.to_vec())
    })
}

/// The addresses walked code takes: an AArch64 `adr` or `adrp`+`add` pair, a
/// RISC-V `auipc`+`addi` pair, as `target -> taking instruction VMAs`.
pub(crate) fn code_taken_sites(listing: &Listing) -> BTreeMap<u64, Vec<u64>> {
    let mut out: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    let mut halves = HighHalves::default();
    for (&at, insn) in listing.instructions() {
        if let Some(target) = halves.step(insn) {
            out.entry(target).or_default().push(at);
        }
    }
    out
}

/// How many instructions may lie between the halves of an address pair.
const MAX_PAIR_GAP: usize = 8;

/// The `adrp`/`auipc` instructions whose register still holds the high half of
/// an address: compilers schedule other instructions between the two halves.
#[derive(Default)]
struct HighHalves<'a> {
    open: Vec<(&'a Insn, usize)>,
    next: u64,
}

impl<'a> HighHalves<'a> {
    /// Take the next instruction in address order; the address it forms, if
    /// any. A gap, a branch or a call closes every open half, any other
    /// instruction that names a half's register closes that one.
    fn step(&mut self, insn: &'a Insn) -> Option<u64> {
        if insn.addr != self.next {
            self.open.clear();
        }
        self.next = insn.addr.wrapping_add(u64::from(insn.len));
        let formed = materialized(None, insn)
            .or_else(|| self.open.iter().rev().find_map(|&(high, _)| materialized(Some(high), insn)));
        if insn.call_count > 0 || !insn.flows.is_empty() || insn.fall_through.is_none() {
            self.open.clear();
            return formed;
        }
        self.open.retain_mut(|(high, age)| {
            *age += 1;
            *age <= MAX_PAIR_GAP && !names_register(insn, high.operands.split(',').next().unwrap_or("").trim())
        });
        if ["adrp", "auipc"].iter().any(|m| insn.mnemonic.eq_ignore_ascii_case(m)) {
            self.open.push((insn, 0));
        }
        formed
    }
}

/// Whether an operand of `insn` names `register` (or, for an AArch64 `xN`, its
/// low half `wN`).
fn names_register(insn: &Insn, register: &str) -> bool {
    insn.operands.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| {
        word == register || register.strip_prefix('x').is_some_and(|n| word.strip_prefix('w') == Some(n))
    })
}

/// The address `insn` forms, with `prev` the instruction that set the high half.
fn materialized(prev: Option<&Insn>, insn: &Insn) -> Option<u64> {
    let ops: Vec<&str> = insn.operands.split(',').map(str::trim).collect();
    let pair = |mnemonic: &str| {
        let prev = prev.filter(|p| p.mnemonic.eq_ignore_ascii_case(mnemonic))?;
        let pops: Vec<&str> = prev.operands.split(',').map(str::trim).collect();
        (pops.len() == 2 && ops.len() == 3 && ops[1] == pops[0]).then(|| (prev.addr, pops[1]))
    };
    match insn.mnemonic.as_str().to_ascii_lowercase().as_str() {
        "adr" if ops.len() == 2 => number(ops[1]).map(|v| v as u64),
        "add" => {
            let (_, page) = pair("adrp")?;
            Some((number(page)? as u64).wrapping_add(number(ops[2].strip_prefix('#')?)? as u64))
        }
        "addi" => {
            let (base, high) = pair("auipc")?;
            let high = i64::from(((number(high)? as u32) << 12) as i32);
            Some(base.wrapping_add(high as u64).wrapping_add(number(ops[2])? as u64))
        }
        _ => None,
    }
}

/// A signed hex or decimal operand.
fn number(text: &str) -> Option<i64> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let value = match digits.strip_prefix("0x") {
        Some(hex) => i64::from_str_radix(hex, 16).ok()?,
        None => digits.parse().ok()?,
    };
    Some(if negative { -value } else { value })
}

/// Whether `target` is a label of the function that takes it at `at`: inside
/// the taker's region, up to the next function, before more of its code or in
/// a region that holds a computed jump (a switch's case base).
fn in_taker_region(listing: &Listing, at: u64, target: u64) -> bool {
    let Some(taker) = listing.function_containing(at).map(|f| f.entry) else {
        return false;
    };
    let end = listing.next_function_after(taker).map_or(u64::MAX, |f| f.entry);
    if !(taker < target && target < end) {
        return false;
    }
    listing.next_instruction_start_after(target).is_some_and(|next| next < end)
        || listing.instructions_in_range(taker, Some(end)).any(|(_, insn)| insn.flow.kind == FlowKind::ComputedJump)
}

/// Whether the data words of `archid`'s images are read for function
/// pointers off ARM32: only where switch tables hold offsets rather than
/// absolute case addresses (AArch64, RISC-V, LoongArch). An x86, MIPS or SPARC
/// jump table is a run of absolute code addresses in read-only data, which the
/// containment model cannot tell from a table of callbacks.
pub fn data_pointers_read(archid: &str) -> bool {
    let processor = archid.split(':').next().unwrap_or("").to_ascii_lowercase();
    matches!(processor.as_str(), "aarch64" | "risc-v" | "riscv" | "loongarch")
}

/// The entry alignment of the processor a SLEIGH language id names
/// (`AARCH64:LE:64:v8A:default`), as [`entry_alignment`] gives it for an
/// object file.
pub fn entry_alignment_of(archid: &str) -> u64 {
    let processor = archid.split(':').next().unwrap_or("").to_ascii_lowercase();
    match processor.as_str() {
        "aarch64" | "mips" | "powerpc" | "sparc" | "loongarch" => 4,
        "risc-v" | "riscv" => 2,
        _ => 1,
    }
}

/// How [`region_pointer_sites`] reads the words of a raw image or memory map.
pub struct RegionWords<'a> {
    /// The regions to read, with their bytes.
    pub data: &'a [(u64, Vec<u8>)],
    /// Read slots inside the code too: a raw image is one executable region,
    /// data included. [`region_entry_seeds`] refuses the slots that turn out to
    /// be instructions, and a target that is itself such a slot is data.
    pub slots_in_code: bool,
    /// The pointer width in bytes.
    pub width: u64,
    pub big_endian: bool,
    /// The entry alignment off ARM32 ([`entry_alignment_of`]).
    pub align: u64,
    /// On ARM32, the input mode (`TMode`) at an address.
    pub arm_mode: Option<&'a dyn Fn(u64) -> u32>,
}

/// The code addresses the words in the data regions of a raw image or memory
/// map hold, as `target -> (slot VMAs, mode)`. A word is pointer-width and
/// pointer-aligned, in a region without execute permission (or in any, with
/// [`RegionWords::slots_in_code`]), and holds an
/// entry-aligned address of at least [`MIN_SCANNED_POINTER`] in the code. On
/// ARM32 bit 0 states the mode: an odd word names Thumb code wherever it
/// points, an even one A32 code only where the input is A32 already (a
/// 4-aligned word in Thumb code is far more often data than an interworking
/// pointer).
pub fn region_pointer_sites(
    words: &RegionWords<'_>,
    exec_ranges: &[(u64, u64)],
) -> BTreeMap<u64, (Vec<u64>, Option<u32>)> {
    let in_exec = |vma: u64| exec_ranges.iter().any(|&(lo, hi)| vma >= lo && vma < hi);
    let width = words.width as usize;
    let mut sites: BTreeMap<u64, (Vec<u64>, Option<u32>)> = BTreeMap::new();
    let mut code_slots = BTreeSet::new();
    for (base, bytes) in words.data {
        let mut off = ((words.width - base % words.width) % words.width) as usize;
        while off + width <= bytes.len() {
            let word = &bytes[off..off + width];
            let value = word.iter().enumerate().fold(0u64, |acc, (i, &byte)| {
                let shift = if words.big_endian { (width - 1 - i) * 8 } else { i * 8 };
                acc | (u64::from(byte) << shift)
            });
            let slot = base + off as u64;
            off += width;
            if words.slots_in_code && value >= MIN_SCANNED_POINTER && in_exec(value) {
                code_slots.insert(slot);
            }
            let (target, mode) = match words.arm_mode {
                Some(mode_at) => {
                    let target = value & !1;
                    let thumb = value & 1 == 1;
                    if !thumb && (target % 4 != 0 || !in_exec(target) || mode_at(target) != 0) {
                        continue;
                    }
                    (target, Some(u32::from(thumb)))
                }
                None => (value, None),
            };
            if target < MIN_SCANNED_POINTER || target % words.align != 0 || !in_exec(target) || (in_exec(slot) && !words.slots_in_code) {
                continue;
            }
            sites.entry(target).or_insert_with(|| (Vec::new(), mode)).0.push(slot);
        }
    }
    sites.retain(|target, _| !code_slots.contains(target));
    sites
}

/// Whether the instruction in the first bytes of `code` pushes `lr`: A32
/// `stmdb sp!,{..,lr}` or `str lr,[sp,#-n]!`, Thumb `push {..,lr}` in either size.
pub fn pushes_lr(code: &[u8], thumb: bool, big_endian: bool) -> bool {
    let half = |at: usize| {
        let bytes: Option<[u8; 2]> = code.get(at..at + 2).and_then(|b| b.try_into().ok());
        bytes.map_or(0, |b| u32::from(if big_endian { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) }))
    };
    let (first, second) = (half(0), half(2));
    if thumb {
        return first & 0xff00 == 0xb500 || first == 0xe92d && second & 0x4000 != 0;
    }
    let word = if big_endian { first << 16 | second } else { second << 16 | first };
    word & 0xffff_4000 == 0xe92d_4000 || word & 0xffff_ff00 == 0xe52d_e000
}

/// The addresses in ARM32 `code`, which starts at `base`, where an instruction
/// that pushes `lr` directly follows a return, each with its mode (`TMode`). Both
/// halves of the pattern are full encodings, so data does not hold it by chance.
pub fn starts_after_returns(base: u64, code: &[u8], big_endian: bool) -> Vec<(u64, u32)> {
    let half = |at: usize| {
        let bytes: [u8; 2] = code[at..at + 2].try_into().unwrap_or_default();
        if big_endian { u16::from_be_bytes(bytes) } else { u16::from_le_bytes(bytes) }
    };
    let word = |at: usize| {
        let bytes: [u8; 4] = code[at..at + 4].try_into().unwrap_or_default();
        if big_endian { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) }
    };
    let mut starts = Vec::new();
    for at in (4..code.len().saturating_sub(3)).step_by(2) {
        let vma = base + at as u64;
        let a32_return = || matches!(word(at - 4), 0xe12f_ff1e) || word(at - 4) & 0xffff_8000 == 0xe8bd_8000;
        if vma.is_multiple_of(4) && pushes_lr(&code[at..], false, big_endian) && a32_return() {
            starts.push((vma, 0));
        }
        // `bx lr`, `pop {..,pc}` in either size, and a `nop` that aligns.
        let end = if half(at - 2) == 0xbf00 { at - 2 } else { at };
        let thumb_return = half(end - 2) == 0x4770
            || half(end - 2) & 0xff00 == 0xbd00
            || end >= 4 && half(end - 4) == 0xe8bd && half(end - 2) & 0x8000 != 0;
        if thumb_return && pushes_lr(&code[at..], true, big_endian) {
            starts.push((vma, 1));
        }
    }
    starts
}

/// (kuna `ptrentry`) The function entries only a word in a data region of a
/// raw image or memory map reaches ([`region_pointer_sites`]), with the mode
/// each states on ARM32. Each target passes [`probe_target`], decoded in the
/// context the caller set up (on ARM32, the mode its word states). A 64-bit
/// word that holds a code address of at least [`MIN_WIDE_POINTER`] is a pointer
/// as surely as one a relocation names, so its target may end in a branch to
/// code not walked yet (`mov w3, #1; b do_ls`).
pub fn region_entry_seeds(
    listing: &Listing,
    translate: &dyn Translate,
    code_space: Rc<AddrSpace>,
    exec_ranges: &[(u64, u64)],
    sites: &BTreeMap<u64, (Vec<u64>, Option<u32>)>,
) -> Vec<(u64, Option<u32>)> {
    region_entry_seeds_where(listing, translate, code_space, exec_ranges, sites, |_| true)
}

/// [`region_entry_seeds`], less the routines whose instructions `is_code` refuses.
pub(super) fn region_entry_seeds_where(
    listing: &Listing,
    translate: &dyn Translate,
    code_space: Rc<AddrSpace>,
    exec_ranges: &[(u64, u64)],
    sites: &BTreeMap<u64, (Vec<u64>, Option<u32>)>,
    is_code: impl Fn(&BTreeSet<u64>) -> bool,
) -> Vec<(u64, Option<u32>)> {
    let wide = code_space.get_addr_size() == 8;
    let mut decoder = GapDecoder::new(translate, code_space, exec_ranges);
    let mut accepted = Vec::new();
    let mut claimed: BTreeSet<u64> = BTreeSet::new();
    for (&target, (slots, mode)) in sites {
        let escape_ok = wide && target >= MIN_WIDE_POINTER;
        if let Ok(body) = probe_target(&mut decoder, listing, &claimed, target, slots, escape_ok, false) {
            if !is_code(&body) {
                continue;
            }
            accepted.push((target, *mode));
            claimed.extend(body);
        }
    }
    accepted
}

#[cfg(test)]
mod tests {
    use super::*;
    use object::read::Object;

    fn fixture(name: &str) -> Vec<u8> {
        let path = format!("{}/tests/fixtures/{}", env!("CARGO_MANIFEST_DIR"), name);
        std::fs::read(&path).unwrap_or_else(|_| panic!("read fixture {path}"))
    }

    /// The committed e2e fixture, read through the collector: every Thumb code
    /// pointer in it is found, in *both* the `.rodata` fops-struct slot and the
    /// in-`.text` switch slot, and each carries its referencing site. Pins the
    /// fixture so a regenerated file cannot silently drift.
    #[test]
    fn collects_every_code_pointer_with_its_site() {
        let bytes = fixture("cortexm_ptrentry_le32");
        let file = object::File::parse(bytes.as_slice()).expect("parse fixture");
        let sites = code_pointer_sites(&file, &[(0x0800_0000, 0x0800_0060)]);
        assert_eq!(
            sites.get(&0x0800_0048).map(Vec::as_slice),
            Some(&[0x0800_0060u64][..]),
            "the frameless leaf is reached only by the .rodata function pointer"
        );
        assert_eq!(
            sites.get(&0x0800_005c).map(Vec::as_slice),
            Some(&[0x0800_0058u64][..]),
            "the switch case is reached only by the in-.text slot before it"
        );
        assert_eq!(
            sites.get(&0x0800_0040).map(Vec::as_slice),
            Some(&[0x0800_0004u64, 0x0800_0008, 0x0800_000c][..]),
            "the reset vector's three table slots all resolve to one target"
        );
        // An even word, a zero slot, and a word pointing outside the executable
        // range are not code pointers.
        assert_eq!(sites.get(&0x2000_1000), None, "the initial SP is not a code pointer");
        assert_eq!(sites.len(), 3, "no other word in the image qualifies: {sites:?}");
    }

    /// The in-executable predicate, on the same bytes with a narrowed executable
    /// range: a pointer whose target falls outside the code is not a candidate.
    #[test]
    fn a_target_outside_the_executable_ranges_is_not_a_candidate() {
        let bytes = fixture("cortexm_ptrentry_le32");
        let file = object::File::parse(bytes.as_slice()).expect("parse fixture");
        let sites = code_pointer_sites(&file, &[(0x0800_0000, 0x0800_0050)]);
        assert!(sites.contains_key(&0x0800_0048));
        assert!(!sites.contains_key(&0x0800_005c), "0x800005c is now outside the code");
    }

    /// Strict no-op off ARM: Thumb code pointers are an ARM-only notion, so
    /// [`pointer_entry_seeds`] returns on the architecture gate before it scans
    /// anything. Retargeting the same bytes (`e_machine` is at offset 18 of an
    /// ELF32 header) leaves candidates the scan would still find, so the gate —
    /// not an empty scan — is what makes the option inert elsewhere.
    #[test]
    fn non_arm_is_gated_before_the_scan() {
        let mut bytes = fixture("cortexm_ptrentry_le32");
        bytes[18] = 62; // EM_X86_64
        bytes[19] = 0;
        let file = object::File::parse(bytes.as_slice()).expect("parse");
        assert_ne!(file.architecture(), object::Architecture::Arm, "the gate fires");
        assert!(
            !code_pointer_sites(&file, &[(0x0800_0000, 0x0800_0060)]).is_empty(),
            "the scan itself is architecture-blind, so the gate is load-bearing"
        );
    }

    fn insn(addr: u64, mnemonic: &str, operands: &str) -> Insn {
        Insn {
            addr,
            len: 4,
            call_count: 0,
            fall_through: Some(addr + 4),
            flow: crate::listing::FlowType::default(),
            flows: Vec::new(),
            mnemonic: mnemonic.into(),
            operands: operands.into(),
            pcode: None,
        }
    }

    #[test]
    fn code_forms_addresses_from_separated_pairs() {
        let formed = |between: &[Insn]| {
            let mut code = vec![insn(0x40_0200, "adrp", "x1, 0x400000")];
            code.extend(between.iter().cloned());
            code.push(insn(0, "add", "x1, x1, #0x100"));
            for (at, insn) in (0x40_0200u64..).step_by(4).zip(&mut code) {
                insn.addr = at;
            }
            let mut halves = HighHalves::default();
            code.iter().filter_map(|insn| halves.step(insn)).collect::<Vec<_>>()
        };
        let other = || insn(0, "mov", "x2, x20");
        let mut call = insn(0, "bl", "0x400300");
        call.call_count = 1;
        assert_eq!(formed(&[]), [0x40_0100]);
        assert_eq!(formed(&[other(), insn(0, "str", "x10, [sp, #0x11]")]), [0x40_0100]);
        assert_eq!(formed(&[insn(0, "ldr", "x1, [x19]")]), []);
        assert_eq!(formed(&[insn(0, "mov", "w1, #0x0")]), []);
        assert_eq!(formed(&[other(), call]), []);
        assert_eq!(formed(&vec![other(); MAX_PAIR_GAP + 1]), []);
    }

    #[test]
    fn code_forms_addresses_from_adr_and_adjacent_pairs() {
        let adrp = insn(0x40_0214, "adrp", "x0, 0x400000");
        assert_eq!(materialized(None, &insn(0x40_0174, "adr", "x0, 0x400180")), Some(0x40_0180));
        assert_eq!(materialized(Some(&adrp), &insn(0x40_0218, "add", "x0, x0, #0x100")), Some(0x40_0100));
        assert_eq!(materialized(Some(&adrp), &insn(0x40_0218, "add", "x1, x2, #0x100")), None);
        assert_eq!(materialized(Some(&adrp), &insn(0x40_0218, "add", "x0, x0, x3")), None);
        let auipc = insn(0x1_1276, "auipc", "a2,0xfffff");
        assert_eq!(materialized(Some(&auipc), &insn(0x1_127a, "addi", "a2,a2,-0xe6")), Some(0x1_0190));
        let auipc = insn(0x1_1220, "auipc", "a0,0x0");
        assert_eq!(materialized(Some(&auipc), &insn(0x1_1224, "addi", "a0,a0,0x44")), Some(0x1_1264));
        assert_eq!(materialized(None, &insn(0x1_1224, "addi", "a0,a0,0x44")), None);
    }
}
