#![cfg(target_os = "linux")]

use crate::common;
use common::process;
use std::process::Command;

#[test]
fn pe32_ordinal_only_exports_are_listed_as_ordinal_n() {
    check_target("i686-w64-windows-gnu");
}

#[test]
fn pe64_ordinal_only_exports_are_listed_as_ordinal_n() {
    check_target("x86_64-w64-windows-gnu");
}

// A stripped DLL exporting `hidden_fn` by ordinal 7 only (NONAME): nothing but
// the export table names it, and nothing in the DLL calls it.
fn check_target(target: &str) {
    if process::optional_output(Command::new("clang").arg("--version")).is_none() {
        return;
    }
    let root = common::scratch_file("pe-ordinal-export", "dir");
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("sample.c");
    let def = root.join("sample.def");
    let binary = root.join("sample.dll");
    std::fs::write(&source, "int named_fn(int x) { return x + 1; }\nint hidden_fn(int x) { return x * 3; }\n").unwrap();
    std::fs::write(&def, "EXPORTS\n named_fn @1\n hidden_fn @7 NONAME\n").unwrap();
    process::required_output(
        Command::new("clang")
            .arg(format!("--target={target}"))
            .args(["-shared", "-nostdlib", "-O2", "-Wl,--entry,0", "-Wl,-s"])
            .arg(&source)
            .arg(&def)
            .arg("-o")
            .arg(&binary),
    );
    let (inventory, stderr, status) = common::run_kuna(&["functions", binary.to_str().unwrap()]);
    assert_eq!(status, 0, "{stderr}");
    assert!(inventory.lines().any(|line| line.split('\t').nth(1) == Some("Ordinal_7")), "{inventory}");
    assert!(inventory.lines().any(|line| line.split('\t').nth(1) == Some("named_fn")), "{inventory}");
    let (code, stderr, status) = common::run_kuna(&["decompile", binary.to_str().unwrap(), "Ordinal_7"]);
    assert_eq!(status, 0, "{stderr}");
    assert!(code.contains("Ordinal_7("), "{code}");
}
