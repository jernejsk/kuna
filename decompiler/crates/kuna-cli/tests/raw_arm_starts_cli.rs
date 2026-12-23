//! Function starts of a raw ARM32 image that no call reaches.

use crate::common;
use std::process::Command;

fn decompile_all(hex: &str, isa: &str) -> String {
    let bytes: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), bytes).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kuna"))
        .args(["decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", "ARM:LE:32:v7"])
        .args(["--base", "0x10000", "--entry", "0x10000", "--isa", isa, "--sleighpath"])
        .arg(common::repo_root().join("specs"))
        .output()
        .expect("run kuna");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

/// At 0x10000 (GNU as): A32 `push {r4,lr}; bl 0x10010; bl 0x1003c; pop {r4,pc}`
/// and its two leaves; 0x10018, A32, `push {r4,lr}; ..; pop {r4,pc}`, which
/// nothing names, right behind a return; a table at 0x1002c naming 0x10048 (A32
/// `push {r4,r5,lr}`), 0x1005c (Thumb `push {r4,lr}`), the middle of 0x10018 as
/// Thumb, and 0x10003.
const STARTS: &str = "10402de9010000eb0b0000eb1080bde8010080e21eff2fe110402de90040a0e1faffffeb040080e01080bde848000100\
5d0001002100010003000100050040e21eff2fe10000000030402de9900004e0070084e23080bde80000000010b50924\
001910bd6572726f72205b6b315d207b6b327d20383b3a4b2b4b206b";

#[test]
fn frames_a_word_names_or_a_return_precedes_are_functions() {
    let all = decompile_all(STARTS, "arm");
    let starts: Vec<&str> = all.lines().filter_map(|line| line.strip_prefix("// Function: sub_")?.split(' ').next()).collect();
    assert_eq!(starts, ["10000", "10010", "10018", "1003c", "10048", "1005c"], "{all}");
    assert!(all.contains("return a0 * a0 + 7;") && all.contains("return a0 + 9;"), "{all}");
}
