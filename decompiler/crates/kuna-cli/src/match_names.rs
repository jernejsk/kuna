//! `kuna match-names`: names for a stripped image out of a similar one that has them.
//!
//! Both sides are `decompile-all --json` documents, so an image is loaded with whatever
//! options it needs, and the two can be of different processors. A function is described
//! by its C: the sequence of its operators, keywords and calls, three at a time, and the
//! constants, strings and member offsets it uses. A feature counts for more the fewer
//! functions have it. A pair is taken when each is the other's best match by a margin;
//! the calls of the pairs found then suggest further ones.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

/// The least share of common features, and the lead over the next best match.
const SIMILARITY: f64 = 0.3;
const MARGIN: f64 = 0.15;
/// The least total weight of a function that is matched by its code alone.
const SUBSTANCE: f64 = 60.0;
/// The least share for a pair that matched calls suggest.
const SUGGESTED: f64 = 0.15;
/// Pairs are only looked for among functions that share a feature this rare.
const RARE: usize = 64;
const CANDIDATES: usize = 48;
const MAX_CALLS: usize = 512;

const TYPES: &[&str] = &["unsigned", "int", "char", "short", "long", "void", "bool", "float", "double", "signed", "struct", "const", "volatile"];
const KEYWORDS: &[&str] = &["if", "else", "while", "do", "for", "return", "switch", "case", "break", "continue", "goto", "default"];

struct Function {
    name: String,
    address: u64,
    features: BTreeMap<u32, u32>,
    calls: Vec<usize>,
    weight: f64,
}

struct Match {
    target: usize,
    reference: usize,
    similarity: f64,
    by_calls: bool,
}

pub fn run(argv: &[String]) -> i32 {
    crate::args::report(names(argv))
}

fn usage() -> String {
    "usage: kuna match-names <target.json> --reference <reference.json> [--json]\n\n\
     Suggest names for the functions of an image that has none, from a similar image that\n\
     has them. Both files are written by `kuna decompile-all <binary> --json`. The output\n\
     is a list of `function` directives with the similarity of each pair, for --assert\n\
     @FILE. With --json it is {target, reference, functions, names}.\n\
     A suggestion rests on likeness and is no proof: look at the ones that matter.\n"
        .to_string()
}

fn names(argv: &[String]) -> Result<i32, String> {
    let (mut target, mut reference, mut as_json) = (None, None, false);
    let mut args = argv.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(crate::output::emit_with_status(&usage(), 0)),
            "--json" => as_json = true,
            "--reference" => {
                let path = args.next().ok_or("--reference requires a value")?;
                if reference.replace(path.clone()).is_some() {
                    return Err("only one --reference is allowed".into());
                }
            }
            flag if flag.starts_with('-') => return Err(format!("unknown argument {flag:?}")),
            path => {
                if target.replace(path.to_owned()).is_some() {
                    return Err(format!("unexpected argument {path:?}"));
                }
            }
        }
    }
    let (Some(target), Some(reference)) = (target, reference) else { return Err(usage()) };
    let mut ids = BTreeMap::new();
    let mut a = load(&target, &mut ids)?;
    let mut b = load(&reference, &mut ids)?;
    let matches = pairs(&mut a, &mut b, ids.len());
    let taken: BTreeSet<&str> = a.iter().map(|f| f.name.as_str()).collect();
    let mut found: Vec<&Match> = matches
        .iter()
        .filter(|m| is_placeholder(&a[m.target].name) && !is_placeholder(&b[m.reference].name))
        .filter(|m| !taken.contains(b[m.reference].name.as_str()))
        .collect();
    found.sort_by_key(|m| a[m.target].address);
    let evidence = |m: &Match| if m.by_calls { "calls" } else { "code" };
    let text = if as_json {
        let rows: Vec<Value> = found
            .iter()
            .map(|m| {
                json!({
                    "address": a[m.target].address,
                    "address_hex": format!("{:#x}", a[m.target].address),
                    "function": a[m.target].name,
                    "name": b[m.reference].name,
                    "reference_address": b[m.reference].address,
                    "similarity": (m.similarity * 1000.0).round() / 1000.0,
                    "evidence": evidence(m),
                })
            })
            .collect();
        format!("{:#}\n", json!({ "target": target, "reference": reference, "functions": a.len(), "names": rows }))
    } else {
        found
            .iter()
            .map(|m| format!("function {:#x}={}  # {:.2} {}\n", a[m.target].address, b[m.reference].name, m.similarity, evidence(m)))
            .collect()
    };
    Ok(crate::output::emit_with_status(&text, 0))
}

fn is_placeholder(name: &str) -> bool {
    ["sub_", "FUN_", "func_"].iter().any(|prefix| {
        name.strip_prefix(prefix).is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_hexdigit() || b == b'_'))
    })
}

fn load(path: &str, ids: &mut BTreeMap<String, u32>) -> Result<Vec<Function>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let document: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    let rows: Vec<(&str, u64, &str)> = document["functions"]
        .as_array()
        .ok_or_else(|| format!("{path}: no `kuna decompile-all --json` document"))?
        .iter()
        .filter_map(|row| Some((row["name"].as_str()?, row["address"].as_u64()?, row["code"].as_str()?)))
        .collect();
    let index: BTreeMap<&str, usize> = rows.iter().enumerate().map(|(at, row)| (row.0, at)).collect();
    Ok(rows
        .iter()
        .map(|&(name, address, code)| {
            let (features, calls) = describe(code, &index, ids);
            Function { name: name.to_owned(), address, features, calls, weight: 0.0 }
        })
        .collect())
}

/// The features of one function's C and the functions it names, in order.
fn describe(code: &str, index: &BTreeMap<&str, usize>, ids: &mut BTreeMap<String, u32>) -> (BTreeMap<u32, u32>, Vec<usize>) {
    let body = code.find('{').map_or(code, |at| &code[at..]);
    let mut shape: Vec<String> = Vec::new();
    let mut facts: Vec<String> = Vec::new();
    let mut calls = Vec::new();
    let tokens: Vec<&str> = body.lines().filter(|line| !is_declaration(line)).flat_map(tokens).collect();
    for (at, &token) in tokens.iter().enumerate() {
        let first = token.as_bytes()[0];
        if matches!(first, b'(' | b')' | b';' | b',' | b'{' | b'}') || TYPES.contains(&token) {
            continue;
        }
        if first == b'"' {
            shape.push("S".into());
            facts.push(token.into());
        } else if first.is_ascii_digit() {
            match number(token) {
                Some(value) if value < 16 => shape.push(format!("#{value}")),
                value => {
                    shape.push("#".into());
                    facts.push(value.map_or_else(|| token.into(), |value| format!("#{value:x}")));
                }
            }
        } else if !(first.is_ascii_alphabetic() || first == b'_') || KEYWORDS.contains(&token) {
            shape.push(token.into());
        } else if let Some(&callee) = index.get(token) {
            shape.push("F".into());
            calls.push(callee);
        } else if is_placeholder(token) {
            shape.push("F".into());
        } else if tokens.get(at + 1) == Some(&"(") {
            shape.push("F".into());
            facts.push(format!("call {token}"));
        } else if token.starts_with("dat_") {
            shape.push("G".into());
            facts.push(token.into());
        } else if let Some(offset) = token.strip_prefix("field_0x") {
            shape.push(".".into());
            facts.push(format!("field {offset}"));
        } else {
            shape.push("V".into());
        }
    }
    let mut features = BTreeMap::new();
    let mut add = |feature: String, count| {
        let next = ids.len() as u32;
        *features.entry(*ids.entry(feature).or_insert(next)).or_insert(0) += count;
    };
    shape.windows(3).for_each(|three| add(three.join(" "), 1));
    facts.into_iter().for_each(|fact| add(fact, 2));
    (features, calls)
}

/// `  unsigned int v1; // r4`
fn is_declaration(line: &str) -> bool {
    let code = line.split("//").next().unwrap_or("").trim();
    code.strip_suffix(';').is_some_and(|code| {
        code.contains(' ') && code.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b' ' | b'*' | b'[' | b']'))
    })
}

fn number(token: &str) -> Option<u64> {
    let digits = token.trim_end_matches(['u', 'U', 'l', 'L']);
    match digits.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => digits.parse().ok(),
    }
}

fn tokens(line: &str) -> Vec<&str> {
    const PAIRS: &[&str] = &["->", "<<", ">>", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "==", "!=", "<=", ">=", "&&", "||", "++", "--"];
    let mut out = Vec::new();
    let mut rest = line.trim_start();
    while let Some(first) = rest.chars().next() {
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let length = if rest.starts_with("//") {
            break;
        } else if rest.starts_with("/*") {
            rest.find("*/").map_or(rest.len(), |at| at + 2)
        } else if first == '"' || first == '\'' {
            let mut escaped = false;
            rest.char_indices()
                .skip(1)
                .find(|&(_, c)| {
                    let ends = c == first && !escaped;
                    escaped = c == '\\' && !escaped;
                    ends
                })
                .map_or(rest.len(), |(at, _)| at + 1)
        } else if word(first) {
            rest.find(|c| !word(c)).unwrap_or(rest.len())
        } else if PAIRS.iter().any(|pair| rest.starts_with(pair)) {
            2
        } else {
            first.len_utf8()
        };
        if !rest.starts_with("/*") {
            out.push(&rest[..length]);
        }
        rest = rest[length..].trim_start();
    }
    out
}

fn similarity(a: &Function, b: &Function, weights: &[f64]) -> f64 {
    let (few, many) = if a.features.len() < b.features.len() { (a, b) } else { (b, a) };
    let common: f64 = few
        .features
        .iter()
        .filter_map(|(id, count)| Some(weights[*id as usize] * f64::from(*count.min(many.features.get(id)?))))
        .sum();
    let all = a.weight + b.weight - common;
    if all > 0.0 { common / all } else { 0.0 }
}

/// For each of `from`, its best match in `to` and how far the next one is behind.
fn best(from: &[Function], to: &[Function], weights: &[f64], spread: &[usize]) -> Vec<Option<(usize, f64, f64)>> {
    let mut holders: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (at, function) in to.iter().enumerate() {
        for id in function.features.keys().filter(|id| spread[**id as usize] <= RARE) {
            holders.entry(*id).or_default().push(at);
        }
    }
    from.iter()
        .map(|function| {
            let mut shared: BTreeMap<usize, f64> = BTreeMap::new();
            for id in function.features.keys() {
                for &at in holders.get(id).into_iter().flatten() {
                    *shared.entry(at).or_default() += weights[*id as usize];
                }
            }
            let mut candidates: Vec<(usize, f64)> = shared.into_iter().collect();
            candidates.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            candidates.truncate(CANDIDATES);
            let mut scores: Vec<(usize, f64)> =
                candidates.into_iter().map(|(at, _)| (at, similarity(function, &to[at], weights))).collect();
            scores.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            let &(at, score) = scores.first()?;
            Some((at, score, score - scores.get(1).map_or(0.0, |next| next.1)))
        })
        .collect()
}

fn pairs(a: &mut [Function], b: &mut [Function], features: usize) -> Vec<Match> {
    let mut spread = vec![0usize; features];
    for id in a.iter().chain(b.iter()).flat_map(|f| f.features.keys()) {
        spread[*id as usize] += 1;
    }
    let all = (a.len() + b.len()) as f64;
    let weights: Vec<f64> = spread.iter().map(|&n| (1.0 + all / n.max(1) as f64).ln()).collect();
    for function in a.iter_mut().chain(b.iter_mut()) {
        function.weight = function.features.iter().map(|(id, count)| weights[*id as usize] * f64::from(*count)).sum();
    }
    let (a, b) = (&*a, &*b);
    let mut found = Vec::new();
    let (mut of_a, mut of_b) = (vec![None; a.len()], vec![None; b.len()]);
    let named: BTreeMap<&str, usize> = b.iter().enumerate().map(|(at, f)| (f.name.as_str(), at)).collect();
    for (at, function) in a.iter().enumerate().filter(|(_, f)| !is_placeholder(&f.name)) {
        if let Some(&to) = named.get(function.name.as_str()) {
            (of_a[at], of_b[to]) = (Some(to), Some(at));
        }
    }
    let (forth, back) = (best(a, b, &weights, &spread), best(b, a, &weights, &spread));
    for (at, _) in a.iter().enumerate().filter(|(_, f)| f.weight >= SUBSTANCE) {
        let Some((to, score, _)) = forth[at].filter(|m| m.1 >= SIMILARITY && m.2 >= MARGIN) else { continue };
        if back[to].is_some_and(|m| m.0 == at && m.2 >= MARGIN) && of_a[at].is_none() && of_b[to].is_none() {
            (of_a[at], of_b[to]) = (Some(to), Some(at));
            found.push(Match { target: at, reference: to, similarity: score, by_calls: false });
        }
    }
    let (callers_a, callers_b) = (callers(a), callers(b));
    loop {
        let mut votes: BTreeMap<(usize, usize), f64> = BTreeMap::new();
        for (at, to) in of_a.iter().enumerate().filter_map(|(at, to)| Some((at, (*to)?))) {
            for pair in aligned(&a[at].calls, &b[to].calls, &of_a, &of_b) {
                *votes.entry(pair).or_default() += 1.0;
            }
            let free = |callers: &[usize], of: &[Option<usize>]| callers.iter().copied().filter(|&c| of[c].is_none()).collect::<Vec<_>>();
            let (x, y) = (free(&callers_a[at], &of_a), free(&callers_b[to], &of_b));
            if x.len().max(y.len()) <= 8 {
                for &p in &x {
                    for &q in &y {
                        *votes.entry((p, q)).or_default() += 0.5 / x.len().max(y.len()) as f64;
                    }
                }
            }
        }
        let mut scored: Vec<(f64, usize, usize, f64)> = votes
            .into_iter()
            .map(|((x, y), votes)| {
                let score = similarity(&a[x], &b[y], &weights);
                (votes * (0.2 + score), x, y, score)
            })
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        // The strongest suggestion for each function on either side, and the next one.
        let (mut top_a, mut top_b): (BTreeMap<usize, Vec<f64>>, BTreeMap<usize, Vec<f64>>) = Default::default();
        for &(votes, x, y, _) in &scored {
            top_a.entry(x).or_default().push(votes);
            top_b.entry(y).or_default().push(votes);
        }
        let clear = |votes: f64, list: &[f64]| list[0] == votes && list.get(1).is_none_or(|next| *next <= 0.7 * votes);
        let before = found.len();
        for (votes, x, y, score) in scored {
            if score >= SUGGESTED && of_a[x].is_none() && of_b[y].is_none() && clear(votes, &top_a[&x]) && clear(votes, &top_b[&y]) {
                (of_a[x], of_b[y]) = (Some(y), Some(x));
                found.push(Match { target: x, reference: y, similarity: score, by_calls: true });
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

fn callers(functions: &[Function]) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new(); functions.len()];
    for (at, function) in functions.iter().enumerate() {
        for &callee in &function.calls {
            if out[callee].last() != Some(&at) {
                out[callee].push(at);
            }
        }
    }
    out
}

/// The unmatched callees that stand in the same place between matched ones.
fn aligned(x: &[usize], y: &[usize], of_x: &[Option<usize>], of_y: &[Option<usize>]) -> BTreeSet<(usize, usize)> {
    let (x, y) = (&x[..x.len().min(MAX_CALLS)], &y[..y.len().min(MAX_CALLS)]);
    let same = |i: usize, j: usize| match (of_x[x[i]], of_y[y[j]]) {
        (Some(to), Some(_)) => to == y[j],
        (None, None) => true,
        _ => false,
    };
    let width = y.len() + 1;
    let mut longest = vec![0u16; (x.len() + 1) * width];
    for i in (0..x.len()).rev() {
        for j in (0..y.len()).rev() {
            longest[i * width + j] = if same(i, j) {
                longest[(i + 1) * width + j + 1] + 1
            } else {
                longest[(i + 1) * width + j].max(longest[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, BTreeSet::new());
    while i < x.len() && j < y.len() {
        if same(i, j) {
            if of_x[x[i]].is_none() {
                out.insert((x[i], y[j]));
            }
            (i, j) = (i + 1, j + 1);
        } else if longest[(i + 1) * width + j] >= longest[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}
