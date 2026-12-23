//! What a `printf` format says about the stack slot past its arguments.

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

#[test]
fn a_register_saved_to_align_the_stack_is_not_a_printf_argument() {
    let all = decompile_all("printfpad_thumb.o");
    assert!(all.contains("kind(void *a0)\n") && all.contains("merge(void *a0)\n"), "{all}");
    assert!(all.contains("printf(\"open\\n\");"), "{all}");
    // An argument the format does consume stays, on the stack too.
    assert!(all.contains("printf(\"%d %d %d %d %d\\n\",a0,a1,a2,a3,a0 + a1);"), "{all}");
}
