//! Stripped ARM programs that mix A32 and Thumb, and a jump table that upstream models
//! without a switch variable. The fixtures are under `fixtures/{arm_modes,dispatch_default}`.

use crate::common::{repo_root, run_kuna};

fn fixture(name: &str) -> String {
    repo_root().join("decompiler/crates/kuna-cli/tests/fixtures").join(name).to_str().unwrap().to_owned()
}

fn decompile(name: &str) -> String {
    let (stdout, stderr, code) = run_kuna(&["decompile-all", &fixture(name)]);
    assert_eq!(code, 0, "{name}: {stderr}");
    assert!(!stderr.contains("relocation(s) skipped"), "{name}: {stderr}");
    assert!(!stdout.contains("halt_"), "{name}: {stdout}");
    stdout
}

fn function<'a>(output: &'a str, name: &str) -> &'a str {
    let start = output.find(&format!("// Function: {name} @")).unwrap_or_else(|| panic!("{name}: {output}"));
    output[start..].split("\n}\n").next().unwrap()
}

/// The C runtime is Thumb in all four. The A32 program behind it is not, the Thumb one in
/// front of its first stated pointer is, and `_start` names `main` in each.
#[test]
fn a_stripped_arm_program_keeps_the_modes_of_its_code() {
    for name in ["arm_pie", "arm_no-pie", "thumb_pie", "thumb_no-pie"] {
        let output = decompile(&format!("arm_modes/{name}"));
        let main = function(&output, "main");
        assert!(main.contains("strcmp("), "{name}: {main}");
        for operator in ["add", "sub", "mul", "or", "xor", "shl"] {
            assert!(output.contains(&format!("\"{operator} %d\\n\"")), "{name}: {operator}: {output}");
        }
    }
}

/// A table that only one of two paths into the jump looks a kind up for. Matching it again
/// in every round without a result kept the function from ending.
#[test]
fn a_jump_table_without_a_switch_variable_ends() {
    let (stdout, stderr, code) = run_kuna(&["decompile", &fixture("dispatch_default/kinds.o"), "run", "--max-fn-seconds", "20"]);
    assert_eq!(code, 0, "{stderr}");
    for line in ["switch(", "*= 7;", "out(2);", ">>= 1;", "default:"] {
        assert!(stdout.contains(line), "{line}: {stdout}");
    }
}
