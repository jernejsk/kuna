//! (kuna `closure`) A declared function start is a root of the inventory
//! closure: what it calls and where it tail-jumps across another entry are
//! functions too, on an object file and on a headerless image.

use serde_json::Value;

use crate::common;

fn functions(args: &[&str]) -> Vec<u64> {
    let specs = common::repo_root().join("specs");
    let mut all = vec!["functions"];
    all.extend(args);
    all.extend(["--json", "--sleighpath", specs.to_str().unwrap()]);
    let (stdout, stderr, status) = common::run_kuna(&all);
    assert_eq!(status, 0, "{all:?}: {stderr}");
    let doc: Value = serde_json::from_str(&stdout).expect("JSON document");
    doc["functions"].as_array().unwrap().iter().map(|f| f["address"].as_u64().unwrap()).collect()
}

/// AArch64 at 0x40000: c4 0x40000 (leaf), c3 0x40010 (leaf), c2 0x40020
/// (bl c3), c1 0x40040 (bl c2, bl c3, b c4), start 0x40070 (b .). Nothing
/// reaches c1; gcc -O2 of chain.c in the K13 notes.
const CHAIN: &str = "00240051c0035fd61f2003d51f2003d501701d532000004b000c0011c0035fd6\
fd7bbfa900040011fd030091f9ffff97a10a80520000014afd7bc1a8c0035fd6fd7bbfa9e303002a\
fd030091f5ffff97e203002ae003032aeeffff97fd7bc1a84000000be7ffff171f2003d51f2003d5\
00000014";

/// x86-64 at 0x1000: `jmp .`, the bytes 48 b8 (a movabs prefix that swallows
/// the next 8 bytes in a linear sweep), c1 0x1004 (call c2; add; ret), c2 0x1010.
const DESYNC: &str = "ebfe48b8e80700000083c001c30f1f008d4703c3";

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
}

/// A stripped ELF64 executable holding `text` at `addr` as `.text`, entry `entry`.
fn elf64(machine: u16, addr: u64, text: &[u8], entry: u64) -> Vec<u8> {
    let shstr = b"\0.text\0.shstrtab\0";
    let text_off = 0x1000u64;
    let shstr_off = text_off + text.len() as u64;
    let sh_off = (shstr_off + shstr.len() as u64 + 7) & !7;
    let mut out = Vec::new();
    out.extend(b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0");
    out.extend(2u16.to_le_bytes()); // ET_EXEC
    out.extend(machine.to_le_bytes());
    out.extend(1u32.to_le_bytes());
    out.extend(entry.to_le_bytes());
    out.extend(64u64.to_le_bytes()); // e_phoff
    out.extend(sh_off.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    for half in [64u16, 56, 1, 64, 3, 2] {
        out.extend(half.to_le_bytes());
    }
    // PT_LOAD r-x
    out.extend(1u32.to_le_bytes());
    out.extend(5u32.to_le_bytes());
    for word in [text_off, addr, addr, text.len() as u64, text.len() as u64, 0x1000] {
        out.extend(word.to_le_bytes());
    }
    out.resize(text_off as usize, 0);
    out.extend(text);
    out.extend(shstr);
    out.resize(sh_off as usize, 0);
    let mut section = |name: u32, kind: u32, flags: u64, address: u64, offset: u64, size: u64| {
        out.extend(name.to_le_bytes());
        out.extend(kind.to_le_bytes());
        for word in [flags, address, offset, size] {
            out.extend(word.to_le_bytes());
        }
        out.extend(0u32.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend(4u64.to_le_bytes());
        out.extend(0u64.to_le_bytes());
    };
    section(0, 0, 0, 0, 0, 0);
    section(1, 1, 6, addr, text_off, text.len() as u64);
    section(7, 3, 0, 0, shstr_off, shstr.len() as u64);
    out
}

#[test]
fn a_declared_function_on_an_object_file_lists_what_it_calls() {
    let dir = tempfile::tempdir().unwrap();
    let elf = dir.path().join("chain.stripped");
    std::fs::write(&elf, elf64(183, 0x40000, &bytes(CHAIN), 0x40070)).unwrap();
    let elf = elf.to_str().unwrap();
    // Without a declaration only the entry is known.
    assert_eq!(functions(&[elf]), vec![0x40070]);
    // c1 declared: c2 and c3 by bl, c4 by the backward tail jump.
    assert_eq!(
        functions(&[elf, "--define-function", "0x40040"]),
        vec![0x40000, 0x40010, 0x40020, 0x40040, 0x40070]
    );
    assert_eq!(
        functions(&[elf, "--assert", "function 0x40040"]),
        vec![0x40000, 0x40010, 0x40020, 0x40040, 0x40070]
    );
}

#[test]
fn a_declared_function_on_a_headerless_image_is_walked_like_an_entry() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("desync.bin");
    std::fs::write(&bin, bytes(DESYNC)).unwrap();
    let bin = bin.to_str().unwrap();
    let raw = ["--raw-image", "--target", "x86:LE:64:default", "--base", "0x1000", "--entry", "0x1000"];
    let mut entry = vec![bin];
    entry.extend(raw);
    entry.extend(["--entry", "0x1004"]);
    let mut declared = vec![bin];
    declared.extend(raw);
    declared.extend(["--define-function", "0x1004"]);
    // The sweep reads c1's call as an immediate; only a walk from c1 finds c2.
    assert_eq!(functions(&entry), vec![0x1000, 0x1004, 0x1010]);
    assert_eq!(functions(&declared), vec![0x1000, 0x1004, 0x1010]);
}

#[test]
fn a_stated_start_lists_its_tail_jump_target_on_a_headerless_image() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("chain.bin");
    std::fs::write(&bin, bytes(CHAIN)).unwrap();
    let bin = bin.to_str().unwrap();
    let raw = ["--raw-image", "--target", "AARCH64:LE:64:v8A:default", "--base", "0x40000", "--entry", "0x40070"];
    for extra in [["--define-function", "0x40040"], ["--entry", "0x40040"]] {
        let mut args = vec![bin];
        args.extend(raw);
        args.extend(extra);
        assert_eq!(functions(&args), vec![0x40000, 0x40010, 0x40020, 0x40040, 0x40070], "{extra:?}");
    }
}
