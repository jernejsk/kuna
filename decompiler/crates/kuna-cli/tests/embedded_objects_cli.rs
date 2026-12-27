//! A jump table that upstream models without a switch variable. The fixture is
//! `fixtures/dispatch_default`.

use crate::common::{repo_root, run_kuna};

fn fixture(name: &str) -> String {
    repo_root().join("decompiler/crates/kuna-cli/tests/fixtures").join(name).to_str().unwrap().to_owned()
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
