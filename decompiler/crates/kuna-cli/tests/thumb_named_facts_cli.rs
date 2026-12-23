//! A fact keyed by name reaches a Thumb function the image defines.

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

/// Its symbol is at the odd address, its code and every call to it at the even one.
#[test]
fn a_linked_thumb_helper_has_its_declared_prototype() {
    let all = decompile_all("longdiv_thumb");
    assert!(all.contains("__aeabi_uidivmod(a0,a1) >> 0x20"), "{all}");
}
