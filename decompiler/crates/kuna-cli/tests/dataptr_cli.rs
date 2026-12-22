//! (kuna `ptrentry` with the inventory closure) A function only a data pointer
//! names is listed on AArch64 and RISC-V object files and in an ARM32 memory
//! map, and so is what it calls; x86-64, whose non-PIC switch tables are
//! absolute addresses too, is left out.

use serde_json::Value;

use crate::common;

fn functions(image: &str, args: &[&str]) -> Vec<u64> {
    let image = common::repo_root().join("decompiler/crates/kuna-analysis/tests/fixtures").join(image);
    let specs = common::repo_root().join("specs");
    let mut all = vec!["functions", image.to_str().unwrap()];
    all.extend(args);
    all.extend(["--json", "--sleighpath", specs.to_str().unwrap()]);
    let (stdout, stderr, status) = common::run_kuna(&all);
    assert_eq!(status, 0, "{all:?}: {stderr}");
    let doc: Value = serde_json::from_str(&stdout).expect("JSON document");
    doc["functions"].as_array().unwrap().iter().map(|f| f["address"].as_u64().unwrap()).collect()
}

/// (image, extra args, [op_open, op_close, cb_zero, cb_twice, cb_mix], helper_a, init_hook)
const CASES: &[(&str, &[&str], [u64; 5], u64, u64)] = &[
    // ET_EXEC, no relocations: the word scan of .rodata / .init_array.
    ("dataptr_aarch64", &[], [0x4001a0, 0x4001c0, 0x4001d0, 0x4001e0, 0x4001f0], 0x400190, 0x400180),
    // static PIE: the R_AARCH64_RELATIVE list, targets below the scan floor.
    ("dataptr_aarch64_pie", &[], [0x320, 0x340, 0x350, 0x360, 0x370], 0x310, 0x300),
    // 2-byte entry alignment (RVC).
    ("dataptr_riscv64", &[], [0x1129e, 0x112b4, 0x112c6, 0x112ca, 0x112d0], 0x112ba, 0x11234),
];

#[test]
fn data_pointer_targets_are_functions() {
    for &(image, args, targets, _, init_hook) in CASES {
        let found = functions(image, args);
        for target in targets.iter().chain([&init_hook]) {
            assert!(found.contains(target), "{image}: {target:#x} missing from {found:x?}");
        }
    }
}

#[test]
fn a_pointer_targets_callee_is_a_function() {
    for &(image, args, _, helper, _) in CASES {
        let found = functions(image, args);
        assert!(found.contains(&helper), "{image}: helper_a {helper:#x} missing from {found:x?}");
    }
}

/// A callback the relocations name may tail-call out of its gap, past a function
/// the walk decoded; the scanned word of the static build may not.
#[test]
fn a_relocated_callback_tail_calls_out_of_its_gap() {
    assert_eq!(functions("dataptrtail_aarch64_pie", &[]), vec![0x260, 0x270, 0x284, 0x2a0]);
    assert_eq!(functions("dataptrtail_aarch64", &[]), vec![0x400160, 0x400190]);
}

/// A table of code labels (a computed `goto`, a switch of absolute case
/// addresses) names no functions; a table of callbacks next to it does.
#[test]
fn label_tables_are_not_function_pointers() {
    assert_eq!(functions("labeltable_aarch64", &[]), vec![0x4000f0, 0x400100, 0x400110, 0x4001a0, 0x400224]);
    assert_eq!(functions("labeltable_riscv64", &[]), vec![0x1120e, 0x1125a, 0x112d4, 0x11320, 0x1132a]);
}

/// A handler whose address only an instruction takes is a function, and so is
/// what it calls; the jump table's `adr` label is not.
#[test]
fn a_function_only_code_takes_the_address_of_is_a_function() {
    let all = vec![0x4000f0, 0x400100, 0x400120, 0x400130, 0x400140, 0x400150, 0x400210];
    assert_eq!(functions("codetaken_aarch64", &[]), all);
    let found = functions("codetaken_aarch64", &["--option", "ptrentry", "off"]);
    for handler in [0x400100, 0x400120, 0x400130] {
        assert!(!found.contains(&handler), "{handler:#x} listed without ptrentry: {found:x?}");
    }
    let all = vec![0x111f0, 0x1124e, 0x11260, 0x11264, 0x11268, 0x112f8, 0x11302, 0x11314];
    assert_eq!(functions("codetaken_riscv64", &[]), all);
}

/// The slots of an installed AArch64 vector table are functions; empty ones,
/// those of an address that never reaches `VBAR_ELn`, and code that runs on over
/// where a shorter table's next slot would lie are not.
#[test]
fn aarch64_vector_table_slots_are_functions() {
    let mut all = vec![0x400000, 0x400034];
    all.extend((0..13).map(|slot| 0x400800 + slot * 0x80));
    // `plain`; the 8 slots of `short`, the function after them, and `report`.
    all.push(0x401000);
    all.extend((0..9).map(|slot| 0x401800 + slot * 0x80));
    all.push(0x401ca4);
    assert_eq!(functions("a64vectors_aarch64", &[]), all);

    // The same code as a raw image.
    use object::{Object, ObjectSection};
    let bytes = std::fs::read(common::fixture("a64vectors_aarch64")).unwrap();
    let text = object::File::parse(&*bytes).unwrap().section_by_name(".text").unwrap().data().unwrap().to_vec();
    assert_eq!(raw_functions(&text, "0x400000"), all);
}

/// The functions of `bytes` as a raw AArch64 image at `base`, entered there.
fn raw_functions(bytes: &[u8], base: &str) -> Vec<u64> {
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("text.bin");
    std::fs::write(&raw, bytes).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "functions", raw.to_str().unwrap(), "--raw-image", "--target", "AARCH64:LE:64:v8A:default",
        "--base", base, "--entry", base, "--json", "--sleighpath", specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    let doc: Value = serde_json::from_str(&stdout).expect("JSON document");
    doc["functions"].as_array().unwrap().iter().map(|f| f["address"].as_u64().unwrap()).collect()
}

/// The stub at 0x10, named only by the word at 0x30, ends in a branch to code
/// nothing else reaches (0x28), past the walked 0x20: both are functions.
#[test]
fn a_raw_aarch64_pointer_names_a_stub_that_tail_calls_unwalked_code() {
    let mut bytes: Vec<u8> = [
        0xa9bf7bfdu32, 0x94000007, 0xa8c17bfd, 0xd65f03c0, // stp; bl 0x20; ldp; ret
        0x52800023, 0x14000005, // mov w3, #1; b 0x28
        0xd65f03c0, 0xd65f03c0, // ret; ret
        0x52800060, 0xd65f03c0, // mov w0, #3; ret
        0x0b030000, 0xd65f03c0, // add w0, w0, w3; ret
    ].iter().flat_map(|word| word.to_le_bytes()).collect();
    bytes.extend(u64::to_le_bytes(0x40_0010));
    let found = raw_functions(&bytes, "0x400000");
    assert!(found.contains(&0x40_0010) && found.contains(&0x40_0028), "{found:x?}");
}

/// A raw image is one region, so its pointer tables lie among its code. Two
/// callbacks (0x10, 0x18) are named only by the table at 0x28, which also holds
/// an address inside the entry (0x8), a misaligned one, a count and the address
/// of its own first word.
#[test]
fn a_raw_aarch64_image_lists_the_functions_its_own_pointers_name() {
    let image = |base: u64| {
        let mut bytes: Vec<u8> = [
            0xa9bf7bfdu32, 0x94000007, 0xa8c17bfd, 0xd65f03c0, // stp; bl 0x20; ldp; ret
            0x52800020, 0xd65f03c0, // mov w0, #1; ret
            0x52800040, 0xd65f03c0, // mov w0, #2; ret
            0x52800060, 0xd65f03c0, // mov w0, #3; ret
        ].iter().flat_map(|word| word.to_le_bytes()).collect();
        for word in [base + 0x10, base + 0x18, base + 8, base + 0x12, 0x20, base + 0x28] {
            bytes.extend(u64::to_le_bytes(word));
        }
        bytes
    };
    let at = |base: u64, offsets: &[u64]| offsets.iter().map(|o| base + o).collect::<Vec<_>>();
    assert_eq!(raw_functions(&image(0x40_0000), "0x400000"), at(0x40_0000, &[0, 0x10, 0x18, 0x20]));
    // So low that the same words could be counts or sizes.
    assert_eq!(raw_functions(&image(0x2000), "0x2000"), at(0x2000, &[0, 0x20]));
}

#[test]
fn x86_64_data_words_are_not_read() {
    let found = functions("dataptr_x86_64", &["--option", "listing", "on"]);
    let targets = [0x401020, 0x401030, 0x401040, 0x401050, 0x401060];
    assert!(targets.iter().all(|t| !found.contains(t)), "{found:x?}");
}

#[test]
fn ptrentry_off_lists_none_of_them() {
    for &(image, args, targets, _, _) in CASES {
        let mut off = args.to_vec();
        off.extend(["--option", "ptrentry", "off"]);
        let found = functions(image, &off);
        assert!(targets.iter().all(|t| !found.contains(t)), "{image}: {found:x?}");
    }
}

/// Thumb code at 0x10000 (`start` 0x10000, `h1` 0x10020 calls `helper`
/// 0x10060, `h2` 0x10040, an A32 `h3` at 0x10080) and a data region at
/// 0x20000 holding the words 0x10021, 0x10041, 0x10080 and 7.
const PTRMAP_CODE: &str = "4ff40030fee7000000000000000000000000000000000000000000000000000010b5032000f01cf810bd00000000000000000000000000000000000000000000014908607047000010000200000000000000000000000000000000000000000001307047000000000000000000000000000000000000000000000000000000000000a0e31eff2fe1";
const PTRMAP_DATA: &str = "21000100410001008000010007000000";

fn map_functions(extra: &[&str]) -> Vec<u64> {
    let dir = tempfile::tempdir().unwrap();
    let hex = |text: &str| -> Vec<u8> {
        (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
    };
    std::fs::write(dir.path().join("code.bin"), hex(PTRMAP_CODE)).unwrap();
    std::fs::write(dir.path().join("data.bin"), hex(PTRMAP_DATA)).unwrap();
    let map = dir.path().join("ptr.map");
    std::fs::write(
        &map,
        "target ARM:LE:32:v7:default\nregion 0x10000 r-x file=code.bin\nregion 0x20000 rw- file=data.bin\nisa thumb\nentry 0x10000=start\n",
    )
    .unwrap();
    let mut args = vec![map.to_str().unwrap().to_string(), "--memory-map".to_string()];
    args.extend(extra.iter().map(|arg| arg.to_string()));
    let specs = common::repo_root().join("specs");
    let mut all: Vec<&str> = vec!["functions"];
    all.extend(args.iter().map(String::as_str));
    all.extend(["--json", "--sleighpath", specs.to_str().unwrap()]);
    let (stdout, stderr, status) = common::run_kuna(&all);
    assert_eq!(status, 0, "{all:?}: {stderr}");
    let doc: Value = serde_json::from_str(&stdout).expect("JSON document");
    doc["functions"].as_array().unwrap().iter().map(|f| f["address"].as_u64().unwrap() & !1).collect()
}

#[test]
fn a_memory_map_data_word_names_a_thumb_function() {
    // The Thumb words name h1 and h2, and h1's callee is listed. The even
    // word names A32 code in Thumb input, which the pointer cannot be decoded
    // as, so it is no function; 7 is below the scan floor.
    assert_eq!(map_functions(&[]), vec![0x10000, 0x10020, 0x10040, 0x10060]);
    // The call sweep finds the helper without them, and the frame scan h1.
    assert_eq!(map_functions(&["--option", "ptrentry", "off"]), vec![0x10000, 0x10020, 0x10060]);
}
