//! (kuna) The memory-map file: the text form of a [`LoadMap`] that the CLI's
//! `--memory-map` reads. One directive per line, `#` starts a comment at the
//! start of a line or after a blank:
//!
//! ```text
//! target  <SLEIGH-language-id>
//! isa     arm|thumb
//! region  <addr> r--|rw-|r-x|rwx [file=<path> [offset=<off>]] [size=<len>] [volatile] [isa=arm|thumb] [name=<name>]
//! region  <addr> r-x|rwx size=<len> absent [name=<name>]
//! entry   <addr>[=<name>] [arm|thumb]
//! vectors cortex-m <addr> [slots=<n>]
//! vectors arm <addr>
//! ```
//!
//! Every number is hexadecimal with `0x`. Addresses are in target address
//! units, `offset` and `size` in bytes. `file=` paths are relative to the map
//! file's directory. A region without `file=` is zero-filled and needs `size`;
//! only such a region may be `volatile`. Errors name the line they come from.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kuna_analysis::loadimage_object::is_arm32_language;

use crate::engine::ArmIsa;
use crate::kuna_loadmap::{LoadEntry, LoadMap, LoadRegion, RegionBytes, VectorTable};

/// A parsed memory-map file, before the command line's overrides.
#[derive(Clone, Debug)]
pub struct MapFile {
    label: String,
    target: Option<(String, usize)>,
    isa: Option<(ArmIsa, usize)>,
    map: LoadMap,
    region_lines: Vec<usize>,
    absent_lines: Vec<usize>,
    absent_names: Vec<Option<String>>,
    /// Each region's `file=` as written and its `offset=`; `None` when zero-filled.
    region_files: Vec<Option<(String, u64)>>,
    entry_lines: Vec<usize>,
    vector_lines: Vec<usize>,
}

/// A map with the command line applied: the language to load it as, the
/// decode mode to paint, and the regions and entries to load.
#[derive(Clone, Debug)]
pub struct ResolvedMap {
    pub target: String,
    pub isa: Option<ArmIsa>,
    pub map: LoadMap,
    file: MapFile,
}

impl ResolvedMap {
    /// [`MapFile::explain`] for the file this map was resolved from.
    pub fn explain(&self, refusal: &str) -> String {
        self.file.explain(refusal)
    }

    /// [`MapFile::loaded_bytes`].
    pub fn loaded_bytes(&self) -> u64 {
        self.file.loaded_bytes()
    }

    /// The file the region at `address` (target units) loads, as the map
    /// writes it, and the offset into it; `None` for a zero-filled region or
    /// no region there.
    pub fn region_file(&self, address: u64) -> Option<(&str, u64)> {
        let index = self.file.map.regions.iter().position(|region| region.address == address)?;
        self.file.region_files[index].as_ref().map(|(path, offset)| (path.as_str(), *offset))
    }
}

impl MapFile {
    /// Read and parse the map at `path`, and the region files it names.
    pub fn read(path: &str) -> Result<MapFile, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read memory map {path}: {e}"))?;
        let dir = Path::new(path).parent().unwrap_or(Path::new(""));
        MapFile::parse(&text, path, dir, &mut |file| std::fs::read(file))
    }

    /// Parse map `text`, named `label` in messages, whose `file=` paths are
    /// relative to `dir` and read through `read`.
    pub fn parse(
        text: &str,
        label: &str,
        dir: &Path,
        read: &mut dyn FnMut(&Path) -> std::io::Result<Vec<u8>>,
    ) -> Result<MapFile, String> {
        let mut out = MapFile {
            label: label.to_string(),
            target: None,
            isa: None,
            map: LoadMap::new(),
            region_lines: Vec::new(),
            absent_lines: Vec::new(),
            absent_names: Vec::new(),
            region_files: Vec::new(),
            entry_lines: Vec::new(),
            vector_lines: Vec::new(),
        };
        let mut files: BTreeMap<PathBuf, Arc<[u8]>> = BTreeMap::new();
        for (index, line) in text.lines().enumerate() {
            let n = index + 1;
            let at = |e: String| format!("{label}:{n}: {e}");
            let tokens = tokens(line).map_err(at)?;
            let Some((directive, operands)) = tokens.split_first() else { continue };
            match directive.as_str() {
                "target" => {
                    let [id] = operands else {
                        return Err(at("target takes one SLEIGH language id".into()));
                    };
                    if let Some((_, first)) = &out.target {
                        return Err(at(format!("target given twice (first on line {first})")));
                    }
                    out.target = Some((id.clone(), n));
                }
                "isa" => {
                    let [isa] = operands else {
                        return Err(at("isa takes arm or thumb".into()));
                    };
                    if let Some((_, first)) = out.isa {
                        return Err(at(format!("isa given twice (first on line {first})")));
                    }
                    let isa = match isa.as_str() {
                        "arm" => ArmIsa::Arm,
                        "thumb" => ArmIsa::Thumb,
                        _ => return Err(at(format!("{isa:?} is not an ISA (expected arm or thumb)"))),
                    };
                    out.isa = Some((isa, n));
                }
                "region" if operands.iter().any(|o| o == "absent") => {
                    let (start, size, name) = absent(operands).map_err(at)?;
                    let named = |n: &Option<String>| name.is_some() && *n == name;
                    let first = out.map.regions.iter().map(|r| &r.name).zip(&out.region_lines)
                        .chain(out.absent_names.iter().zip(&out.absent_lines))
                        .find(|(r, _)| named(r));
                    if let (Some(name), Some((_, first))) = (&name, first) {
                        return Err(at(format!("name={name} given to two regions (first on line {first})")));
                    }
                    out.map.absent.push((start, size));
                    out.absent_lines.push(n);
                    out.absent_names.push(name);
                }
                "region" => {
                    let (region, source) = region(operands, dir, &mut files, read).map_err(at)?;
                    if let Some(name) = &region.name {
                        let first = out.map.regions.iter().zip(&out.region_lines).find(|(r, _)| r.name.as_ref() == Some(name));
                        if let Some((_, first)) = first {
                            return Err(at(format!("name={name} given to two regions (first on line {first})")));
                        }
                    }
                    out.map.regions.push(region);
                    out.region_lines.push(n);
                    out.region_files.push(source);
                }
                "entry" => {
                    let entry = entry(operands).map_err(at)?;
                    out.map.entries.push(entry);
                    out.entry_lines.push(n);
                }
                "vectors" => {
                    let table = vectors(operands).map_err(at)?;
                    out.map.vector_tables.push(table);
                    out.vector_lines.push(n);
                }
                other => {
                    return Err(at(format!(
                        "unknown directive {other:?} (expected target, isa, region, entry or vectors)"
                    )))
                }
            }
        }
        for (i, &(at, size)) in out.map.absent.iter().enumerate() {
            let end = at.saturating_add(size);
            let overlaps = |lo: u64, hi: u64| lo < end && at < hi;
            let line = out.absent_lines[i];
            if let Some((_, other)) = out.map.absent.iter().zip(&out.absent_lines).take(i)
                .find(|(&(lo, sz), _)| overlaps(lo, lo.saturating_add(sz)))
            {
                return Err(format!("{label}:{line}: absent region 0x{at:x} overlaps the absent region on line {other}"));
            }
            if let Some((_, other)) = out.map.regions.iter().zip(&out.region_lines)
                .find(|(r, _)| overlaps(r.address, r.address.saturating_add(r.size())))
            {
                return Err(format!("{label}:{line}: absent region 0x{at:x} overlaps the region on line {other}"));
            }
        }
        if !out.map.regions.iter().any(|region| region.execute) {
            return Err(format!("{label}: no region is executable; give the code region r-x or rwx"));
        }
        Ok(out)
    }

    /// The language the file names, if any.
    pub fn target(&self) -> Option<&str> {
        self.target.as_ref().map(|(id, _)| id.as_str())
    }

    /// The number of bytes the map loads from files.
    pub fn loaded_bytes(&self) -> u64 {
        self.map
            .regions
            .iter()
            .filter(|region| matches!(region.bytes, RegionBytes::Bytes(_)))
            .map(LoadRegion::size)
            .sum()
    }

    /// Apply the command line: `target` and `isa` override the file's, and
    /// `entries` (in target address units, with any mode they state) are
    /// added to its own.
    pub fn resolve(
        &self,
        target: Option<&str>,
        isa: Option<ArmIsa>,
        entries: &[LoadEntry],
    ) -> Result<ResolvedMap, String> {
        let label = &self.label;
        let target = target
            .filter(|id| !id.trim().is_empty())
            .or(self.target())
            .ok_or_else(|| format!("{label}: no target; add 'target <SLEIGH-language-id>' or pass --target"))?
            .to_string();
        let arm32 = is_arm32_language(&target);
        let first_table = self.vector_lines.first().copied();
        let table_line = |arm: bool| {
            self.map
                .vector_tables
                .iter()
                .zip(&self.vector_lines)
                .find(|(table, _)| matches!(table, VectorTable::Arm { .. }) == arm)
                .map(|(_, &line)| line)
        };
        let (first_cortexm, first_arm) = (table_line(false), table_line(true));
        if let (Some(cortexm), Some(arm)) = (first_cortexm, first_arm) {
            return Err(format!(
                "{label}:{}: a map holds Cortex-M or ARM exception tables, not both",
                cortexm.max(arm)
            ));
        }
        if !arm32 {
            if let (None, Some((_, line))) = (isa, self.isa) {
                return Err(format!(
                    "{label}:{line}: isa applies only to a 32-bit ARM target, not {target}"
                ));
            }
            let stated_region = self.map.regions.iter().zip(&self.region_lines).find(|(r, _)| r.isa.is_some());
            if let Some((_, line)) = stated_region {
                return Err(format!(
                    "{label}:{line}: isa= applies only to a 32-bit ARM target, not {target}"
                ));
            }
            let stated_entry = self.map.entries.iter().zip(&self.entry_lines).find(|(e, _)| e.isa.is_some());
            if let Some((_, line)) = stated_entry {
                return Err(format!(
                    "{label}:{line}: an entry mode applies only to a 32-bit ARM target, not {target}"
                ));
            }
            if entries.iter().any(|entry| entry.isa.is_some()) {
                return Err(format!(
                    "{label}: an --entry mode applies only to a 32-bit ARM target, not {target}"
                ));
            }
            if let Some(line) = first_table {
                let kind = if first_arm == Some(line) { "arm" } else { "cortex-m" };
                return Err(format!(
                    "{label}:{line}: vectors {kind} needs a 32-bit ARM target, not {target}"
                ));
            }
        }
        // A Cortex-M table implies Thumb and an ARM exception table A32 when
        // nothing else gives the default; stating it keeps a table-only map on
        // the same discovery path as one that says its `isa`.
        let isa = isa.or(self.isa.map(|(isa, _)| isa)).or(match (arm32, first_arm) {
            (false, _) => None,
            (true, Some(_)) => Some(ArmIsa::Arm),
            (true, None) => first_table.map(|_| ArmIsa::Thumb),
        });
        if arm32 {
            let unstated = self
                .map
                .regions
                .iter()
                .zip(&self.region_lines)
                .find(|(region, _)| region.execute && region.isa.is_none());
            match (isa, unstated) {
                (None, Some((_, line))) => {
                    return Err(format!(
                        "{label}:{line}: a 32-bit ARM map needs 'isa arm' or 'isa thumb' (or --isa), a 'vectors cortex-m' line, or isa= on every executable region"
                    ))
                }
                (Some(ArmIsa::Arm), _) => {
                    if let Some(line) = first_cortexm {
                        return Err(format!(
                            "{label}:{line}: vectors cortex-m needs Thumb code, but this map decodes as arm"
                        ));
                    }
                }
                _ => {}
            }
            for (entry, line) in self.map.entries.iter().zip(&self.entry_lines) {
                entry.stated_isa().map_err(|e| format!("{label}:{line}: {e}"))?;
            }
            for entry in entries {
                entry.stated_isa().map_err(|e| format!("{label}: --entry: {e}"))?;
            }
        }
        if self.map.entries.is_empty() && self.map.vector_tables.is_empty() && entries.is_empty() {
            return Err(format!(
                "{label}: nothing to start discovery from; add an entry or vectors line, or pass --entry/--addr"
            ));
        }
        let mut map = self.map.clone();
        map.entries.extend(entries.iter().cloned());
        let (externals, entries): (Vec<_>, Vec<_>) =
            std::mem::take(&mut map.entries).into_iter().partition(|e| map.is_absent(e.address));
        map.entries = entries;
        map.externals = externals;
        Ok(ResolvedMap { target, isa, map, file: self.clone() })
    }

    /// Name the line a load refusal of the resolved map (`plan`'s message,
    /// with or without its `memory map: ` prefix) comes from.
    pub fn explain(&self, refusal: &str) -> String {
        let label = &self.label;
        let message = refusal.strip_prefix("memory map: ").unwrap_or(refusal);
        let lines_at = |addresses: &[u64], lines: &[usize], at: u64| -> Vec<usize> {
            addresses.iter().zip(lines).filter(|(a, _)| **a == at).map(|(_, l)| *l).collect()
        };
        let regions: Vec<u64> = self.map.regions.iter().map(|r| r.address).collect();
        let entries: Vec<u64> = self.map.entries.iter().map(|e| e.address).collect();
        let tables: Vec<u64> = self.map.vector_tables.iter().map(VectorTable::address).collect();
        let first_hex = |text: &str| -> Option<u64> {
            let hex = text.split_once("0x")?.1;
            let end = hex.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(hex.len());
            u64::from_str_radix(&hex[..end], 16).ok()
        };
        if let Some(rest) = message.strip_prefix("regions at ") {
            if let Some((a, b)) = rest.strip_suffix(" overlap").and_then(|r| r.split_once(" and ")) {
                let (a, b) = (first_hex(a), first_hex(b));
                if let (Some(a), Some(b)) = (a, b) {
                    let mut first = lines_at(&regions, &self.region_lines, a);
                    let mut second = lines_at(&regions, &self.region_lines, b);
                    if a == b {
                        second = first.split_off(1.min(first.len()));
                    }
                    if let (Some(&la), Some(&lb)) = (first.first(), second.first()) {
                        let (la, lb, a, b) = if la < lb { (la, lb, a, b) } else { (lb, la, b, a) };
                        return format!("{label}:{lb}: region 0x{b:x} overlaps region 0x{a:x} on line {la}");
                    }
                }
            }
        }
        let line = if message.starts_with("entry ") || message.starts_with("entries ") {
            first_hex(message).and_then(|at| lines_at(&entries, &self.entry_lines, at).first().copied())
        } else if message.starts_with("region ") {
            first_hex(message).and_then(|at| lines_at(&regions, &self.region_lines, at).first().copied())
        } else if message.starts_with("vector table ") || message.starts_with("two vector tables ") {
            first_hex(message).and_then(|at| lines_at(&tables, &self.vector_lines, at).first().copied())
        } else {
            None
        };
        match line {
            Some(line) => format!("{label}:{line}: {message}"),
            None => format!("{label}: {message}"),
        }
    }
}

/// Split a line into blank-separated tokens, dropping a `#` comment that
/// starts a token. `"..."` quotes a part of a token that holds blanks or `#`.
fn tokens(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut current: Option<String> = None;
    let mut quoted = false;
    for c in line.chars() {
        if quoted {
            if c == '"' {
                quoted = false;
            } else {
                current.get_or_insert_with(String::new).push(c);
            }
        } else if c == '"' {
            quoted = true;
            current.get_or_insert_with(String::new);
        } else if c.is_whitespace() {
            out.extend(current.take());
        } else if c == '#' && current.is_none() {
            break;
        } else {
            current.get_or_insert_with(String::new).push(c);
        }
    }
    if quoted {
        return Err("unterminated quote".into());
    }
    out.extend(current);
    Ok(out)
}

fn number(token: &str) -> Result<u64, String> {
    let Some(hex) = token.strip_prefix("0x").or_else(|| token.strip_prefix("0X")) else {
        if !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!(
                "{token:?} needs a 0x prefix (every number in a memory map is hexadecimal)"
            ));
        }
        return Err(format!("expected a hexadecimal number with 0x, not {token:?}"));
    };
    if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("expected a hexadecimal number with 0x, not {token:?}"));
    }
    u64::from_str_radix(hex, 16).map_err(|_| format!("{token} does not fit in 64 bits"))
}

/// `region <addr> r-x|rwx size=<len> absent [name=<name>]`: code that exists
/// but this load does not hold, as `(address, size)` in address units.
fn absent(operands: &[String]) -> Result<(u64, u64, Option<String>), String> {
    let [address, perms, attributes @ ..] = operands else {
        return Err("region needs an address and permissions: region <addr> r-x size=<len> absent".into());
    };
    let address = number(address)?;
    if !matches!(perms.as_str(), "r-x" | "rwx") {
        return Err(format!("an absent region is code: {perms:?} must be r-x or rwx"));
    }
    let (mut size, mut name) = (None, None);
    for attribute in attributes {
        match attribute.split_once('=') {
            None if attribute == "absent" => {}
            Some(("size", value)) => {
                if size.replace(number(value)?).is_some() {
                    return Err("size given twice".into());
                }
            }
            Some(("name", value)) if !value.is_empty() => {
                if name.replace(value.to_string()).is_some() {
                    return Err("name given twice".into());
                }
            }
            _ => {
                return Err(format!(
                    "{attribute:?} does not apply to an absent region (it takes size= and name=)"
                ))
            }
        }
    }
    match size {
        None => Err("an absent region needs size=".into()),
        Some(0) => Err("size=0x0 leaves the region empty".into()),
        Some(size) => Ok((address, size, name)),
    }
}

fn region(
    operands: &[String],
    dir: &Path,
    files: &mut BTreeMap<PathBuf, Arc<[u8]>>,
    read: &mut dyn FnMut(&Path) -> std::io::Result<Vec<u8>>,
) -> Result<(LoadRegion, Option<(String, u64)>), String> {
    let [address, perms, attributes @ ..] = operands else {
        return Err("region needs an address and permissions: region <addr> r--|rw-|r-x|rwx ...".into());
    };
    let address = number(address)?;
    let (write, execute) = match perms.as_str() {
        "r--" => (false, false),
        "rw-" => (true, false),
        "r-x" => (false, true),
        "rwx" => (true, true),
        _ => return Err(format!("{perms:?} is not a permission set (expected r--, rw-, r-x or rwx)")),
    };
    let (mut file, mut offset, mut size, mut volatile, mut isa) = (None, None, None, false, None);
    let mut name: Option<String> = None;
    for attribute in attributes {
        let (key, value) = match attribute.split_once('=') {
            Some((key, value)) => (key, Some(value)),
            None => (attribute.as_str(), None),
        };
        let twice = || format!("{key} given twice");
        match (key, value) {
            ("file", Some(path)) => {
                if path.is_empty() {
                    return Err("file= needs a path".into());
                }
                if file.replace(path.to_string()).is_some() {
                    return Err(twice());
                }
            }
            ("offset", Some(value)) => {
                if offset.replace(number(value)?).is_some() {
                    return Err(twice());
                }
            }
            ("size", Some(value)) => {
                if size.replace(number(value)?).is_some() {
                    return Err(twice());
                }
            }
            ("volatile", None) => {
                if std::mem::replace(&mut volatile, true) {
                    return Err(twice());
                }
            }
            ("isa", Some(value)) => {
                if isa.replace(mode(value)?).is_some() {
                    return Err(twice());
                }
            }
            ("name", Some(value)) => {
                if value.is_empty() {
                    return Err("name= needs a name".into());
                }
                if name.replace(value.to_string()).is_some() {
                    return Err(twice());
                }
            }
            _ => {
                return Err(format!(
                    "unknown region attribute {attribute:?} (expected file=, offset=, size=, volatile, isa= or name=)"
                ))
            }
        }
    }
    if size == Some(0) {
        return Err("size=0x0 leaves the region empty".into());
    }
    if isa.is_some() && !execute {
        return Err("isa= needs an executable region (r-x or rwx)".into());
    }
    let with_isa = |region: LoadRegion| {
        let region = match isa {
            Some(isa) => region.isa(isa),
            None => region,
        };
        match &name {
            Some(name) => region.named(name.as_str()),
            None => region,
        }
    };
    let Some(path) = file else {
        if offset.is_some() {
            return Err("offset= needs file= (a zero-filled region has no file to take bytes from)".into());
        }
        let size = size.ok_or("a region without file= is zero-filled and needs size=")?;
        return Ok((
            with_isa(LoadRegion::zero_filled(address, size).writable(write).executable(execute).volatile(volatile)),
            None,
        ));
    };
    if volatile {
        return Err("volatile needs a region without file= (device memory has no file bytes)".into());
    }
    let resolved = dir.join(&path);
    let data = match files.get(&resolved) {
        Some(data) => Arc::clone(data),
        None => {
            let data: Arc<[u8]> = read(&resolved)
                .map_err(|e| format!("cannot read {path} (resolved to {}): {e}", resolved.display()))?
                .into();
            files.insert(resolved, Arc::clone(&data));
            data
        }
    };
    let length = data.len() as u64;
    let offset = offset.unwrap_or(0);
    if offset > length {
        return Err(format!("offset 0x{offset:x} is past the end of {path} (0x{length:x} bytes)"));
    }
    let available = length - offset;
    let size = match size {
        Some(size) if size > available => {
            return Err(format!(
                "{path} has 0x{available:x} bytes after offset 0x{offset:x}, not the 0x{size:x} that size= states"
            ))
        }
        Some(size) => size,
        None if available == 0 => {
            return Err(format!("{path} has no bytes after offset 0x{offset:x}"));
        }
        None => available,
    };
    let bytes: Arc<[u8]> = if offset == 0 && size == length {
        data
    } else {
        data[offset as usize..(offset + size) as usize].into()
    };
    Ok((with_isa(LoadRegion::bytes(address, bytes).writable(write).executable(execute)), Some((path, offset))))
}

fn entry(operands: &[String]) -> Result<LoadEntry, String> {
    let (operand, stated) = match operands {
        [operand] => (operand, None),
        [operand, isa] => (operand, Some(mode(isa)?)),
        _ => return Err("entry takes one address and an optional mode: entry <addr>[=<name>] [arm|thumb]".into()),
    };
    let entry = match operand.split_once('=') {
        Some((address, name)) => {
            if name.trim().is_empty() {
                return Err(format!("entry {address}= needs a name after ="));
            }
            LoadEntry::new(number(address)?).named(name)
        }
        None => LoadEntry::new(number(operand)?),
    };
    let entry = match stated {
        Some(isa) => entry.isa(isa),
        None => entry,
    };
    entry.stated_isa()?;
    Ok(entry)
}

fn mode(token: &str) -> Result<ArmIsa, String> {
    match token {
        "arm" => Ok(ArmIsa::Arm),
        "thumb" => Ok(ArmIsa::Thumb),
        _ => Err(format!("{token:?} is not an ISA (expected arm or thumb)")),
    }
}

fn vectors(operands: &[String]) -> Result<VectorTable, String> {
    let [kind, address, rest @ ..] = operands else {
        return Err("vectors needs a kind and an address: vectors cortex-m <addr> [slots=<n>] or vectors arm <addr>".into());
    };
    if kind == "arm" {
        let address = number(address)?;
        return match rest {
            [] => Ok(VectorTable::arm(address)),
            _ => Err("vectors arm takes only an address".into()),
        };
    }
    if kind != "cortex-m" {
        return Err(format!("unknown vector table kind {kind:?} (expected cortex-m or arm)"));
    }
    let address = number(address)?;
    match rest {
        [] => Ok(VectorTable::cortex_m(address)),
        [slots] => {
            let Some(value) = slots.strip_prefix("slots=") else {
                return Err(format!("unknown vectors attribute {slots:?} (expected slots=)"));
            };
            let slots = number(value)?;
            if !(2..=512).contains(&slots) {
                return Err(format!(
                    "slots={value} is out of range (0x2 to 0x200, counting the stack pointer)"
                ));
            }
            Ok(VectorTable::cortex_m_with_slots(address, slots as u32))
        }
        _ => Err("vectors takes at most one slots= after the address".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        files.insert(PathBuf::from("fw/flash.bin"), (0u8..0x40).collect());
        files.insert(PathBuf::from("fw/ram.bin"), vec![0xaa; 0x10]);
        files.insert(PathBuf::from("/abs/rom.bin"), vec![0x55; 8]);
        files
    }

    fn parse(text: &str) -> Result<MapFile, String> {
        let files = files();
        MapFile::parse(text, "fw.map", Path::new("fw"), &mut |path| {
            files.get(path).cloned().ok_or_else(|| std::io::ErrorKind::NotFound.into())
        })
    }

    fn entries(addresses: &[u64]) -> Vec<LoadEntry> {
        addresses.iter().map(|&address| LoadEntry::new(address)).collect()
    }

    fn resolve(text: &str, addresses: &[u64]) -> Result<ResolvedMap, String> {
        parse(text)?.resolve(None, None, &entries(addresses))
    }

    fn error(text: &str) -> String {
        resolve(text, &[]).expect_err("the map is refused")
    }

    fn bytes(region: &LoadRegion) -> &[u8] {
        match &region.bytes {
            RegionBytes::Bytes(data) => data,
            RegionBytes::Zero(_) => panic!("zero-filled"),
        }
    }

    const HEAD: &str = "target ARM:LE:32:v5t:default\nisa thumb\n";

    #[test]
    fn a_map_becomes_regions_entries_and_tables() {
        let map = resolve(
            "# two banks\n\
             target ARM:LE:32:Cortex:default\n\
             region 0x08000000 r-x file=flash.bin size=0x20   # code\n\
             region 0x20000000 rw- file=flash.bin offset=0x20 size=0x10\n\
             region 0x20000010 rwx size=0x100\n\
             region 0x40000000 rw- size=0x1000 volatile\n\
             region 0x10000 r-- file=/abs/rom.bin\n\
             vectors cortex-m 0x08000000 slots=0x10\n\
             entry 0x08000011=start\n",
            &[0x0800_0021],
        )
        .unwrap();
        assert_eq!(map.target, "ARM:LE:32:Cortex:default");
        assert_eq!(map.isa, Some(ArmIsa::Thumb), "a Cortex-M table implies Thumb");
        let r = &map.map.regions;
        assert_eq!((r[0].address, r[0].write, r[0].execute), (0x0800_0000, false, true));
        assert_eq!(bytes(&r[0]), &(0u8..0x20).collect::<Vec<_>>()[..]);
        assert_eq!(bytes(&r[1]), &(0x20u8..0x30).collect::<Vec<_>>()[..], "one file behind two regions");
        assert_eq!((r[1].write, r[1].execute), (true, false));
        assert_eq!((r[2].bytes.clone(), r[2].write, r[2].execute), (RegionBytes::Zero(0x100), true, true));
        assert!(r[3].volatile && !r[2].volatile);
        assert_eq!(bytes(&r[4]), &[0x55; 8], "an absolute path is taken as it is");
        assert_eq!(map.map.vector_tables, vec![VectorTable::cortex_m_with_slots(0x0800_0000, 16)]);
        assert_eq!(map.map.entries, vec![LoadEntry::new(0x0800_0011).named("start"), LoadEntry::new(0x0800_0021)]);
        assert_eq!(parse(&format!("{HEAD}region 0x0 r-x file=flash.bin\nentry 0x1")).unwrap().loaded_bytes(), 0x40);
    }

    #[test]
    fn a_region_keeps_its_name_and_its_file() {
        let map = resolve(
            &format!("{HEAD}region 0x0 r-x file=flash.bin name=flash\nregion 0x100 rw- file=flash.bin offset=0x20 size=0x8\nregion 0x200 rw- size=0x4 name=bss\nentry 0x1\n"),
            &[],
        )
        .unwrap();
        let names: Vec<Option<&str>> = map.map.regions.iter().map(|r| r.name.as_deref()).collect();
        assert_eq!(names, [Some("flash"), None, Some("bss")]);
        assert_eq!(map.region_file(0x0), Some(("flash.bin", 0)));
        assert_eq!(map.region_file(0x100), Some(("flash.bin", 0x20)));
        assert_eq!(map.region_file(0x200), None, "zero fill has no file");
    }

    #[test]
    fn region_files_are_relative_to_the_map() {
        let mut seen = Vec::new();
        let text = format!("{HEAD}region 0x0 r-x file=sub/a.bin\nregion 0x100 r-- \"file=../b c.bin\"\nentry 0x1\n");
        let map = MapFile::parse(&text, "maps/fw.map", Path::new("maps"), &mut |path| {
            seen.push(path.to_path_buf());
            Ok(vec![1, 2])
        })
        .unwrap();
        assert_eq!(seen, [PathBuf::from("maps/sub/a.bin"), PathBuf::from("maps/../b c.bin")]);
        assert_eq!(map.map.regions.len(), 2);
    }

    #[test]
    fn the_command_line_overrides_the_file() {
        let text = format!("{HEAD}region 0x0 r-x file=flash.bin\nentry 0x0\n");
        let file = parse(&text).unwrap();
        let map = file.resolve(Some("ARM:LE:32:v7:default"), Some(ArmIsa::Arm), &entries(&[0x10])).unwrap();
        assert_eq!((map.target.as_str(), map.isa), ("ARM:LE:32:v7:default", Some(ArmIsa::Arm)));
        assert_eq!(map.map.entries.len(), 2);
        let no_entries = parse("target x86:LE:32:default\nregion 0x0 r-x file=flash.bin\n").unwrap();
        assert!(no_entries.resolve(None, None, &[]).is_err());
        assert!(no_entries.resolve(None, None, &entries(&[0x4])).is_ok(), "--entry is enough to start from");
    }

    #[test]
    fn every_mistake_names_its_line() {
        let code = "region 0x0 r-x file=flash.bin\n";
        let cases: &[(String, &str)] = &[
            (format!("{HEAD}{code}region 0x100 r-- file=flash.bin size=0x80\nentry 0x0"),
             "fw.map:4: flash.bin has 0x40 bytes after offset 0x0, not the 0x80 that size= states"),
            (format!("{HEAD}{code}region 0x100 r-- file=flash.bin offset=0x50\nentry 0x0"),
             "fw.map:4: offset 0x50 is past the end of flash.bin (0x40 bytes)"),
            (format!("{HEAD}{code}region 0x100 r-- file=flash.bin offset=0x40\nentry 0x0"),
             "fw.map:4: flash.bin has no bytes after offset 0x40"),
            (format!("{HEAD}region 0x0 r-x file=bank1.bin\nentry 0x0"),
             "fw.map:3: cannot read bank1.bin (resolved to fw/bank1.bin): entity not found"),
            (format!("{HEAD}region 0x0 r-- file=flash.bin\nentry 0x0"),
             "fw.map: no region is executable; give the code region r-x or rwx"),
            (format!("{HEAD}{code}"),
             "fw.map: nothing to start discovery from; add an entry or vectors line, or pass --entry/--addr"),
            (format!("isa thumb\n{code}entry 0x0"),
             "fw.map: no target; add 'target <SLEIGH-language-id>' or pass --target"),
            (format!("target ARM:LE:32:v5t:default\n{code}entry 0x0"),
             "fw.map:2: a 32-bit ARM map needs 'isa arm' or 'isa thumb' (or --isa), a 'vectors cortex-m' line, or isa= on every executable region"),
            (format!("target ARM:LE:32:v5t:default\nisa arm\n{code}entry 0x0\nentry 0x21 arm"),
             "fw.map:5: entry 0x21 is a Thumb address (bit 0 set) but states arm"),
            (format!("target ARM:LE:32:v5t:default\nisa arm\n{code}entry 0x0 big"),
             "fw.map:4: \"big\" is not an ISA (expected arm or thumb)"),
            (format!("{HEAD}{code}region 0x100 rw- size=0x4 isa=arm\nentry 0x0"),
             "fw.map:4: isa= needs an executable region (r-x or rwx)"),
            (format!("target x86:LE:32:default\nregion 0x0 r-x file=flash.bin isa=arm\nentry 0x0"),
             "fw.map:2: isa= applies only to a 32-bit ARM target, not x86:LE:32:default"),
            (format!("target x86:LE:32:default\n{code}entry 0x0 thumb"),
             "fw.map:3: an entry mode applies only to a 32-bit ARM target, not x86:LE:32:default"),
            (format!("{HEAD}region 0x0 r-x file=flash.bin size=1000\nentry 0x0"),
             "fw.map:3: \"1000\" needs a 0x prefix (every number in a memory map is hexadecimal)"),
            (format!("{HEAD}{code}region 0x100 rw- file=ram.bin volatile\nentry 0x0"),
             "fw.map:4: volatile needs a region without file= (device memory has no file bytes)"),
            (format!("{HEAD}{code}zero 0x100 0x10\nentry 0x0"),
             "fw.map:4: unknown directive \"zero\" (expected target, isa, region, entry or vectors)"),
            (format!("{HEAD}target x86:LE:32:default\n{code}entry 0x0"), "fw.map:3: target given twice (first on line 1)"),
            (format!("{HEAD}isa arm\n{code}entry 0x0"), "fw.map:3: isa given twice (first on line 2)"),
            (format!("{HEAD}{code}region 0x100 rw-\nentry 0x0"),
             "fw.map:4: a region without file= is zero-filled and needs size="),
            (format!("{HEAD}{code}region 0x100 rw- offset=0x4 size=0x4\nentry 0x0"),
             "fw.map:4: offset= needs file= (a zero-filled region has no file to take bytes from)"),
            (format!("{HEAD}{code}region 0x100 rw- size=0x0\nentry 0x0"), "fw.map:4: size=0x0 leaves the region empty"),
            (format!("{HEAD}{code}region 0x100 rw- size=0x4 size=0x8\nentry 0x0"), "fw.map:4: size given twice"),
            (format!("{HEAD}{code}region 0x100 r-w size=0x4\nentry 0x0"),
             "fw.map:4: \"r-w\" is not a permission set (expected r--, rw-, r-x or rwx)"),
            (format!("{HEAD}{code}region 0x100 rw- size=0x4 bank=1\nentry 0x0"),
             "fw.map:4: unknown region attribute \"bank=1\" (expected file=, offset=, size=, volatile, isa= or name=)"),
            (format!("{HEAD}{code}region 0x100 rw- size=0x4 name=\nentry 0x0"), "fw.map:4: name= needs a name"),
            (format!("{HEAD}region 0x0 r-x file=flash.bin name=ram\nregion 0x100 rw- size=0x4 name=ram\nentry 0x0"),
             "fw.map:4: name=ram given to two regions (first on line 3)"),
            (format!("{HEAD}{code}entry 0x0=\n"), "fw.map:4: entry 0x0= needs a name after ="),
            (format!("{HEAD}{code}entry 0x0 arm 0x2\n"),
             "fw.map:4: entry takes one address and an optional mode: entry <addr>[=<name>] [arm|thumb]"),
            (format!("{HEAD}{code}isa=thumb\n"), "fw.map:4: unknown directive \"isa=thumb\" (expected target, isa, region, entry or vectors)"),
            (format!("{HEAD}{code}vectors mips 0x0\n"), "fw.map:4: unknown vector table kind \"mips\" (expected cortex-m or arm)"),
            (format!("{HEAD}{code}vectors arm 0x0 slots=0x8\n"), "fw.map:4: vectors arm takes only an address"),
            (format!("target ARM:LE:32:v5t:default\n{code}vectors cortex-m 0x0\nvectors arm 0x20\n"),
             "fw.map:4: a map holds Cortex-M or ARM exception tables, not both"),
            (format!("target x86:LE:32:default\n{code}vectors arm 0x0"),
             "fw.map:3: vectors arm needs a 32-bit ARM target, not x86:LE:32:default"),
            (format!("{HEAD}{code}vectors cortex-m 0x0 slots=0x201\n"),
             "fw.map:4: slots=0x201 is out of range (0x2 to 0x200, counting the stack pointer)"),
            (format!("target ARM:LE:32:Cortex:default\nisa arm\n{code}vectors cortex-m 0x0\n"),
             "fw.map:4: vectors cortex-m needs Thumb code, but this map decodes as arm"),
            (format!("target x86:LE:32:default\nisa thumb\n{code}entry 0x0"),
             "fw.map:2: isa applies only to a 32-bit ARM target, not x86:LE:32:default"),
            (format!("target x86:LE:32:default\n{code}vectors cortex-m 0x0"),
             "fw.map:3: vectors cortex-m needs a 32-bit ARM target, not x86:LE:32:default"),
            (format!("{HEAD}region 0x0 r-x \"file=flash.bin\nentry 0x0"), "fw.map:3: unterminated quote"),
            (format!("{HEAD}region 0xg r-x file=flash.bin\nentry 0x0"),
             "fw.map:3: expected a hexadecimal number with 0x, not \"0xg\""),
            (format!("{HEAD}region 0x10000000000000000 r-x file=flash.bin\nentry 0x0"),
             "fw.map:3: 0x10000000000000000 does not fit in 64 bits"),
        ];
        for (text, expected) in cases {
            assert_eq!(error(text), *expected, "{text}");
        }
        let arm = parse(&format!("target ARM:LE:32:v5t:default\nisa arm\n{code}entry 0x0")).unwrap();
        assert!(arm.resolve(None, None, &entries(&[0x11])).is_ok(), "an odd entry is Thumb in an arm map");
        assert_eq!(
            arm.resolve(None, None, &[LoadEntry::new(0x11).isa(ArmIsa::Arm)]).unwrap_err(),
            "fw.map: --entry: entry 0x11 is a Thumb address (bit 0 set) but states arm"
        );
        let regions = parse(
            "target ARM:LE:32:v5t:default\nregion 0x0 r-x file=flash.bin isa=arm\nregion 0x100 r-x file=ram.bin isa=thumb\nentry 0x0",
        )
        .unwrap()
        .resolve(None, None, &[])
        .unwrap();
        assert_eq!(regions.isa, None, "isa= on every executable region is enough");
        let arm_table = |head: &str| parse(&format!("{head}{code}vectors arm 0x0")).unwrap().resolve(None, None, &[]).unwrap().isa;
        assert_eq!(arm_table("target ARM:LE:32:v7:default\n"), Some(ArmIsa::Arm), "the table implies arm");
        assert_eq!(arm_table(HEAD), Some(ArmIsa::Thumb), "a thumb map may hold an ARM exception table");
        assert_eq!(
            regions.map.regions.iter().map(|r| r.isa).collect::<Vec<_>>(),
            [Some(ArmIsa::Arm), Some(ArmIsa::Thumb)]
        );
        let stated = parse(&format!("target ARM:LE:32:v5t:default\nisa thumb\n{code}entry 0x0=boot arm\nentry 0x9 thumb"))
            .unwrap();
        assert_eq!(
            stated.map.entries.iter().map(|e| (e.address, e.isa)).collect::<Vec<_>>(),
            [(0x0, Some(ArmIsa::Arm)), (0x9, Some(ArmIsa::Thumb))]
        );
    }

    #[test]
    fn load_refusals_name_their_lines() {
        let file = parse(&format!(
            "{HEAD}region 0x0 r-x file=flash.bin\nregion 0x20 rw- size=0x10\nentry 0x0\nentry 0x31=x\nvectors cortex-m 0x0"
        ))
        .unwrap();
        let cases = [
            ("memory map: regions at 0x0 and 0x20 overlap", "fw.map:4: region 0x20 overlaps region 0x0 on line 3"),
            ("entry 0x31 is outside every executable region", "fw.map:6: entry 0x31 is outside every executable region"),
            ("entry 0x99 is outside every executable region", "fw.map: entry 0x99 is outside every executable region"),
            ("vector table 0x0 has no Thumb handler", "fw.map:7: vector table 0x0 has no Thumb handler"),
            ("a memory map needs at least one region", "fw.map: a memory map needs at least one region"),
        ];
        for (refusal, expected) in cases {
            assert_eq!(file.explain(refusal), expected);
        }
        let same = parse(&format!("{HEAD}region 0x0 r-x file=flash.bin\nregion 0x0 rw- size=0x4\nentry 0x0")).unwrap();
        assert_eq!(same.explain("regions at 0x0 and 0x0 overlap"), "fw.map:4: region 0x0 overlaps region 0x0 on line 3");
    }

    #[test]
    fn comments_and_quotes() {
        assert_eq!(tokens("  # all comment").unwrap(), Vec::<String>::new());
        assert_eq!(tokens("entry 0x1=a#b # tail").unwrap(), ["entry", "0x1=a#b"]);
        assert_eq!(tokens("target \"x86:LE:16:Real Mode\"").unwrap(), ["target", "x86:LE:16:Real Mode"]);
        assert_eq!(tokens("region 0x0 r-- file=\"a b#.bin\"").unwrap(), ["region", "0x0", "r--", "file=a b#.bin"]);
    }

    #[test]
    fn an_absent_region_holds_externals_not_bytes() {
        let text = "target 8051:BE:16:default\n\
                    region 0x0 r-x size=0x1000 absent name=rom\n\
                    region 0x1000 r-x file=flash.bin\n\
                    entry 0x1000\n\
                    entry 0x28=rom_write\n";
        let map = resolve(text, &[0x30]).unwrap().map;
        assert_eq!(map.regions.len(), 1);
        assert_eq!(map.absent, [(0x0, 0x1000)]);
        assert_eq!(map.entries.iter().map(|e| e.address).collect::<Vec<_>>(), [0x1000]);
        let externals: Vec<_> = map.externals.iter().map(|e| (e.address, e.name.clone())).collect();
        assert_eq!(externals, [(0x28, Some("rom_write".to_string())), (0x30, None)]);
        assert!(map.is_absent(0xfff) && !map.is_absent(0x1000));
    }

    #[test]
    fn an_absent_region_is_checked() {
        let head = "target 8051:BE:16:default\nregion 0x1000 r-x file=flash.bin\nentry 0x1000\n";
        for (line, expected) in [
            ("region 0x0 r-x absent", "fw.map:4: an absent region needs size="),
            ("region 0x0 r-- size=0x10 absent", "fw.map:4: an absent region is code"),
            ("region 0x0 r-x size=0x10 absent file=flash.bin", "does not apply to an absent region"),
            ("region 0xff0 r-x size=0x20 absent", "fw.map:4: absent region 0xff0 overlaps the region on line 2"),
            ("region 0x0 r-x size=0x10 absent\nregion 0x8 r-x size=0x10 absent", "fw.map:5: absent region 0x8 overlaps the absent region on line 4"),
        ] {
            let err = error(&format!("{head}{line}\n"));
            assert!(err.contains(expected), "{line}: {err}");
        }
    }
}
