//! Debug info an assembler wrote.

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
fn an_assembler_unit_states_no_prototype() {
    let all = decompile_all("asmproto_arm_le32.o");
    assert!(all.contains("int scale(int a0,int a1)") && all.contains("return scale(a0,3) + a0;"), "{all}");
}
