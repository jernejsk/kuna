//! Extern callees of a non-PIC i386 object.

use std::process::Command;

use crate::common;

fn decompile_all(fixture: &str) -> String {
    let path = common::repo_root().join("decompiler/crates/kuna-analysis/tests/fixtures").join(fixture);
    let output = Command::new(env!("CARGO_BIN_EXE_kuna"))
        .args(["decompile-all", path.to_str().unwrap(), "--sleighpath"])
        .arg(common::repo_root().join("specs"))
        .output()
        .expect("run kuna");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

/// Without PIC, gcc names a callee with a plain `R_386_PC32` and an untyped
/// symbol, as it does a datum: the `E8` before the field makes it a call.
#[test]
fn a_pc32_call_names_its_extern_callee() {
    let all = decompile_all("printfpad_i386.o");
    assert!(all.contains("printf(\"open\\n\");") && all.contains("ready(") && all.contains("delay(5);"), "{all}");
    assert!(!all.contains("sub_"), "{all}");
}
