//! `unmappedvolatile`: device registers outside a bare-metal image keep every access.

use serde_json::Value;

use crate::common;

fn function(words: &[u32], option: &str) -> String {
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "decompile-all", image.path().to_str().unwrap(), "--json", "--raw-image", "--target", "ARM:LE:32:v7:default",
        "--base", "0x20000", "--entry", "0x20000", "--isa", "arm", "--option", "unmappedvolatile", option,
        "--sleighpath", specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    let output: Value = serde_json::from_str(&stdout).unwrap();
    output["functions"][0]["code"].as_str().unwrap().to_owned()
}

#[test]
fn both_writes_and_the_unused_read_stay() {
    // movw r3,#0x1010; movt r3,#0x4002; mov r2,#1; str r2,[r3]; mov r2,#2; str r2,[r3]; ldr r2,[r3]; bx lr
    let words = [0xe3013010, 0xe3443002, 0xe3a02001, 0xe5832000, 0xe3a02002, 0xe5832000, 0xe5932000, 0xe12fff1e];
    let on = function(&words, "on");
    assert_eq!(on.matches("dat_40021010").count(), 3, "{on}");
    let off = function(&words, "off");
    assert_eq!(off.matches("dat_40021010").count(), 1, "{off}");
}

#[test]
fn a_poll_after_the_write_that_started_it_ends() {
    // movw r3,#0x1010; movt r3,#0x4002; mov r2,#0x80000000; str r2,[r3];
    // 1: ldr r2,[r3]; cmp r2,#0; blt 1b; str r0,[r3,#4]; bx lr
    let words = [
        0xe3013010, 0xe3443002, 0xe3a02102, 0xe5832000, 0xe5932000, 0xe3520000, 0xbafffffc, 0xe5830004, 0xe12fff1e,
    ];
    let on = function(&words, "on");
    assert!(on.contains("dat_40021014 = a0;") && !on.contains("while( true )"), "{on}");
    let off = function(&words, "off");
    assert!(!off.contains("dat_40021014"), "{off}");
}

/// An ELF32 ARM object whose `.text` is `words`, with `f` at its start.
fn object(words: &[u32]) -> Vec<u8> {
    let text: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let names = b"\0.text\0.symtab\0.strtab\0f\0";
    let (text_at, names_at) = (52u32, 52 + text.len() as u32);
    let symbols_at = (names_at + names.len() as u32).next_multiple_of(4);
    let sections_at = symbols_at + 32;
    let mut out = b"\x7fELF\x01\x01\x01\0\0\0\0\0\0\0\0\0".to_vec();
    let half = |out: &mut Vec<u8>, value: u16| out.extend(value.to_le_bytes());
    let word = |out: &mut Vec<u8>, value: u32| out.extend(value.to_le_bytes());
    half(&mut out, 1); // ET_REL
    half(&mut out, 40); // EM_ARM
    for value in [1, 0, 0, sections_at, 0x0500_0000] {
        word(&mut out, value);
    }
    for value in [52, 0, 0, 40, 4, 3] {
        half(&mut out, value);
    }
    out.extend(&text);
    out.extend(names);
    out.resize(symbols_at as usize + 16, 0);
    for value in [23, 0, text.len() as u32] {
        word(&mut out, value);
    }
    out.extend([0x12, 0, 1, 0]); // a global function in .text
    let sections: [[u32; 10]; 4] = [
        [0; 10],
        [1, 1, 6, 0, text_at, text.len() as u32, 0, 0, 4, 0],
        [7, 2, 0, 0, symbols_at, 32, 3, 1, 4, 16],
        [15, 3, 0, 0, names_at, names.len() as u32, 0, 0, 1, 0],
    ];
    sections.iter().flatten().for_each(|&value| word(&mut out, value));
    out
}

const POLL: [u32; 9] =
    [0xe3013010, 0xe3443002, 0xe3a02102, 0xe5832000, 0xe5932000, 0xe3520000, 0xbafffffc, 0xe5830004, 0xe12fff1e];

#[test]
fn an_object_file_keeps_its_register_accesses() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), object(&POLL)).unwrap();
    let specs = common::repo_root().join("specs");
    for (option, whole) in [("on", true), ("off", false)] {
        let (stdout, stderr, status) = common::run_kuna(&[
            "decompile-all", file.path().to_str().unwrap(), "--option", "unmappedvolatile", option, "--sleighpath",
            specs.to_str().unwrap(),
        ]);
        assert_eq!(status, 0, "{stderr}");
        assert_eq!(stdout.contains("dat_40021014 = a0;"), whole, "{option}: {stdout}");
    }
}

#[test]
fn an_exported_project_declares_its_registers_volatile() {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("poll.bin");
    std::fs::write(&image, POLL.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let project = dir.path().join("out");
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "decompile-project", image.to_str().unwrap(), "--raw-image", "--target", "ARM:LE:32:v7:default", "--base",
        "0x20000", "--entry", "0x20000", "--isa", "arm", "-o", project.to_str().unwrap(), "--sleighpath",
        specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stdout}{stderr}");
    let header = std::fs::read_to_string(project.join("poll.bin.h")).unwrap();
    for name in ["dat_40021010", "dat_40021014"] {
        assert!(header.lines().any(|l| l.starts_with("extern volatile ") && l.ends_with(&format!(" {name};"))), "{header}");
    }
}

#[test]
fn a_discarded_read_through_a_walking_pointer_stays() {
    // for (p = 0x40021000; p != 0x40021020; p++) { ldr r1,[r3]; ldr r1,[r3],#4; add r0,r0,r1 }
    let words = [
        0xe3013000, 0xe3443002, 0xe2832020, 0xe3a00000, 0xe5931000, 0xe4931004,
        0xe0800001, 0xe1530002, 0x1afffffa, 0xe12fff1e,
    ];
    let reads = |code: &str| code.lines().filter(|l| l.contains("= *") || l.contains("+= *")).count();
    let on = function(&words, "on");
    assert_eq!(reads(&on), 2, "{on}");
    let off = function(&words, "off");
    assert_eq!(reads(&off), 1, "{off}");
}
