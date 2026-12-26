//! (kuna) The functions of a raw ARCompact image (P1 code/data partition).
//!
//! Only a pointer names many functions of a firmware image, and an overlay has
//! no entry of its own, so the direct calls of [`crate::listing::kuna_rawdiscover`]
//! reach about half of them. Its linear sweep also decodes the switch tables
//! that GCC places behind `j_s [rN]`, and lists the calls they decode to.
//!
//! This finder decodes nothing but functions. It walks each known one to its
//! end, the cases of its switches included ([`Finder::table`]). Code starts at a
//! word boundary and a linker packs it, so what follows the end of a function
//! is the next function or data. A candidate counts only when all of its code
//! decodes, holds together and ends ([`Finder::plausible`]). In order of
//! strength, the candidates are:
//!
//! 1. the callees of known functions, taken as they are;
//! 2. the word behind a function's end and its `nop_s` padding;
//! 3. the targets of the words outside the code, and of the swept calls;
//! 4. `push_s blink` or `push_s r13`, or the word behind a return, where nothing else explains
//!    the bytes.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use kuna_base::address::Address;
use kuna_base::space::AddrSpace;
use kuna_decomp::architecture::Architecture;
use kuna_sleigh::translate::Translate;

use super::{GapDecoder, ProbedInsn};
use crate::listing::FlowKind;

const NOP_S: u16 = 0x78e0;
const PUSH_S_BLINK: u16 = 0xc0f1;
const PUSH_S_R13: u16 = 0xc5e1;
/// `j_s [blink]` and `j_s.d [blink]`.
const RETURNS: [u16; 2] = [0x7ee0, 0x7fe0];
/// The instructions one function may have.
const MAX_INSNS: usize = 1 << 14;
/// The entries one switch table may have.
const MAX_CASES: u64 = 1024;
/// How far a switch reaches, and how far an unconditional jump stays local.
const MAX_LOCAL: u64 = 0x1_0000;
/// How far outside the image a call may go: an overlay calls the resident code.
const MAX_OUTSIDE: u64 = 0x10_0000;
/// The instructions before a computed jump that may load its table.
const TABLE_REACH: usize = 8;
/// The instructions before a jump that make it a tail call.
const MIN_BEFORE_TAIL: usize = 3;
/// The instructions that outweigh one place that is no code, in a function that
/// saves a register first.
const MIN_SOUND: usize = 16;
/// The shortest string behind a zero byte that no function starts in.
const MIN_TEXT: u64 = 2;
/// The shortest one behind anything else.
const MIN_LONE_TEXT: usize = 5;
/// The bytes a plausible function may leave unreached between its instructions.
const MAX_HOLE: u64 = 16;

/// Whether raw images of `archid` are read by this finder.
pub(crate) fn applies(archid: &str) -> bool {
    archid.starts_with("ARCompact:")
}

/// What the walk of one function found.
#[derive(Default)]
struct Body {
    /// Each instruction, or table, and its length.
    parts: BTreeMap<u64, u64>,
    end: u64,
    calls: BTreeSet<u64>,
    /// The words it loads relative to its own address.
    literals: BTreeSet<u64>,
    /// Where it jumps for good.
    tails: BTreeSet<u64>,
    /// It returns, or jumps to a computed address.
    returns: bool,
    /// The first address where it is no code, and why.
    broken: Option<(u64, &'static str)>,
}

struct Finder<'a> {
    arch: &'a Architecture,
    translate: &'a dyn Translate,
    code_space: &'a Rc<AddrSpace>,
    exec: &'a [(u64, u64)],
    big_endian: bool,
    bytes: Vec<(u64, Vec<u8>)>,
    known: BTreeMap<u64, Body>,
    /// The words any known function loads: some compilers put a pool of them
    /// behind a function or between its blocks.
    literals: BTreeSet<u64>,
    /// The candidates refused in this round, each with the end it was held to.
    refused: BTreeSet<(u64, u64)>,
    /// The functions no known one was seen to call when they were added.
    offered: BTreeSet<u64>,
}

/// The functions of the image in `exec`, from `seeds` and the `swept` call targets.
pub(crate) fn functions(
    arch: &Architecture,
    translate: &dyn Translate,
    code_space: &Rc<AddrSpace>,
    exec: &[(u64, u64)],
    seeds: &[u64],
    swept: &[u64],
) -> Vec<u64> {
    let byte = |at| arch.read_loadimage_value(&Address::new(Rc::clone(code_space), at), 1).map_or(0, |b| b as u8);
    let mut finder = Finder {
        arch,
        translate,
        code_space,
        exec,
        big_endian: translate.is_big_endian(),
        bytes: exec.iter().map(|&(lo, hi)| (lo, (lo..hi).map(byte).collect())).collect(),
        known: BTreeMap::new(),
        literals: BTreeSet::new(),
        refused: BTreeSet::new(),
        offered: BTreeSet::new(),
    };
    for &seed in seeds {
        finder.add(seed);
    }
    // An entry on the padding an overlay begins with is not its first function.
    for &seed in seeds {
        let start = finder.past_padding(seed);
        if start != seed && !finder.known.contains_key(&start) && finder.plausible(start, &finder.walk(start)) {
            finder.add(start);
        }
    }
    loop {
        // What was refused may jump to a function found since.
        finder.refused.clear();
        finder.pack();
        let mut found = false;
        for target in finder.pointed().into_iter().chain(swept.iter().copied()) {
            found |= finder.offer(target, false);
        }
        if !found && !finder.resume() {
            break;
        }
    }
    finder.merge();
    finder.known.into_keys().collect()
}

/// The word that `insn` at `at` loads from `[pcl,offset]`, where `.as` counts
/// the offset in units of what is loaded.
fn literal(at: u64, insn: &ProbedInsn) -> Option<u64> {
    if !insn.mnemonic.starts_with("ld") {
        return None;
    }
    let offset = insn.operands.split_once("[pcl")?.1.trim_start_matches([',', ' ']).strip_suffix(']')?;
    let (sign, digits) = match offset.strip_prefix('-') { Some(rest) => (-1, rest), None => (1, offset) };
    let offset = i64::from_str_radix(digits.strip_prefix("0x")?, 16).ok()?;
    let mut parts = insn.mnemonic.split('.');
    let scale = match parts.next()?.trim_end_matches("_s") {
        "ld" => 4,
        "ldh" | "ldw" => 2,
        _ => 1,
    };
    let offset = sign * offset * if parts.any(|part| part == "as") { scale } else { 1 };
    Some((at & !3).wrapping_add_signed(offset) & !3)
}

impl Finder<'_> {
    fn half(&self, at: u64) -> Option<u16> {
        let bytes = self.read(at, 2)?.try_into().ok()?;
        Some(if self.big_endian { u16::from_be_bytes(bytes) } else { u16::from_le_bytes(bytes) })
    }

    fn word(&self, at: u64) -> Option<u32> {
        let bytes = self.read(at, 4)?.try_into().ok()?;
        Some(if self.big_endian { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) })
    }

    fn read(&self, at: u64, len: usize) -> Option<&[u8]> {
        self.bytes.iter().find_map(|(base, bytes)| {
            let from = usize::try_from(at.checked_sub(*base)?).ok()?;
            bytes.get(from..from.checked_add(len)?)
        })
    }

    fn in_exec(&self, at: u64) -> bool {
        self.exec.iter().any(|&(lo, hi)| (lo..hi).contains(&at))
    }

    /// Whether `at` is near the image and not in it.
    fn outside(&self, at: u64) -> bool {
        !self.in_exec(at)
            && self.exec.iter().any(|&(lo, hi)| (lo.saturating_sub(MAX_OUTSIDE)..hi.saturating_add(MAX_OUTSIDE)).contains(&at))
    }

    /// The last known function at or before `at`, when `at` is inside it.
    fn inside(&self, at: u64) -> Option<u64> {
        self.known.range(..=at).next_back().filter(|(_, body)| at < body.end).map(|(&entry, _)| entry)
    }

    fn next_known(&self, at: u64) -> u64 {
        self.known.range(at + 1..).next().map_or(u64::MAX, |(&entry, _)| entry)
    }

    /// Whether a function starts at `at` behind a call that does not return:
    /// nothing else saves the return address again.
    fn restarts(&self, at: u64) -> bool {
        self.half(at.next_multiple_of(4)) == Some(PUSH_S_BLINK)
    }

    /// Whether `at` saves a register as the first instruction of a function does.
    fn saves(&self, at: u64) -> bool {
        matches!(self.half(at), Some(PUSH_S_BLINK | PUSH_S_R13))
    }

    /// Make `entry` a function, and every function it calls.
    fn add(&mut self, entry: u64) {
        let mut pending = vec![entry];
        while let Some(entry) = pending.pop() {
            if self.known.contains_key(&entry) || !self.in_exec(entry) {
                continue;
            }
            // The function around it now ends here.
            let around = self.inside(entry);
            self.known.insert(entry, Body::default());
            for entry in around.into_iter().chain([entry]) {
                let body = self.walk(entry);
                pending.extend(&body.calls);
                self.literals.extend(&body.literals);
                self.known.insert(entry, body);
            }
        }
    }

    /// Add `entry` where no function is yet and its code is plausible. `packed`
    /// tells that it lies right behind a function.
    fn offer(&mut self, entry: u64, packed: bool) -> bool {
        let limit = self.next_known(entry);
        if entry % 4 != 0 || !self.in_exec(entry) || self.inside(entry).is_some() || self.known.contains_key(&entry)
            || self.pointer(entry).is_some() || self.literals.contains(&entry) || self.refused.contains(&(entry, limit))
        {
            return false;
        }
        let mut body = self.walk(entry);
        // Data often decodes to a jump, so one ends a function only where it
        // goes to another. Behind a function that may be one not found yet.
        let fresh = |to: &u64| !self.known.contains_key(to) && self.in_exec(*to) && *to != entry;
        let holds = |to: u64| {
            let body = self.walk(to);
            self.plausible(to, &body) || (packed || self.saves(entry)) && body.broken.is_none() && !self.is_text(to)
        };
        if !body.returns && (packed && body.parts.len() > 1 || body.parts.len() >= MIN_BEFORE_TAIL) {
            body.returns = body.tails.iter().any(|to| self.outside(*to) || fresh(to) && to % 4 == 0 && holds(*to));
        }
        let callees_hold = || self.saves(entry) && self.saves_all(&body.calls) || body.calls.iter().filter(|to| fresh(to)).all(|&to| holds(to));
        if !self.plausible(entry, &body) || !callees_hold() {
            self.refused.insert((entry, limit));
            if std::env::var_os("KUNA_ARCGAPS_TRACE").is_some() {
                eprintln!(
                    "arcgaps: {entry:#x}..{:#x} refused: broken {:x?}, returns {}, tails {:x?}, calls {:x?}, plausible {}",
                    body.end, body.broken, body.returns, body.tails, body.calls, self.plausible(entry, &body),
                );
            }
            return false;
        }
        self.add(entry);
        self.offered.insert(entry);
        true
    }

    /// Drop each offered function that the one before it runs into or branches
    /// to, unless another calls it or jumps to it.
    fn merge(&mut self) {
        for entry in std::mem::take(&mut self.offered) {
            let Some((&before, _)) = self.known.range(..entry).next_back() else { continue };
            let named = self.known.iter().any(|(&from, body)| {
                body.calls.contains(&entry) || from != before && from != entry && body.tails.contains(&entry)
            });
            if named {
                continue;
            }
            let Some(own) = self.known.remove(&entry) else { continue };
            let body = self.walk(before);
            if body.broken.is_none() && body.parts.contains_key(&entry) {
                self.known.insert(before, body);
            } else {
                self.known.insert(entry, own);
            }
        }
    }

    /// Whether each of the `calls` into the image goes to a known function or to
    /// one that saves a register first.
    fn saves_all(&self, calls: &BTreeSet<u64>) -> bool {
        calls.iter().all(|&to| self.known.contains_key(&to) || !self.in_exec(to) || self.saves(to))
    }

    fn plausible(&self, entry: u64, body: &Body) -> bool {
        let leaves = body.returns || body.tails.iter().any(|to| self.known.contains_key(to));
        let sound = body.broken.is_none() || self.saves(entry) && body.parts.len() >= MIN_SOUND;
        if !sound || !leaves {
            return false;
        }
        let mut at = entry;
        let mut hole = 0;
        for (&start, len) in &body.parts {
            hole += start.saturating_sub(at);
            at = start + len;
        }
        (hole <= MAX_HOLE || self.saves(entry) && hole <= (at - entry) / 2)
            && body.calls.iter().all(|&to| self.in_exec(to) || self.outside(to))
            && body.calls.iter().all(|&to| self.inside(to).is_none_or(|around| {
                around == to || self.known[&around].parts.contains_key(&to)
            }))
            && !self.is_text(entry)
            && !super::kuna_aifstring::runs_through_text(
                &body.parts.keys().copied().collect(), self.arch, self.code_space, self.exec,
            )
    }

    /// Whether a string begins at `entry` or runs through it. Code has no zero
    /// byte before it (padding and returns end in another), so behind one a
    /// short run is enough.
    fn is_text(&self, entry: u64) -> bool {
        let text = (entry..)
            .map_while(|at| self.read(at, 1))
            .take_while(|byte| matches!(byte[0], 0x20..0x7f | b'\t' | b'\n' | b'\r'))
            .count();
        text >= MIN_LONE_TEXT && self.read(entry + text as u64, 1) == Some(&[0])
            || self.exec.iter().find(|&&(lo, hi)| (lo..hi).contains(&entry)).is_some_and(|&range| {
                super::kuna_aifstring::string_length(self.arch, self.code_space, range, entry) >= MIN_TEXT
            })
    }

    /// The address behind `at` and its padding.
    fn past_padding(&self, mut at: u64) -> u64 {
        while at % 4 != 0 || self.half(at) == Some(NOP_S) || self.word(at) == Some(0) {
            at += if at % 4 == 0 && self.word(at) == Some(0) { 4 } else { 2 };
        }
        at
    }

    /// Offer what follows each function, and the start of the image.
    fn pack(&mut self) {
        let mut at = Some(0);
        for (lo, _) in self.exec.iter().copied() {
            self.offer(self.past_padding(lo), false);
        }
        while let Some((&entry, body)) = at.and_then(|at| self.known.range(at..).next()) {
            let mut next = self.past_padding(body.end);
            while self.literals.contains(&next) || self.pointer(next).is_some() {
                next = self.past_padding(next + 4);
            }
            at = Some(entry + 1);
            self.offer(next, true);
        }
    }

    /// The code that words outside every function point at.
    fn pointed(&self) -> BTreeSet<u64> {
        self.unexplained().into_iter().filter_map(|at| self.pointer(at)).collect()
    }

    /// The word at `at`, when it is the address of code.
    fn pointer(&self, at: u64) -> Option<u64> {
        self.word(at).map(u64::from).filter(|&to| {
            to % 4 == 0 && to >= super::kuna_ptrentry::MIN_SCANNED_POINTER && self.in_exec(to)
        })
    }

    /// Each word boundary outside every function.
    fn unexplained(&self) -> Vec<u64> {
        let mut out = Vec::new();
        for &(lo, hi) in self.exec {
            let mut at = lo.next_multiple_of(4);
            while at < hi {
                if let Some(entry) = self.inside(at) {
                    at = self.known[&entry].end.next_multiple_of(4);
                    continue;
                }
                out.push(at);
                at += 4;
            }
        }
        out
    }

    /// Find the first function in each stretch nothing explains.
    fn resume(&mut self) -> bool {
        let mut found = false;
        for at in self.unexplained() {
            let behind_return = || {
                let end = if self.half(at.wrapping_sub(2)) == Some(NOP_S) { at - 2 } else { at };
                let half = |back| self.half(end.wrapping_sub(back));
                half(2) == Some(RETURNS[0]) || half(4) == Some(RETURNS[1])
            };
            if (self.saves(at) || behind_return()) && self.offer(at, false) {
                found = true;
            }
        }
        found
    }

    /// Follow the function at `entry` as far as the next known one.
    fn walk(&self, entry: u64) -> Body {
        // A loop instruction sets the context its loop's end decodes in. That
        // must not outlive the walk, whose bytes may be data.
        let _scope = self.translate.context_scope();
        let mut decoder = GapDecoder::new(self.translate, Rc::clone(self.code_space), self.exec);
        let limit = self.next_known(entry);
        let mut body = Body { end: entry, ..Body::default() };
        let mut pending = BTreeSet::from([entry]);
        let mut jumps: BTreeSet<u64> = BTreeSet::new();
        loop {
            let Some(at) = pending.pop_first() else {
                // A jump past the end leaves the function, unless what it
                // reaches comes back or the code already runs up to it.
                let Some(to) = jumps.pop_first() else { break };
                // No function starts off a word boundary.
                let local = to % 4 != 0 && to > entry && to - entry <= MAX_LOCAL;
                if to < limit && (local || to <= body.end.next_multiple_of(4) || self.comes_back(&mut decoder, entry, to)) {
                    pending.insert(to);
                } else {
                    body.tails.insert(to);
                }
                continue;
            };
            if body.parts.contains_key(&at) {
                continue;
            }
            if at < entry || at >= limit {
                body.tails.insert(at);
                continue;
            }
            let overlaps = |body: &Body| body.parts.range(..at).next_back().is_some_and(|(&prior, len)| prior + len > at);
            let refusal = if self.literals.contains(&at) || body.literals.contains(&at) {
                Some("a loaded word")
            } else if body.parts.len() >= MAX_INSNS {
                Some("too long")
            } else if overlaps(&body) {
                Some("inside an instruction")
            } else {
                None
            };
            let decoded = if refusal.is_none() { decoder.probe(at) } else { None };
            let Some(insn) = decoded else {
                body.broken = body.broken.or(Some((at, refusal.unwrap_or("undecodable"))));
                continue;
            };
            let next = at + u64::from(insn.len);
            if next > limit || body.parts.range(at + 1..next).next().is_some() {
                body.broken = body.broken.or(Some((at, "over the next instruction")));
                continue;
            }
            body.parts.insert(at, u64::from(insn.len));
            body.end = body.end.max(next);
            body.calls.extend(insn.calls());
            body.literals.extend(literal(at, &insn).filter(|&word| self.in_exec(word)));
            match insn.kind {
                FlowKind::ComputedJump => match self.table(&mut decoder, &body, at, next) {
                    Some((table, len, cases)) => {
                        pending.extend(cases);
                        if table >= next && table < limit {
                            body.parts.insert(table, len);
                            body.end = body.end.max(table + len);
                        }
                    }
                    None => body.returns = true,
                },
                _ if insn.is_terminal => body.returns = true,
                _ => {}
            }
            for &to in insn.branches() {
                if insn.fall_through.is_some() { pending.insert(to); } else { jumps.insert(to); }
            }
            // What ran past the end is now inside it.
            if let Some(to) = jumps.range(..body.end).next().copied() {
                jumps.remove(&to);
                pending.insert(to);
            }
            if let Some(fall) = insn.fall_through {
                if insn.is_call && (fall == limit || self.restarts(fall) || decoder.probe(fall).is_none()) {
                    body.returns = true;
                } else if fall != limit {
                    pending.insert(fall);
                }
            }
        }
        // The pool right behind the function, and the words between its blocks.
        for &word in &body.literals {
            let free = body.parts.range(..word + 4).next_back().is_none_or(|(&start, len)| start + len <= word);
            if free && word >= entry && word + 4 <= limit && word <= self.past_padding(body.end) {
                body.parts.insert(word, 4);
                body.end = body.end.max(word + 4);
            }
        }
        body
    }

    /// Whether the code at `from` branches back into the function at `entry`,
    /// as the condition of a loop does.
    fn comes_back(&self, decoder: &mut GapDecoder, entry: u64, from: u64) -> bool {
        if from < entry || from - entry > MAX_LOCAL {
            return false;
        }
        let mut seen = BTreeSet::new();
        let mut pending = vec![from];
        while let Some(at) = pending.pop() {
            if seen.len() >= 256 || !seen.insert(at) {
                continue;
            }
            let Some(insn) = decoder.probe(at) else { continue };
            for &to in insn.branches() {
                if (entry + 1..from).contains(&to) {
                    return true;
                }
                if insn.fall_through.is_some() && to >= from {
                    pending.push(to);
                }
            }
            pending.extend(insn.fall_through.filter(|&fall| !(insn.is_call && self.restarts(fall)) && !self.known.contains_key(&fall)));
        }
        false
    }

    /// The table that the computed jump at `at` goes through: its address, its
    /// length and the cases. The entries are the addresses of the cases, or
    /// bytes or halfwords from the table to them:
    ///
    /// ```text
    /// ldh.as.x r2,[table,r2]
    /// add_s    r2,r2,table
    /// j_s      [r2]
    /// ```
    fn table(&self, decoder: &mut GapDecoder, body: &Body, at: u64, next: u64) -> Option<(u64, u64, BTreeSet<u64>)> {
        let before: Vec<Rc<ProbedInsn>> =
            body.parts.range(..at).rev().take(TABLE_REACH).filter_map(|(&at, _)| decoder.probe(at)).collect();
        let (table, load) = before.iter().find_map(|insn| {
            let literal = insn.operands.split(['[', ']', ',', ' ']).find_map(|part| part.strip_prefix("0x"))?;
            let table = u64::from_str_radix(literal, 16).ok().filter(|&table| self.in_exec(table))?;
            (insn.mnemonic.starts_with("ld") && insn.operands.contains(&format!("[0x{literal}"))).then_some((table, insn))
        })?;
        let name = load.mnemonic.split('.').next().unwrap_or_default().trim_end_matches("_s");
        let signed = load.mnemonic.split('.').any(|part| part == "x");
        let width = match name {
            "ldb" => 1,
            "ldh" | "ldw" => 2,
            "ld" => 4,
            _ => return None,
        };
        let mut cases = BTreeSet::new();
        let mut slot = table;
        // The cases of a table behind the jump follow it, so the first ends it.
        while slot - table < MAX_CASES * width && !cases.contains(&slot) && self.inside(slot).is_none_or(|entry| self.known[&entry].end == 0 || slot >= next) {
            let offset = match width {
                1 => self.read(slot, 1).map(|byte| if signed { i64::from(byte[0] as i8) } else { i64::from(byte[0]) }),
                2 => self.half(slot).map(|half| if signed { i64::from(half as i16) } else { i64::from(half) }),
                _ => self.word(slot).map(|word| i64::from(word) - table as i64),
            };
            let Some(offset) = offset else { break };
            let case = table.wrapping_add_signed(offset);
            if case % 2 != 0 || case.abs_diff(at) > MAX_LOCAL || !self.in_exec(case) {
                break;
            }
            cases.insert(case);
            slot += width;
        }
        (!cases.is_empty()).then(|| (table, slot - table, cases))
    }
}
