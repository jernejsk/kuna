//! A `printf` whose recovered arguments contradict its own format.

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

/// Neither a relocatable object nor a target off x86 gets the load-time format
/// override, and the recovery does not see a `double` in a vector register or a
/// value in a pair of core ones.
#[test]
fn a_double_word_argument_is_passed_whole_on_every_convention() {
    for (object, wide, double) in [
        ("fmtwide_thumb.o", "CONCAT44(a1,a0),a2);", ".from = CONCAT44(a1,a0) }).to,a2,a3);"),
        ("fmtwide_armhf.o", "CONCAT44(a1,a0),a2);", "\\n\",a0,a1,a2);"),
        ("fmtwide_aarch64.o", "a0,(unsigned long)a1);", "\\n\",a0,a1,a2);"),
        ("fmtwide_x86_64.o", "a0,(unsigned long)a1);", "\\n\",a0,a1,a2);"),
    ] {
        let all = decompile_all(object);
        let call = |format: &str| all.lines().find(|line| line.contains(format)).unwrap_or_else(|| panic!("{object}: {all}"));
        assert!(call("%lld").ends_with(wide), "{object}: {all}");
        assert!(call("%f").ends_with(double), "{object}: {all}");
    }
}
