//! Functions of a headerless image that never return.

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

/// At 0x10000 (GNU as, A32): `push {r4,lr}; bl 0x1000c; pop {r4,pc}`; 0x1000c
/// `cmp r0,#0; bne 1f; ldr r0,2f; bl 0x1002c; 2: .word 0x4863bfec; 1: add
/// r0,r0,#1; pop {r4,pc}`; 0x1002c `push {r4,lr}; bl 0x1003c; 1: wfi; b 1b`;
/// 0x1003c `str r0,[r0,#4]; bx lr`.
const PANIC: &str = "10402de9000000eb1080bde810402de9000050e30200001a00009fe5020000ebecbf6348010080e21080bde810402de9\
010000eb03f020e3fdffffea040080e51eff2fe1";

#[test]
fn a_call_to_an_endless_loop_does_not_run_into_the_pool_behind_it() {
    let all = decompile_all(PANIC, "arm");
    assert!(all.contains("sub_1002c((void *)0x4863bfec); // no-return") && !all.contains("halt_"), "{all}");
    // The logger returns, and so does the caller's other path.
    assert!(!all.contains("sub_1003c(a0); // no-return") && all.contains("return a0 + 1;"), "{all}");
}
