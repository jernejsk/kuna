//! Objects and firmware of embedded toolchains: RISC-V with vendor instructions, Xtensa,
//! NDS32, OpenRISC, ARMv8-M, and stripped ARM programs that mix A32 and Thumb. The fixtures are under
//! `fixtures/{riscv_objects,xtensa,nds32,openrisc,arm_modes,dispatch_default,result_pairs}`.

use crate::common::{repo_root, run_kuna, scratch_file};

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

/// The mnemonics and operands from the label `probe` on, without the spaces.
fn probe(name: &str, options: &[&str]) -> Vec<String> {
    let path = fixture(name);
    let (stdout, stderr, code) = run_kuna(&[&["disassemble", &path, "probe"], options].concat());
    assert_eq!(code, 0, "{name}: {stderr}");
    let rows = stdout.lines().filter(|line| line.starts_with("0x"));
    rows.map(|line| spelled(&line.split_whitespace().skip(2).collect::<Vec<_>>().join(" "))).collect()
}

/// One spelling of an instruction for both disassemblers: decimal numbers and no spaces
/// behind the operands' commas.
fn spelled(text: &str) -> String {
    let mut out = String::new();
    for (i, part) in text.replace(", ", ",").split("0x").enumerate() {
        let digits = if i == 0 { 0 } else { part.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(part.len()) };
        if i > 0 {
            out += &i64::from_str_radix(&part[..digits], 16).unwrap().to_string();
        }
        out += &part[digits..];
    }
    out
}

fn source(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(fixture(name)).unwrap();
    let forms = text.lines().map(str::trim).filter(|line| ["th.", "l.", "lf."].iter().any(|p| line.starts_with(p)));
    forms.map(spelled).collect()
}

/// The assembler leaves every branch, call and label difference of a RISC-V object to the
/// linker. The calls are `auipc`+`jalr`, and take the declarations of their callees.
#[test]
fn a_riscv_object_resolves_its_calls_data_and_jump_table() {
    for name in ["calls64.o", "calls64_pic.o", "calls32.o"] {
        let output = decompile(&format!("riscv_objects/{name}"));
        assert!(function(&output, "parse").contains("return atoi(a0) + 1;"), "{name}: {output}");
        assert!(function(&output, "bits").contains("a0 * a1)"), "{name}: {output}");
        assert!(function(&output, "pick").contains("state = a0;"), "{name}: {output}");
        let choose = function(&output, "choose");
        for line in ["switch(a0) {", "case 5:", "return state + 0x12;", "return 0x68;", "default:"] {
            assert!(choose.contains(line), "{name}: {line}: {choose}");
        }
        let check = function(&output, "check");
        assert!(check.contains("abort(); // no-return") && check.contains("a0 + 3;"), "{name}: {check}");
    }
}

/// Every form of T-Head's instructions decodes as GNU as spells it, and only for an image
/// that says it has them.
#[test]
fn thead_instructions_decode_as_the_assembler_spells_them() {
    for (bits, object, listing) in
        [(64, "riscv_objects/thead64.o", "riscv_objects/thead64.s"), (32, "riscv_objects/thead32.o", "riscv_objects/thead32.s")]
    {
        let wanted = source(listing);
        assert!(wanted.len() > 200, "{}", wanted.len());
        let got = probe(object, &[]);
        for (wanted, got) in wanted.iter().zip(&got) {
            assert_eq!(wanted, got);
        }
        assert_eq!(wanted.len(), got.len());
        let plain = probe(object, &["--target", &format!("RISCV:LE:{bits}:default:gcc")]);
        assert!(!plain.iter().any(|row| row.starts_with("th.")), "{plain:?}");
    }
}

/// `bbs a0,5` tests one bit, and `bfos` of bit 0 extends that bit. The second word is in
/// the space of draft scalar crypto instructions.
#[test]
fn andestar_bit_tests_and_gp_loads() {
    let words: [u32; 2] = [1 << 30 | 5 << 20 | 10 << 15 | 7 << 12 | 4 << 8 | 0x5b, 0x8082_4501];
    let more: [u32; 4] = [0x8082_4505, 10 << 15 | 3 << 12 | 10 << 7 | 0x5b, 0x0000_8067, 0x07c0_252b];
    let code: Vec<u8> = words.iter().chain(&more).chain(&[0x0000_8067]).flat_map(|w| w.to_le_bytes()).collect();
    let path = scratch_file("andes", "bin");
    std::fs::write(&path, code).unwrap();
    let print = |at: &str| {
        let (stdout, stderr, code) = run_kuna(&[
            "decompile", path.to_str().unwrap(), at, "--raw-image", "--base", "0x1000", "--target", "RISCV:LE:32:AndeStar_v5:gcc",
        ]);
        assert_eq!(code, 0, "{stderr}");
        stdout
    };
    let bit = print("0x1000");
    let field = print("0x100c");
    let load = print("0x1014");
    let _ = std::fs::remove_file(&path);
    assert!(bit.contains("a0 >> 5 & 1") || bit.contains("a0 & 0x20"), "{bit}");
    assert!(field.contains("-(a0 & 1)") || field.contains("<< 0x1f) >> 0x1f"), "{field}");
    assert!(load.contains("gp + 0x7c") && !load.contains("halt_"), "{load}");
}

#[test]
fn an_xtensa_object_resolves_its_literals_calls_and_jump_table() {
    let output = decompile("xtensa/demo.o");
    assert!(function(&output, "loc").contains("return a0 * 3 + g;"), "{output}");
    assert!(function(&output, "h").contains("return loc(a0) + 1;"), "{output}");
    assert!(function(&output, "f").contains("= ext("), "{output}");
    let switch = function(&output, "sw");
    for line in ["case 5:", "ext(1,2)", "return 9;", "return g;"] {
        assert!(switch.contains(line), "{line}: {switch}");
    }
}

/// The instructions of NDS32 are big-endian and the data of this image is not.
#[test]
fn an_nds32_image_reads_its_data_in_its_own_byte_order() {
    let output = decompile("nds32/ops.elf");
    let pick = function(&output, "pick");
    for line in ["case 0:", "return 0xb;", "case 3:", "return 0x2c;"] {
        assert!(pick.contains(line), "{line}: {pick}");
    }
    let high = function(&output, "high");
    assert!(high.contains("(long long)a0 * a1") && high.contains(">> 0x20"), "{high}");
    assert!(function(&output, "sum").contains("CONCAT44(a1,a0) + CONCAT44(a3,a2)"), "{output}");
    let area = function(&output, "area");
    assert!(area.contains(" * ") && area.contains(" / ") && !area.contains("fmtsr"), "{area}");
}

#[test]
fn nds32_instructions_decode_as_the_assembler_spells_them() {
    let text = std::fs::read_to_string(fixture("nds32/ops.s")).unwrap();
    let mut wanted: Vec<&str> = text.split("\nprobe:\n").nth(1).unwrap().lines().filter_map(|l| l.split_whitespace().next()).collect();
    wanted.pop();
    let got = probe("nds32/ops.elf", &[]);
    let got: Vec<&str> = got.iter().map(|row| row.split(' ').next().unwrap()).collect();
    assert_eq!(wanted, got);
}

#[test]
fn an_openrisc_object_resolves_its_calls_and_data() {
    let output = decompile("openrisc/demo.o");
    let walk = function(&output, "walk");
    assert!(walk.contains("ext(v1,a0)") && walk.contains("state = v3;"), "{walk}");
    let choose = function(&output, "choose");
    for line in ["return state;", "return 9;", "return 5;", "return 0xffffffff;"] {
        assert!(choose.contains(line), "{line}: {choose}");
    }
    // The carry is a literal that a branch chooses, and the pair is r11:r12, high word first.
    let total = function(&output, "total");
    assert!(total.contains("return CONCAT44(") && total.contains(",a2 + a1);"), "{total}");
    assert!(function(&output, "ratio").contains("return a0 / a1;"), "{output}");
    assert!(function(&output, "status").contains("return SR & 6;"), "{output}");
}

#[test]
fn openrisc_instructions_decode_as_the_assembler_spells_them() {
    let got = probe("openrisc/ops.o", &[]);
    let plain = |row: &String| {
        let named = |name: &str, number: &str, text: &str| {
            let parts = text.split_inclusive(|c: char| !c.is_ascii_alphanumeric());
            parts.map(|p| p.strip_prefix(name).filter(|r| !r.starts_with(|c: char| c.is_ascii_alphanumeric())).map_or(p.to_string(), |r| format!("{number}{r}"))).collect::<String>()
        };
        named("lr", "r9", &named("fp", "r2", &named("sp", "r1", row)))
    };
    let got: Vec<String> = got.iter().map(plain).collect();
    assert_eq!(source("openrisc/ops.s"), got);
}

#[test]
fn an_armv8m_object_decodes_the_stack_limit_registers() {
    let output = decompile("arm_modes/v8m.o");
    let swap = function(&output, "swap");
    assert!(swap.contains("getProcessStackPointerLimit()") && swap.contains("setProcStackPointerLimit(a0)"), "{swap}");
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

const PAIRS: [&str; 3] = ["result_pairs/pairs_or1k.o", "result_pairs/pairs_ppc.o", "result_pairs/pairs_arceb.o"];

/// The low word of a big-endian 64-bit result is in the second register. A caller that takes
/// that one alone dropped the result and read a variable that nothing sets.
#[test]
fn a_caller_that_takes_the_low_word_reads_the_result() {
    for name in PAIRS {
        let output = decompile(name);
        assert!(function(&output, "low").contains("return wide("), "{name}: {output}");
        assert!(function(&output, "low_masked").contains("ext(a0 / 10 & wide(0,a0,3))"), "{name}: {output}");
        assert!(function(&output, "low_extern").contains("return ext64() + 1;"), "{name}: {output}");
    }
}

/// `narrow` and `high` return 32 bits, whatever a call left in the second register.
#[test]
fn a_leftover_in_the_second_register_is_no_low_word() {
    for name in PAIRS {
        let output = decompile(name);
        assert!(function(&output, "scale").contains("3) * 0xc;"), "{name}: {output}");
        assert!(function(&output, "high").contains("\nint high("), "{name}: {output}");
        assert!(!function(&output, "high").contains("CONCAT44"), "{name}: {output}");
    }
}

#[test]
fn the_sign_beside_a_loaded_byte_makes_a_wide_result() {
    for name in PAIRS {
        let output = decompile(name);
        assert!(function(&output, "sign_of_byte").contains("long long sign_of_byte("), "{name}: {output}");
        assert!(function(&output, "sign_of_byte").contains("[0xd];"), "{name}: {output}");
    }
}

/// A big-endian register holds a `char` parameter in its last byte.
#[test]
fn a_byte_argument_left_in_its_big_endian_register_is_passed() {
    for name in PAIRS {
        let output = decompile(name);
        let body = function(&output, "hand_on");
        assert!(body.contains("byte_sum(a2,a1)") || body.contains("byte_sum(a2,(unsigned char)a1)"), "{name}: {output}");
    }
}

/// A callee that only returns its first argument reads it, though no instruction does.
#[test]
fn an_argument_that_the_callee_hands_back_is_passed() {
    let output = decompile("result_pairs/kept_rv32.o");
    let body = function(&output, "run");
    assert!(body.contains("^= id(v1,"), "{output}");
    assert!(!body.contains("id(0,"), "{output}");
}
