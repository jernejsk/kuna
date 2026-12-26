//! Synopsys ARCompact (ARC600, ARC700): an `EM_ARC_COMPACT` object selects its language, its
//! relocations are applied, zero-overhead loops are counted loops, and the register save
//! helpers of a stripped image are part of the functions that call them.

use crate::common::{repo_root, run_kuna};

fn decompile(name: &str, options: &[&str]) -> String {
    let path = repo_root().join("decompiler/crates/kuna-cli/tests/fixtures/arcompact").join(name);
    let mut args = vec!["decompile-all", path.to_str().unwrap()];
    args.extend(options);
    let (stdout, stderr, code) = run_kuna(&args);
    assert_eq!(code, 0, "{stderr}");
    assert!(!stderr.contains("relocation(s) skipped"), "{stderr}");
    stdout
}

fn function<'a>(output: &'a str, name: &str) -> &'a str {
    let start = output.find(&format!("// Function: {name} @")).unwrap_or_else(|| panic!("{name}: {output}"));
    output[start..].split("\n}\n").next().unwrap()
}

#[test]
fn objects_of_both_byte_orders_resolve_their_calls_and_data() {
    for name in ["demo.o", "demo_be.o"] {
        let output = decompile(name, &[]);
        let divmod = function(&output, "divmod");
        assert!(divmod.contains("__divsi3(a0,a1)"), "{name}: {divmod}");
        assert!(divmod.contains("return __modsi3(a0,a1) + v1;"), "{name}: {divmod}");
        assert!(function(&output, "look").contains("(a0 + 0x40"), "{name}: {output}");
    }
}

#[test]
fn zero_overhead_loops_are_counted_loops() {
    for name in ["demo.o", "demo_be.o"] {
        let output = decompile(name, &[]);
        let sum = function(&output, "sum");
        for line in ["do {", "v1 += *v3;", "} while (v2);"] {
            assert!(sum.contains(line), "{name}: {line}: {sum}");
        }
        assert!(!sum.contains("LP_"), "{name}: the loop registers are no part of it: {sum}");
        // The other path enters the instruction at the loop's end by a branch, which counts nothing.
        let skip = function(&output, "skip");
        assert!(skip.contains("for (v2 = 5; v2; v2--) {"), "{name}: {skip}");
        assert!(!skip.contains("goto"), "{name}: {skip}");
    }
}

#[test]
fn the_second_of_two_switches_keeps_all_its_cases() {
    let output = decompile("demo.o", &[]);
    let second = function(&output, "two").rsplit("switch(").next().unwrap();
    for case in [0, 1, 2, 4, 6, 7] {
        assert!(second.contains(&format!("case {case}:")), "{case}: {second}");
    }
}

#[test]
fn a_byte_beside_a_call_is_written_in_the_sign_the_function_returns() {
    let output = decompile("demo.o", &[]);
    assert!(function(&output, "bit7").contains("unsigned char bit7("), "{output}");
    let flag = function(&output, "flag");
    assert!(flag.contains("bit7(a0 & 0xffff) != 0x80"), "{flag}");
}

#[test]
fn register_save_helpers_of_a_stripped_image_are_inlined() {
    let output = decompile("millicode.bin", &[
        "--raw-image", "--target", "ARCompact:LE:32:default:default", "--base", "0x1000", "--entry", "0x1000",
    ]);
    let main = function(&output, "sub_1000");
    assert!(main.contains("int sub_1000(int a0,int a1,int a2)"), "{main}");
    assert!(main.contains("v1 = sub_1040(a0,a1);"), "{main}");
    assert!(main.contains("return sub_1040(a1,a2) + v1 + a2 + a0;"), "{main}");
}

#[test]
fn small_data_of_an_object_is_reached_from_its_own_base() {
    let output = decompile("smalldata.o", &[]);
    let bump = function(&output, "bump");
    for line in ["counter = a0 + counter;", "state = 3;", "flag ^= 1;"] {
        assert!(bump.contains(line), "{line}: {bump}");
    }
    assert!(!output.contains("gp"), "{output}");
    assert!(function(&output, "take").contains("return counter + dat_"), "{output}");
}

#[test]
fn the_startup_code_states_where_small_data_lies() {
    let output = decompile("smalldata.bin", &[
        "--raw-image", "--target", "ARCompact:LE:32:default:default", "--base", "0x1000", "--entry", "0x1000",
    ]);
    let bump = function(&output, "sub_1014");
    assert!(bump.contains("dat_108c"), "{bump}");
    assert!(bump.contains("dat_107e"), "{bump}");
}

#[test]
fn a_big_endian_result_with_a_sign_for_its_high_word_keeps_the_low_one() {
    let output = decompile("demo_be.o", &[]);
    let wide = function(&output, "wide");
    assert!(wide.contains("long long wide(int a0,int a1)"), "{wide}");
    assert!(wide.contains("a0 * 5 + a1") || wide.contains("a1 + a0 * 5"), "{wide}");
    let low = function(&output, "low");
    assert!(low.contains("wide(a0,1) + 1"), "{low}");
    let lone = function(&output, "lone");
    assert!(lone.contains("long long lone(int a0,int a1)"), "{lone}");
    assert!(lone.contains("return a0 * 3 - a1;"), "{lone}");
}

#[test]
fn a_listing_that_begins_with_no_instruction_goes_on_at_an_aligned_one() {
    // 0x2522 0x8beb is no ARC700 instruction; `ld_s r15,[r3,0x2c]` and three nop_s follow the
    // first halfword.
    let mut image = tempfile::NamedTempFile::new().unwrap();
    std::io::Write::write_all(&mut image, &[0x22, 0x25, 0xeb, 0x8b, 0xe0, 0x78, 0xe0, 0x78, 0xe0, 0x78]).unwrap();
    let (stdout, stderr, code) = run_kuna(&[
        "disassemble", image.path().to_str().unwrap(), "0x0-0xa", "--raw-image", "--target",
        "ARCompact:LE:32:default:default", "--base", "0x0", "--as", "code",
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(!stdout.contains("0x3 "), "{stdout}");
    assert_eq!(stdout.matches("nop_s").count(), 3, "{stdout}");
}

#[test]
fn a_check_on_a_shifted_index_ends_the_table() {
    let output = decompile("stride.bin", &[
        "--raw-image", "--target", "ARCompact:LE:32:default:default", "--base", "0x1000", "--entry", "0x1000",
    ]);
    assert!(output.contains("return 99;"), "{output}");
    assert!(!output.contains("0x77"), "{output}");
}

#[test]
fn a_table_of_byte_offsets_has_as_many_rows_as_its_mask_allows() {
    let output = decompile("switches.o", &[]);
    let rows = function(&output, "rows");
    assert!(rows.contains("case 6:"), "{rows}");
    assert!(!rows.contains("halt_baddata"), "{rows}");
}

#[test]
fn a_value_set_between_two_compares_reaches_every_case() {
    let output = decompile("switches.o", &[]);
    let chain = function(&output, "chain");
    assert!(chain.contains("a0 = 0x1f;"), "{chain}");
    assert!(chain.contains("return a0 << (v1 & 0x1f);"), "{chain}");
}

#[test]
fn a_first_state_that_is_a_constant_does_not_hide_the_table() {
    let output = decompile("states.o", &[]);
    for line in ["v1 ^= 5;", "v1 += 9;", "v1 >>= 2;", "return v1 - a1;"] {
        assert!(output.contains(line), "{line}: {output}");
    }
}

#[test]
fn a_loop_that_ends_on_the_first_compare_of_a_switch_is_kept() {
    let output = decompile("switches700.o", &[]);
    let nested = function(&output, "nested");
    assert!(nested.contains("for (v3 = 8; v3; v3--) {"), "{nested}");
}

#[test]
fn an_argument_returned_as_it_came_has_both_words() {
    for name in ["switches.o", "switches700.o"] {
        let output = decompile(name, &[]);
        let half = function(&output, "half");
        assert!(half.contains("unsigned long long half("), "{name}: {half}");
        assert!(half.contains("return CONCAT44(a1,a0);"), "{name}: {half}");
    }
}

fn overlay(command: &str, options: &[&str]) -> (String, String) {
    let path = repo_root().join("decompiler/crates/kuna-cli/tests/fixtures/arcompact/overlay.bin");
    let mut args = vec![command, path.to_str().unwrap(), "--raw-image", "--target", "ARCompact:LE:32:default:default"];
    args.extend(options);
    let (stdout, stderr, code) = run_kuna(&args);
    assert_eq!(code, 0, "{stderr}");
    (stdout, stderr)
}

#[test]
fn an_overlay_without_an_entry_lists_the_functions_only_pointers_reach() {
    let (stdout, _) = overlay("functions", &["--json", "--base", "0x10000"]);
    let listed: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let starts: Vec<u64> = listed["functions"].as_array().unwrap().iter().map(|f| f["address"].as_u64().unwrap()).collect();
    // The entry lies behind the zeros; the cases, the table, the string and the pointers are no functions.
    assert_eq!(starts, [0x10008, 0x10010, 0x1003c, 0x10050, 0x1008c], "{stdout}");
}

#[test]
fn code_behind_a_conditional_return_belongs_to_the_function() {
    let (stdout, _) = overlay("functions", &["--json", "--base", "0x10000", "--entry", "0x1003c"]);
    let listed: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let early = listed["functions"].as_array().unwrap().iter().find(|f| f["address"] == 0x1003c).unwrap();
    assert_eq!(early["size"], 0x14, "{early}");
}

#[test]
fn a_pool_of_words_behind_a_function_is_not_the_next_one() {
    let path = repo_root().join("decompiler/crates/kuna-cli/tests/fixtures/arcompact/pools.bin");
    let (stdout, stderr, code) = run_kuna(&[
        "functions", path.to_str().unwrap(), "--json", "--raw-image", "--target", "ARCompact:LE:32:default:default",
        "--base", "0x30000",
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stderr.contains("0x30010, behind the zeros at the base 0x30000, is the entry"), "{stderr}");
    let listed: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let starts: Vec<u64> = listed["functions"].as_array().unwrap().iter().map(|f| f["address"].as_u64().unwrap()).collect();
    assert_eq!(starts, [0x30010, 0x30014, 0x30044, 0x30050, 0x30068, 0x3007c, 0x300ac], "{stdout}");
}

#[test]
fn a_base_of_decimal_digits_is_noted_as_hexadecimal() {
    let (_, stderr) = overlay("functions", &["--json", "--base", "65536"]);
    assert!(stderr.contains("--base 65536 is read as hexadecimal, 0x65536; decimal 65536 is 0x10000"), "{stderr}");
    let (_, stderr) = overlay("functions", &["--json", "--base", "0x10000"]);
    assert!(!stderr.contains("hexadecimal"), "{stderr}");
}
