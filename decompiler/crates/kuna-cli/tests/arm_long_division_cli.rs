//! 64-bit division on an ARM core without `udiv`.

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

/// The quotient comes back in `r0:r1` and the remainder in `r2:r3`. The linked
/// image defines the helpers as Thumb functions of its own.
#[test]
fn a_long_division_helper_reads_as_the_operator() {
    for image in ["longdiv_thumb", "longdiv_thumb.o"] {
        let all = decompile_all(image);
        assert!(all.contains("return CONCAT44(a1,a0) / CONCAT44(a3,a2);"), "{image}: {all}");
        assert!(all.contains("return CONCAT44(a1,a0) % CONCAT44(a3,a2);"), "{image}: {all}");
        assert!(all.contains("return (long long)CONCAT44(a1,a0) % (long long)CONCAT44(a3,a2);"), "{image}: {all}");
    }
    // The halves are the other way round on a big-endian core.
    let all = decompile_all("longdiv_armbe.o");
    assert!(all.contains("__aeabi_uldivmod(") && !all.contains(" % CONCAT44"), "{all}");
}
