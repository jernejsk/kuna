//! The mode an ARM shared object states for its loader entries.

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

/// The text printed for the function at `addr`.
fn body<'a>(all: &'a str, addr: &str) -> &'a str {
    let start = all.find(&format!(" @ {addr}\n")).unwrap_or_else(|| panic!("no {addr} in\n{all}"));
    let rest = &all[start..];
    rest[..].find("// Function:").map_or(rest, |end| &rest[..end])
}

/// `.init_array` and `.fini_array` name Thumb functions by odd pointers, and
/// their calls carry Thumb to a callee nothing else names, whatever a `blx` into
/// the A32 PLT below it writes. `.fini` is A32 after all of them.
#[test]
fn loader_entries_decode_in_the_mode_their_pointer_states() {
    let all = decompile_all("arminitmode_armle.so");
    assert!(!all.contains("halt_"), "{all}");
    assert!(body(&all, "0x1f4").contains("a0 + 5"), "{all}");
    for name in ["_INIT_0", "_FINI_0", "_fini"] {
        assert!(all.contains(&format!("// Function: {name} @")), "{all}");
    }
}
