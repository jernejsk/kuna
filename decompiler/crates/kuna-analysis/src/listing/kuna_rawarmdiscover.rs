//! Raw ARM32 inventory and decode context are different kinds of evidence.
//! Keep the established stateful sweep and descent as candidate-entry evidence,
//! but do not publish the context from guesses made in data. If anything wrote
//! context, walk the explicit roots again from the clean input mode, carrying
//! the mode on each edge rather than inheriting writes from unrelated bytes.
//! Extents and call-result evidence are read from a partition decoded in the
//! modes the decompiler will use.
//!
//! The sweep and the candidate walk hold `TMode` as the proof walk does. A
//! `BLX` commits its target's mode into the context database, which fills it
//! up to the next set point: every byte above a target the sweep had already
//! passed, the rest of the calling Thumb function included, then decoded as
//! A32, so calls after the first `BLX` were lost, and a function the seeds do
//! not reach listed none of the A32 functions it calls. Each edge now carries
//! its mode instead, a `BLX` switching it along its own flow only, as Ghidra's
//! `ArmAnalyzer` sets `TMode` at the target address alone.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use kuna_base::address::Address;
use kuna_base::space::AddrSpace;
use kuna_decomp::architecture::Architecture;
use kuna_decomp::kuna_callerreads::RawThumbCallReturns;
use kuna_decomp::kuna_fasthash::{FxHashMap, FxHashSet};
use kuna_num::opcodes::OpCode;
use kuna_sleigh::translate::Translate;
use smallvec::SmallVec;

use super::classify::{Classified, absolute_branch_target};
use super::kuna_armwalkmode::{ModeField, RETURN_SEARCH_LIMIT, ReturnSearch, return_evidence};
use super::kuna_constjump::ConstJumps;
use super::kuna_decodememo::DecodeMemo;
use super::kuna_rawdiscover::{RawDiscovery, endless_functions, measure_declared_roots, sweep_call_targets};
use super::model::RawOp;
use super::walk::in_exec;
use super::{Listing, kuna_callerreads, kuna_rawextent};
use crate::pass::{ContextPaint, NoReturnFact};

/// The input mode at each address: the `TMode` the load painted (the
/// region's mode or the load's), read before discovery writes anything.
#[derive(Clone, Copy)]
struct Hints<'a> {
    arch: &'a Architecture,
    space: &'a Rc<AddrSpace>,
    field: &'a ModeField,
}

impl Hints<'_> {
    fn at(&self, addr: u64) -> u32 {
        self.field.get(self.arch, self.space, addr)
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn discover(
    arch: &Architecture,
    translate: &dyn Translate,
    space: &Rc<AddrSpace>,
    ranges: &[(u64, u64)],
    seeds: &[u64],
    stated: &BTreeMap<u64, u32>,
    assertion_roots: &mut BTreeSet<u64>,
    declared: &[u64],
    memo: Option<&super::kuna_rawdiscover::SweepMemo>,
) -> Option<RawDiscovery> {
    if !arch.input_arm_isa_override || !crate::loadimage_object::is_arm32_language(&arch.archid) {
        return None;
    }
    let field = ModeField::from_arch(arch)?;
    let hints = Hints { arch, space, field: &field };
    // A start stated in a mode its address does not default to needs the
    // proof walk to place that mode.
    let stated_alternate = stated.iter().any(|(&addr, &mode)| in_exec(ranges, addr) && mode != hints.at(addr));
    let scratch = translate.context_scope()?;
    scratch.protect_variable(b"TMode").ok()?;
    let decodes = memo.map_or_else(|| Rc::new(DecodeMemo::flows_only(ranges)), |memo| memo.decodes(ranges));
    let mut changed_context = false;
    let mut swept_modes: Vec<(u64, u32)> = Vec::new();
    let plan = proven_modes(arch, translate, space, &field, hints, &decodes, ranges, seeds, stated);
    let mut entries = match memo.and_then(|memo| memo.get(ranges)) {
        _ if !plan.is_empty() => {
            changed_context = true;
            swept_modes = sweep_in_modes(arch, translate, space, &field, &decodes, ranges, &plan);
            swept_modes.iter().map(|&(target, _)| target).collect()
        }
        Some(sweep) => {
            changed_context = sweep.changed_context;
            swept_modes = sweep.modes;
            sweep.targets
        }
        None => {
            let align = |addr: u64| if hints.at(addr) == 0 { 4 } else { 2 };
            let targets = sweep_call_targets(translate, space, ranges, None, Some(&decodes), align, |reused| {
                if reused {
                    return;
                }
                let commits = translate.last_context_commits();
                if !commits.is_empty() {
                    changed_context = true;
                    swept_modes.extend(field.commits(&commits));
                }
            });
            if let Some(memo) = memo {
                memo.keep(super::kuna_rawdiscover::ArmSweep {
                    ranges: ranges.to_vec(),
                    targets: targets.clone(),
                    modes: swept_modes.clone(),
                    changed_context,
                });
            }
            targets
        }
    };
    // The sweep reads data as code too, so its targets have to look like starts.
    let image = ImageCode::new(arch, translate, space);
    // Where the seeds prove no Thumb code in A32 input, a `blx` in a table has to
    // name a frame to count.
    swept_modes.retain(|&(target, mode)| {
        image.may_start(target, mode, hints.at(target))
            && (mode == 0 || !plan.is_empty() || hints.at(target) != 0 || image.pushes_lr(target))
    });
    let stated_mode: BTreeSet<u64> = swept_modes.iter().map(|&(target, _)| target).collect();
    entries.retain(|target| {
        stated_mode.contains(target) || plan.is_empty() && image.may_start(*target, hints.at(*target), hints.at(*target))
    });
    entries.extend_from_slice(seeds);
    entries.sort_unstable();
    entries.dedup();
    // A seed starts in the mode it states, else in its input mode; a swept
    // call target in the one mode the sweep's calls gave it.
    swept_modes.sort_unstable();
    swept_modes.dedup();
    let mut sorted_seeds = seeds.to_vec();
    sorted_seeds.sort_unstable();
    let roots: Vec<ModeAddress> = entries
        .iter()
        .map(|&addr| {
            let lo = swept_modes.partition_point(|&(at, _)| at < addr);
            let hi = swept_modes.partition_point(|&(at, _)| at <= addr);
            let seed = sorted_seeds.binary_search(&addr).is_ok();
            let mode = match (stated.get(&addr), &swept_modes[lo..hi]) {
                (Some(&mode), _) if seed => mode,
                (_, &[(_, mode)]) if !seed => mode,
                (_, &[_, _, ..]) if !seed => painted_value(&plan, addr).unwrap_or_else(|| hints.at(addr)),
                _ => hints.at(addr),
            };
            ModeAddress { addr, mode }
        })
        .collect();
    let mut walk = Walk::new(arch, translate, space, &field, hints, &decodes);
    walk.functions.extend(roots.iter().map(|&location| Item { location, called: false }));
    walk.call_modes.extend(
        roots.iter().filter(|root| root.mode != hints.at(root.addr)).map(|root| (root.addr, root.mode)),
    );
    walk.run(ranges, None, &mut changed_context);
    drop(scratch);
    entries.clear();
    entries.extend(walk.visited_functions.iter().map(|item| item.location.addr));
    let mut mode_paints = Vec::new();
    let mut entry_modes = Vec::new();

    // A stated start whose code runs on into input of the other mode, or a
    // register jump to a constant that switches, decodes in a mode the input
    // does not give without committing one.
    let decoded_alternate = changed_context
        || stated_alternate
        || walk.visited.iter().any(|location| location.mode != hints.at(location.addr));
    if decoded_alternate {
        // A commit-free compatibility walk already used the input modes
        // throughout. Otherwise even a non-mode write could have hidden a
        // seed-reached edge, so the decision does not depend on spotting BLX.
        let scratch = translate.context_scope()?;
        scratch.protect_variable(b"TMode").ok()?;
        walk.visited_functions.clear();
        let coverage = proof_coverage(ranges);
        let mut proof = Proof::default();
        walk.enqueue_roots(seeds, stated);
        walk.functions.sort_unstable_by_key(|item| item.location.addr);
        walk.run(&coverage, Some(&mut proof), &mut changed_context);
        entries.extend(walk.visited_functions.iter().map(|item| item.location.addr));
        entries.sort_unstable();
        entries.dedup();
        // A declared function bounds the mode spans as an entry does.
        let starts = if declared.is_empty() {
            Cow::Borrowed(entries.as_slice())
        } else {
            let mut starts = [entries.as_slice(), declared].concat();
            starts.sort_unstable();
            starts.dedup();
            Cow::Owned(starts)
        };
        mode_paints = proof.mode_paints(&coverage, hints, &starts);
        let alternate = alternate_spans(&mode_paints, hints);
        push_entry_stops(&starts, &alternate, &coverage, hints, &mut mode_paints);
        // An entry no proven call reaches takes the one mode the candidate
        // walk's calls gave it; a seed's input hint alone is no evidence.
        let proven: FxHashSet<u64> = walk.visited_functions.iter()
            .filter(|item| item.called)
            .map(|item| item.location.addr)
            .collect();
        let mut call_modes = std::mem::take(&mut walk.call_modes);
        call_modes.sort_unstable();
        call_modes.dedup();
        for group in call_modes.chunk_by(|a, b| a.0 == b.0) {
            // Calls that disagree leave it to the mode the sweep read it in.
            let (addr, value) = match *group {
                [only] => only,
                _ => match painted_value(&plan, group[0].0) {
                    Some(value) => (group[0].0, value),
                    None => continue,
                },
            };
            if value != hints.at(addr)
                && !stated.contains_key(&addr)
                && entries.binary_search(&addr).is_ok()
                && !proven.contains(&addr)
                && !painted(&alternate, addr)
            {
                entry_modes.push(ContextPaint { addr, end: None, var: "TMode", value });
            }
        }
        // Such an entry's mode fills forward from it, so a branch back out of
        // it, to a body no entry names (`b.w` to a shared tail), needs the mode
        // at its target, where the sweep read those bytes in that mode too.
        let mut branch_modes = std::mem::take(&mut walk.branch_modes);
        branch_modes.sort_unstable();
        branch_modes.dedup();
        let mut marks: Vec<(u64, u32)> = mode_paints.iter()
            .flat_map(|paint| [Some((paint.addr, paint.value)), paint.end.map(|end| (end, hints.at(end)))])
            .flatten()
            .chain(entry_modes.iter().map(|paint| (paint.addr, paint.value)))
            .collect();
        marks.sort_by_key(|&(addr, _)| addr);
        for (addr, value) in branch_modes {
            let next = marks.partition_point(|&(at, _)| at <= addr);
            let placed = next.checked_sub(1).map_or_else(|| hints.at(addr), |last| marks[last].1);
            if value != hints.at(addr)
                && value != placed
                && !stated.contains_key(&addr)
                && !painted(&alternate, addr)
                && painted_value(&plan, addr) == Some(value)
            {
                entry_modes.push(ContextPaint { addr, end: None, var: "TMode", value });
                marks.insert(next, (addr, value));
            }
        }
        // A start's own mode beats every other: where the spans leave it in
        // another, set it at the start, up to the next entry stop.
        for (&addr, &value) in stated {
            let placed = painted_value(&alternate, addr).unwrap_or_else(|| hints.at(addr));
            if value != placed && in_exec(&coverage, addr) {
                entry_modes.push(ContextPaint { addr, end: None, var: "TMode", value });
            }
        }
    }

    entries.sort_unstable();
    entries.dedup();
    let thumb_input = ranges.iter().any(|&(lo, _)| hints.at(lo) == 1);
    let (flow_ends, call_returns, noreturn, listing) = listing_evidence(
        arch, translate, space, ranges, &entries, &mode_paints, &entry_modes, thumb_input,
        std::mem::take(assertion_roots), &decodes,
    );
    // The decompiler reads the same modes: an entry's point paint fills its
    // body up to the next entry stop, so it goes after the bounded paints.
    mode_paints.extend(entry_modes);
    Some(RawDiscovery {
        entries,
        dos_exits: Default::default(),
        noreturn,
        flow_ends,
        call_returns,
        mode_paints,
        listing,
        context_clean: true,
    })
}

/// The bytes one content check of [`proven_modes`] covers.
const SWEEP_BLOCK: u64 = 128;

/// How many nonzero words it takes to tell the mode of a block.
const SWEEP_WORDS: u32 = 6;

/// How many bytes of nothing but text are not swept.
const TEXT_BLOCK: u64 = 32;

/// The modes to sweep `ranges` in, as sorted spans over all of them, or none
/// when the code the seeds prove never leaves its input mode and the input
/// modes stand. `--isa` states how an image starts, and an A32 boot stub is
/// often followed by nothing but Thumb: swept as A32, that code gives calls that
/// do not exist and hides those that do. A span is what the seeds prove; between
/// two of them the bytes decide, since most A32 words carry the condition AL.
#[allow(clippy::too_many_arguments)]
fn proven_modes(
    arch: &Architecture,
    translate: &dyn Translate,
    space: &Rc<AddrSpace>,
    field: &ModeField,
    hints: Hints<'_>,
    decodes: &DecodeMemo,
    ranges: &[(u64, u64)],
    seeds: &[u64],
    stated: &BTreeMap<u64, u32>,
) -> Vec<(u64, u64, u32)> {
    let coverage = proof_coverage(ranges);
    let mut proof = Proof::default();
    let mut walk = Walk::new(arch, translate, space, field, hints, decodes);
    walk.enqueue_roots(seeds, stated);
    walk.run(&coverage, Some(&mut proof), &mut true);
    if !proof.has_alternate {
        return Vec::new();
    }
    let mut proven: Vec<(u64, u64, u32)> =
        proof.decoded.iter().map(|(at, insn)| (at.addr, at.addr + u64::from(insn.len), at.mode)).collect();
    proven.sort_unstable();
    let image = ImageCode::new(arch, translate, space);
    let mut plan: Vec<(u64, u64, u32)> = Vec::new();
    let mut push = |lo: u64, hi: u64, mode: u32| match plan.last_mut() {
        Some(last) if last.1 == lo && last.2 == mode => last.1 = hi,
        _ => plan.push((lo, hi, mode)),
    };
    for &(lo, end) in coverage.iter() {
        let first = proven.partition_point(|&(at, _, _)| at < lo);
        let last = proven.partition_point(|&(at, _, _)| at < end);
        let mut cur = lo;
        let mut before = None;
        for &(at, next, mode) in proven[first..last].iter().chain(&[(end, end, 0)]) {
            while cur < at {
                let stop = at.min((cur / SWEEP_BLOCK + 1) * SWEEP_BLOCK);
                // A pool or a pad between two instructions decides nothing.
                let mode = if at != end && at - cur < 16 { mode } else {
                    // Proven code on both sides in one mode speaks for the gap.
                    let between = before.filter(|&before| at == end || before == mode);
                    image
                        .looks_like(cur.next_multiple_of(4).min(stop), stop, between == Some(0))
                        .or(between)
                        .unwrap_or_else(|| hints.at(cur))
                };
                push(cur, stop, mode);
                cur = stop;
            }
            if next > cur {
                push(cur, next, mode);
                cur = next;
            }
            before = Some(mode);
        }
    }
    plan
}

/// What the bytes of an image look like, where no flow says what they are.
struct ImageCode<'a> {
    loader: Rc<std::cell::RefCell<Box<dyn kuna_sleigh::loadimage::LoadImage>>>,
    space: &'a Rc<AddrSpace>,
    /// The byte of a word that holds an A32 condition.
    top: usize,
}

impl<'a> ImageCode<'a> {
    fn new(arch: &Architecture, translate: &dyn Translate, space: &'a Rc<AddrSpace>) -> Self {
        ImageCode { loader: arch.translate().loader_rc(), space, top: if translate.is_big_endian() { 0 } else { 3 } }
    }

    fn bytes(&self, at: u64, len: u64) -> Option<Vec<u8>> {
        let mut bytes = vec![0; len as usize];
        self.loader.borrow_mut().load_fill(&mut bytes, &Address::new(Rc::clone(self.space), at)).ok()?;
        Some(bytes)
    }

    fn is_text(&self, at: u64, len: u64) -> bool {
        self.bytes(at, len)
            .is_some_and(|bytes| bytes.iter().all(|&byte| byte == 0 || matches!(byte, 9..=13 | 0x20..=0x7e)))
    }

    /// Whether the Thumb instruction at `target` pushes `lr`, in either size.
    fn pushes_lr(&self, target: u64) -> bool {
        self.bytes(target, 4).is_some_and(|code| {
            let half = |at: usize| u16::from_le_bytes(if self.top == 0 { [code[at + 1], code[at]] } else { [code[at], code[at + 1]] });
            half(0) & 0xff00 == 0xb500 || half(0) == 0xe92d && half(2) & 0x4000 != 0
        })
    }

    /// How many words from `at` say something, and how many of them carry the A32
    /// condition AL. Zero says nothing, nor does a coprocessor word (`EC` to
    /// `EF`): floating-point code has that byte there in either mode.
    fn conditions(&self, at: u64, len: u64) -> Option<(u32, u32)> {
        let bytes = self.bytes(at, len)?;
        let words = bytes.chunks_exact(4).filter(|word| word.iter().any(|&byte| byte != 0) && !(0xec..=0xef).contains(&word[self.top]));
        Some(words.fold((0, 0), |(set, always), word| (set + 1, always + u32::from(word[self.top] >> 4 == 0xe))))
    }

    /// The mode of the word-aligned bytes `[lo, hi)`: A32 where most of the
    /// nonzero words carry the condition AL, or `None` where too few are set to
    /// tell. Pools and conditional code thin out the ALs of A32 code, so with
    /// `within_a32` it takes near none of them to say Thumb.
    fn looks_like(&self, lo: u64, hi: u64, within_a32: bool) -> Option<u32> {
        let (set, always) = self.conditions(lo, hi - lo)?;
        let share = if within_a32 { 5 } else { 2 };
        (set >= SWEEP_WORDS).then(|| u32::from(share * always <= set))
    }

    /// Whether code may start at `target` in `mode`: it is not text, an A32
    /// function's first instruction is not conditional, and in A32 input (`hint`) a
    /// Thumb one's first bytes are not A32 code.
    fn may_start(&self, target: u64, mode: u32, hint: u32) -> bool {
        if self.is_text(target, 16) {
            return false;
        }
        if mode == 0 {
            return target.is_multiple_of(4) && self.bytes(target, 4).is_some_and(|word| word[self.top] >> 4 == 0xe);
        }
        let (set, always) = self.conditions(target & !3, 32).unwrap_or_default();
        hint != 0 || set < 4 || 2 * always <= set
    }
}

/// The target of every direct call in `ranges` swept in the modes of `plan`,
/// with the mode the call gives it.
/// Text is not swept.
fn sweep_in_modes(
    arch: &Architecture,
    translate: &dyn Translate,
    space: &Rc<AddrSpace>,
    field: &ModeField,
    decodes: &DecodeMemo,
    ranges: &[(u64, u64)],
    plan: &[(u64, u64, u32)],
) -> Vec<(u64, u32)> {
    let image = ImageCode::new(arch, translate, space);
    let mut reads = field.read_override(translate);
    let mut ops = Vec::new();
    let mut out = Vec::new();
    for &(lo, hi, mode) in plan {
        reads.set(Some(mode));
        let align = if mode == 0 { 4 } else { 2 };
        let mut vma = lo.next_multiple_of(align);
        let mut text_until = lo;
        while vma < hi {
            if vma >= text_until {
                text_until = vma + TEXT_BLOCK;
                if text_until <= hi && image.is_text(vma, TEXT_BLOCK) {
                    vma = text_until;
                    continue;
                }
            }
            let Ok((len @ 1.., flow, reused)) = decodes.flow(translate, space, vma, &mut ops) else {
                vma += align;
                continue;
            };
            if !flow.calls().is_empty() {
                let commits = if reused { Vec::new() } else { translate.last_context_commits() };
                out.extend(
                    flow.calls().iter().filter(|&&target| in_exec(ranges, target))
                        .map(|&target| (target, field.successor(target, mode, &commits))),
                );
            }
            vma += u64::from(len);
        }
    }
    out
}

/// The flow ends, Thumb call-result reads, no-return functions and declared-root extents that the
/// ordinary raw path reads from its partition, and the partition unless a
/// declared root's measurement consumed it. Decode that partition with
/// `mode_paints` applied and TMode held, inside a scope that is discarded
/// afterwards. An entry the seeds do not reach is decoded from the one mode
/// the candidate walk's calls gave it (`entry_modes`), as the decompiler will.
#[allow(clippy::too_many_arguments)]
fn listing_evidence(
    arch: &Architecture,
    translate: &dyn Translate,
    space: &Rc<AddrSpace>,
    ranges: &[(u64, u64)],
    entries: &[u64],
    mode_paints: &[ContextPaint],
    entry_modes: &[ContextPaint],
    thumb_input: bool,
    assertion_roots: BTreeSet<u64>,
    decodes: &DecodeMemo,
) -> (Option<BTreeMap<u64, u64>>, RawThumbCallReturns, Vec<NoReturnFact>, Option<Listing>) {
    let Some(scope) = translate.context_scope() else { return (None, Default::default(), Vec::new(), None) };
    for paint in mode_paints.iter().chain(entry_modes) {
        let begin = Address::new(Rc::clone(space), paint.addr);
        let _ = arch.with_context_db_mut(|db| match paint.end {
            Some(end) => {
                let end = Address::new(Rc::clone(space), end);
                db.set_variable_region(paint.var.as_bytes(), &begin, &end, paint.value)
            }
            None => db.set_variable(paint.var.as_bytes(), &begin, paint.value),
        });
    }
    if scope.protect_variable(b"TMode").is_err() {
        return (None, Default::default(), Vec::new(), None);
    }
    let listing = Listing::build_raw_reusing(arch, translate, space, ranges, entries, decodes);
    let ends = kuna_rawextent::measure_arm(arch, translate, space, &listing, entries, None);
    let mut flow_ends = (!ends.is_empty()).then_some(ends);
    let call_returns = if thumb_input { kuna_callerreads::raw_call_returns(&listing) } else { Default::default() };
    let noreturn = endless_functions(arch, &listing);
    let mut partition = Some(listing);
    measure_declared_roots(
        arch, translate, space, ranges, &mut partition, entries, entries, assertion_roots, &mut flow_ends,
    );
    (flow_ends, call_returns, noreturn, partition)
}

struct Walk<'a> {
    translate: &'a dyn Translate,
    space: &'a Rc<AddrSpace>,
    field: &'a ModeField,
    hints: Hints<'a>,
    decodes: &'a DecodeMemo,
    ops: Vec<RawOp>,
    functions: Vec<Item>,
    pending: Vec<Item>,
    visited: FxHashSet<ModeAddress>,
    visited_functions: FxHashSet<Item>,
    /// The `TMode` each direct call of the candidate walk gave its target.
    call_modes: Vec<(u64, u32)>,
    /// The mode each branch of the candidate walk carries to its target.
    branch_modes: Vec<(u64, u32)>,
    /// A register jump or call to a constant takes the mode its target states.
    jumps: Option<ConstJumps>,
}

impl<'a> Walk<'a> {
    fn new(
        arch: &Architecture,
        translate: &'a dyn Translate,
        space: &'a Rc<AddrSpace>,
        field: &'a ModeField,
        hints: Hints<'a>,
        decodes: &'a DecodeMemo,
    ) -> Self {
        Walk {
            translate, space, field, hints, decodes,
            ops: Vec::new(), functions: Vec::new(), pending: Vec::new(),
            visited: FxHashSet::default(), visited_functions: FxHashSet::default(), call_modes: Vec::new(),
            branch_modes: Vec::new(),
            jumps: ConstJumps::new(arch, translate),
        }
    }

    /// Each root in the mode it states, else its input mode. A stated mode is
    /// evidence, as a call's is, even where its address defaults to it: the
    /// default may hold only at the start (an A32 exception slot whose code
    /// runs on into Thumb input).
    fn enqueue_roots(&mut self, roots: &[u64], stated: &BTreeMap<u64, u32>) {
        let hints = self.hints;
        self.functions.extend(roots.iter().map(|&addr| {
            let hint = hints.at(addr);
            let (mode, called) = match stated.get(&addr) {
                Some(&mode) => (mode, true),
                None => (hint, false),
            };
            Item { location: ModeAddress { addr, mode }, called }
        }));
    }

    fn next(&mut self) -> Option<Item> {
        self.pending.pop().or_else(|| {
            while let Some(item) = self.functions.pop() {
                if self.visited_functions.insert(item) {
                    return Some(item);
                }
            }
            None
        })
    }

    /// The raw inventory needs only addresses, not a Listing's instruction,
    /// function or reference models. Use the same two-level worklist for both
    /// traversals, and the Listing's classifier and executable admission rule.
    /// Both carry the mode on each edge, in the legacy LIFO decode order.
    fn run(&mut self, coverage: &[(u64, u64)], mut proof: Option<&mut Proof>, changed_context: &mut bool) {
        let mut reads = self.field.read_override(self.translate);
        let mut return_budget = RETURN_SEARCH_LIMIT;
        loop {
            while let Some(item) = self.next() {
                let ModeAddress { addr, mode } = item.location;
                if !in_exec(coverage, addr) {
                    continue;
                }
                if let Some(proof) = &mut proof {
                    let alignment = if mode == 0 { 4 } else { 2 };
                    if !addr.is_multiple_of(alignment) || proof.revisit(item, &mut self.pending) {
                        continue;
                    }
                } else if !self.visited.insert(item.location) {
                    continue;
                }
                reads.set(Some(mode));
                let decoded = self.decodes.flow(self.translate, self.space, addr, &mut self.ops);
                let reused = matches!(decoded, Ok((_, _, true)));
                if proof.is_none() && !*changed_context && !reused {
                    *changed_context = !self.translate.last_context_commits().is_empty();
                }
                let Ok((len @ 1.., flow, _)) = decoded else {
                    if proof.is_none() {
                        self.visited.remove(&item.location);
                    }
                    continue;
                };
                if proof.is_some() && !contains_span(coverage, addr, u64::from(len)) {
                    continue;
                }
                let transfer = if flow.flow.is_computed {
                    self.const_transfer(item.location, coverage, proof.as_deref())
                } else {
                    None
                };
                let mut jump = None;
                if let Some(transfer) = transfer {
                    let location = ModeAddress { addr: transfer.target, mode: transfer.mode };
                    jump = (!transfer.call).then_some(location);
                    if proof.is_none() {
                        self.call_modes.push((transfer.target, transfer.mode));
                    }
                    self.functions.push(Item { location, called: proof.is_some() });
                }
                let mut callee = None;
                if !flow.calls().is_empty() {
                    let commits =
                        if reused { Vec::new() } else { self.translate.last_context_commits() };
                    for &target in flow.calls() {
                        if !in_exec(coverage, target) {
                            continue;
                        }
                        let target_mode = self.field.successor(target, mode, &commits);
                        if proof.is_none() {
                            self.call_modes.push((target, target_mode));
                        }
                        let location = ModeAddress { addr: target, mode: target_mode };
                        self.functions.push(Item { location, called: proof.is_some() });
                        callee.get_or_insert(location);
                    }
                }
                if let Some(proof) = &mut proof {
                    let hint = self.hints.at(addr);
                    proof.record(item, len, flow, (callee, jump), hint, &self.ops, &mut self.pending);
                } else {
                    self.branch_modes.extend(flow.branches().iter().map(|&target| (target, mode)));
                    push_successors(item, &flow, &mut self.pending);
                }
            }
            if !proof.as_mut().is_some_and(|proof| proof.resume(&mut self.pending, &mut return_budget)) {
                break;
            }
        }
    }
}

impl Walk<'_> {
    /// The constant target of the register jump or call decoded at `at`.
    fn const_transfer(
        &self,
        at: ModeAddress,
        coverage: &[(u64, u64)],
        proof: Option<&Proof>,
    ) -> Option<super::kuna_constjump::ConstTransfer> {
        let decoded = |addr: u64| {
            let location = ModeAddress { addr, mode: at.mode };
            self.visited.contains(&location) || proof.is_some_and(|proof| proof.decoded.contains_key(&location))
        };
        self.jumps.as_ref()?.resolve(self.translate, self.space, at.addr, at.mode, &decoded, coverage)
    }
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct ModeAddress {
    addr: u64,
    mode: u32,
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct Item {
    location: ModeAddress,
    called: bool,
}

fn push_successors(item: Item, flow: &Classified, pending: &mut Vec<Item>) {
    push_targets(item, flow.branches().iter().chain(&flow.fall_through), pending);
}

fn push_targets<'a>(item: Item, targets: impl Iterator<Item = &'a u64>, pending: &mut Vec<Item>) {
    pending.extend(targets.map(|&addr| Item {
        location: ModeAddress { addr, ..item.location },
        ..item
    }));
}

struct ProofInsn {
    len: u32,
    called: bool,
    returns: bool,
    /// A jump whose targets the walk does not know (a `tbb` table).
    unresolved: bool,
    /// The constant target of a register jump, which may switch the mode.
    jump: Option<ModeAddress>,
    branches: SmallVec<[u64; 1]>,
    fall_through: Option<u64>,
}

impl ProofInsn {
    fn successors(&self) -> impl Iterator<Item = &u64> {
        self.branches.iter().chain(&self.fall_through)
    }
}

#[derive(Default)]
struct Proof {
    decoded: FxHashMap<ModeAddress, ProofInsn>,
    held: Vec<(ModeAddress, u64, ModeAddress)>,
    returns: ReturnSearch<ModeAddress>,
    has_alternate: bool,
}

impl Proof {
    fn revisit(&mut self, item: Item, pending: &mut Vec<Item>) -> bool {
        let Some(insn) = self.decoded.get_mut(&item.location) else { return false };
        if item.called && !insn.called {
            insn.called = true;
            push_targets(item, insn.successors(), pending);
        }
        true
    }

    fn record(
        &mut self,
        item: Item,
        len: u32,
        mut flow: Classified,
        (callee, jump): (Option<ModeAddress>, Option<ModeAddress>),
        hint: u32,
        ops: &[RawOp],
        pending: &mut Vec<Item>,
    ) {
        // Only a direct call names a callee whose return the walk can check.
        // An operation (`dmb`, `cpsid`) or an indirect call falls through, as
        // in the object walk; dropping it would leave the rest of an
        // alternate-mode body to decode in the input mode.
        if let Some(next) = flow.fall_through.filter(|&next| {
            !flow.calls().is_empty()
                && !ops.iter().any(|op| {
                    op.opcode == OpCode::CPUI_CBRANCH && absolute_branch_target(op) == Some(next)
                })
        }) {
            flow.fall_through = None;
            if let Some(callee) = callee {
                self.held.push((item.location, next, callee));
            }
        }
        push_successors(item, &flow, pending);
        self.has_alternate |= item.location.mode != hint;
        self.decoded.insert(item.location, ProofInsn {
            len,
            called: item.called,
            returns: return_evidence(flow.flow, false),
            unresolved: return_evidence(flow.flow, true) && !flow.flow.is_terminal && jump.is_none(),
            jump,
            branches: SmallVec::from_slice(flow.branches()),
            fall_through: flow.fall_through,
        });
    }

    /// Like the object walk, give callees a chance to establish a return.
    /// Unlike the object walk, an unresolved or budget-exhausted edge supplies
    /// no proof. Charge blocked-edge reconsideration against the same budget.
    /// A call never shown to return stays in `held`.
    fn resume(&mut self, pending: &mut Vec<Item>, budget: &mut usize) -> bool {
        self.held.retain(|&(caller, next, callee)| {
            if *budget == 0 {
                return true;
            }
            *budget -= 1;
            if !self.returns.find(callee, budget, false, |at, successors| {
                let Some(insn) = self.decoded.get(&at) else { return false };
                if insn.returns {
                    return true;
                }
                successors.extend(insn.successors().map(|&addr| ModeAddress { addr, ..at }));
                successors.extend(insn.jump);
                false
            }) {
                return true;
            }
            let insn = self.decoded.get_mut(&caller).expect("held caller is decoded");
            insn.fall_through = Some(next);
            pending.push(Item {
                location: ModeAddress { addr: next, ..caller }, called: insn.called,
            });
            false
        });
        !pending.is_empty()
    }

    /// A seed's initial hint is weaker than a direct call's mode. When two
    /// call-backed instruction spans overlap, retain the hint there rather
    /// than treating the opposite-mode decode as the only one with evidence.
    /// The hint is the input mode at each address, so both modes can be the
    /// alternate one, each in the code whose input mode is the other.
    fn mode_paints(self, coverage: &[(u64, u64)], hints: Hints<'_>, entries: &[u64]) -> Vec<ContextPaint> {
        if !self.has_alternate {
            return Vec::new();
        }
        let mut open: Vec<ModeAddress> = self.held.iter().map(|&(caller, ..)| caller).collect();
        open.extend(self.decoded.iter().filter(|(_, insn)| insn.unresolved).map(|(&at, _)| at));
        let mut hint_spans = Vec::new();
        let mut alternate: [Vec<(u64, u64)>; 2] = [Vec::new(), Vec::new()];
        let mut by_mode: [Vec<(u64, u64)>; 2] = [Vec::new(), Vec::new()];
        for (at, insn) in self.decoded {
            if !insn.called || at.mode > 1 {
                continue;
            }
            let span = (at.addr, at.addr + u64::from(insn.len));
            if at.mode == hints.at(at.addr) {
                hint_spans.push(span);
                by_mode[at.mode as usize].push(span);
            } else {
                alternate[at.mode as usize].push(span);
            }
        }
        if alternate.iter().all(Vec::is_empty) {
            return Vec::new();
        }
        merge_spans(&mut hint_spans);
        for spans in &mut by_mode {
            merge_spans(spans);
        }
        for (mode, spans) in alternate.iter_mut().enumerate() {
            spans.sort_unstable();
            let mut opposing = by_mode[mode ^ 1].iter().copied().peekable();
            spans.retain(|&(start, end)| {
                while opposing.peek().is_some_and(|&(_, hi)| hi <= start) {
                    opposing.next();
                }
                !opposing.peek().is_some_and(|&(lo, _)| lo < end)
            });
            merge_sorted_spans(spans);
        }
        // A gap may not be bridged across code of the other mode either.
        for mode in 0..2 {
            let mut blockers = [hint_spans.as_slice(), alternate[mode ^ 1].as_slice()].concat();
            merge_spans(&mut blockers);
            bridge_gaps(&mut alternate[mode], &blockers, entries, coverage);
            let open = open.iter().filter(|at| at.mode as usize == mode).map(|at| at.addr);
            extend_open_tails(&mut alternate[mode], open, &blockers, entries, coverage);
        }
        let mut spans: Vec<(u64, u64, u32)> = alternate
            .iter()
            .enumerate()
            .flat_map(|(mode, spans)| spans.iter().map(move |&(lo, hi)| (lo, hi, mode as u32)))
            .collect();
        spans.sort_unstable();
        let mut paints = Vec::new();
        for (i, &(addr, end, value)) in spans.iter().enumerate() {
            paints.push(ContextPaint { addr, end: Some(end), var: "TMode", value });
            let next_starts_here = spans.get(i + 1).is_some_and(|&(next, _, _)| next == end);
            if in_exec(coverage, end) && !next_starts_here {
                paints.push(ContextPaint { addr: end, end: Some(end + 1), var: "TMode", value: hints.at(end) });
            }
        }
        paints
    }
}

/// The walk never decodes code reached only through a computed branch, such
/// as the cases of an A32 `add pc, pc, rN` or a Thumb `tbb` table. Join two
/// opposite-mode spans across a gap that holds no input-mode instruction a
/// call reached and no entry, so such a body keeps the mode of its function.
fn bridge_gaps(spans: &mut Vec<(u64, u64)>, hint_spans: &[(u64, u64)], entries: &[u64], coverage: &[(u64, u64)]) {
    let mut used = 0;
    for i in 0..spans.len() {
        let (start, end) = spans[i];
        if used != 0 {
            let gap = spans[used - 1].1..start;
            let hint = hint_spans.partition_point(|&(_, hi)| hi <= gap.start);
            let entry = entries.partition_point(|&addr| addr < gap.start);
            if hint_spans.get(hint).is_none_or(|&(lo, _)| lo >= gap.end)
                && entries.get(entry).is_none_or(|&addr| addr >= gap.end)
                && contains_span(coverage, gap.start, gap.end - gap.start)
            {
                spans[used - 1].1 = end;
                continue;
            }
        }
        spans[used] = (start, end);
        used += 1;
    }
    spans.truncate(used);
}

/// Code after a call never shown to return, or reached only through a jump
/// table, is not in the spans; past the last span of its function there is
/// nothing to bridge to. Extend that span to the next entry or the next
/// instruction proven in the other mode, so the rest of the function keeps
/// the mode its flow arrives in.
fn extend_open_tails(
    spans: &mut Vec<(u64, u64)>,
    open: impl Iterator<Item = u64>,
    blockers: &[(u64, u64)],
    entries: &[u64],
    coverage: &[(u64, u64)],
) {
    for at in open {
        let first = spans.partition_point(|&(_, hi)| hi <= at);
        if spans.get(first).is_none_or(|&(lo, _)| lo > at) {
            continue;
        }
        let limit = entries.get(entries.partition_point(|&addr| addr <= at)).copied().unwrap_or(u64::MAX);
        let last = spans.partition_point(|&(lo, _)| lo < limit) - 1;
        let end = spans[last].1;
        let blocker = blockers.get(blockers.partition_point(|&(_, hi)| hi <= end)).map_or(u64::MAX, |&(lo, _)| lo);
        let region = coverage.partition_point(|&(lo, _)| lo < end);
        if region != 0 {
            spans[last].1 = end.max(limit.min(blocker).min(coverage[region - 1].1));
        }
    }
    merge_sorted_spans(spans);
}

/// The private sweep's commits no longer split the program context, so a mode
/// the decompiler later commits at a call target would carry on to the next
/// explicitly set address, across every function after it. Set the input mode
/// explicitly at each entry outside an opposite-mode span, so such a commit
/// stops at the next entry.
fn push_entry_stops(
    entries: &[u64],
    alternate: &[(u64, u64, u32)],
    coverage: &[(u64, u64)],
    hints: Hints<'_>,
    paints: &mut Vec<ContextPaint>,
) {
    for &entry in entries {
        if !painted(alternate, entry) && in_exec(coverage, entry) {
            paints.push(ContextPaint { addr: entry, end: Some(entry + 1), var: "TMode", value: hints.at(entry) });
        }
    }
}

/// The sorted opposite-mode spans of `paints`, with their modes.
fn alternate_spans(paints: &[ContextPaint], hints: Hints<'_>) -> Vec<(u64, u64, u32)> {
    paints
        .iter()
        .filter(|paint| paint.value != hints.at(paint.addr))
        .filter_map(|paint| Some((paint.addr, paint.end?, paint.value)))
        .collect()
}

fn painted(alternate: &[(u64, u64, u32)], addr: u64) -> bool {
    painted_value(alternate, addr).is_some()
}

/// The mode the opposite-mode span holding `addr` paints there.
fn painted_value(alternate: &[(u64, u64, u32)], addr: u64) -> Option<u32> {
    let index = alternate.partition_point(|&(lo, _, _)| lo <= addr);
    (index != 0 && addr < alternate[index - 1].1).then(|| alternate[index - 1].2)
}

fn contains_span(coverage: &[(u64, u64)], addr: u64, len: u64) -> bool {
    let index = coverage.partition_point(|&(lo, _)| lo <= addr);
    index != 0 && addr.checked_add(len).is_some_and(|end| end <= coverage[index - 1].1)
}

fn proof_coverage(ranges: &[(u64, u64)]) -> Cow<'_, [(u64, u64)]> {
    if ranges.len() <= 1 {
        return Cow::Borrowed(ranges);
    }
    let mut coverage = ranges.to_vec();
    merge_spans(&mut coverage);
    Cow::Owned(coverage)
}

fn merge_spans(spans: &mut Vec<(u64, u64)>) {
    spans.sort_unstable();
    merge_sorted_spans(spans);
}

fn merge_sorted_spans(spans: &mut Vec<(u64, u64)>) {
    let mut used = 0;
    for i in 0..spans.len() {
        let (start, end) = spans[i];
        if used != 0 && start <= spans[used - 1].1 {
            spans[used - 1].1 = spans[used - 1].1.max(end);
        } else {
            spans[used] = (start, end);
            used += 1;
        }
    }
    spans.truncate(used);
}
