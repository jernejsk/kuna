//! The integer helpers of the ARM run-time ABI.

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

#[test]
fn a_division_helper_takes_both_operands_and_returns_the_remainder() {
    let all = decompile_all("aeabidiv_thumb.o");
    for call in ["__aeabi_uidivmod(a0,a1) >> 0x20", "__aeabi_idivmod(a0,a1) >> 0x20", "CONCAT44(a1,a0) / CONCAT44(a3,a2)"] {
        assert!(all.contains(call), "{call}: {all}");
    }
}
