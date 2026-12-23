//! `poolconst`: a literal pool word of a raw ARM32 image is its value, unless the
//! image shows that code writes it.

use serde_json::Value;

use crate::common;

fn functions(words: &[u32], entries: &[&str], isa: &str, option: &str) -> Vec<Value> {
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let specs = common::repo_root().join("specs");
    let mut args = vec![
        "decompile-all", image.path().to_str().unwrap(), "--json", "--raw-image", "--target", "ARM:LE:32:v7:default",
        "--base", "0x20000", "--isa", isa, "--option", "poolconst", option, "--sleighpath", specs.to_str().unwrap(),
    ];
    args.extend(entries.iter().flat_map(|entry| ["--entry", *entry]));
    let (stdout, stderr, status) = common::run_kuna(&args);
    assert_eq!(status, 0, "{stderr}");
    let mut output: Value = serde_json::from_str(&stdout).unwrap();
    std::mem::take(output["functions"].as_array_mut().unwrap())
}

fn code(rows: &[Value], address: u64) -> &str {
    rows.iter().find(|row| row["address"].as_u64() == Some(address)).and_then(|row| row["code"].as_str()).unwrap()
}

#[test]
fn a_register_address_in_a_pool_is_used_and_a_variable_beside_the_code_stays() {
    // f: ldr r3,[pc,#8]; str r0,[r3]; bx lr; (pad); .word 0x40021058
    // g: ldr r0,var; add r0,r0,#1; str r0,var; bx lr; var: .word 5
    let words = [
        0xe59f3008, 0xe5830000, 0xe12fff1e, 0xe1a00000, 0x40021058, 0xe59f0008, 0xe2800001, 0xe58f0000, 0xe12fff1e,
        5,
    ];
    let on = functions(&words, &["0x20000", "0x20014"], "arm", "on");
    assert!(code(&on, 0x20000).contains("dat_40021058 = a0;"), "{on:?}");
    assert!(code(&on, 0x20014).contains("dat_20024"), "{on:?}");
    let off = functions(&words, &["0x20000", "0x20014"], "arm", "off");
    assert!(code(&off, 0x20000).contains("dat_20010"), "{off:?}");
}

#[test]
fn a_thumb_load_folds_and_a_pointed_string_prints() {
    // ldr r0,[pc,#4]; b.w 0x2000c; nop; .word 0x20010; 0x2000c: bx lr; nop; "no carrier\n"
    let mut words = vec![0xf0004801, 0xbf00b803, 0x00020010, 0xbf004770];
    words.extend(b"no carrier\n\0".chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())));
    let on = functions(&words, &["0x20000"], "thumb", "on");
    assert!(code(&on, 0x20000).contains("\"no carrier\\n\""), "{on:?}");
}

#[test]
fn a_string_behind_a_pool_starts_where_the_code_points() {
    // ldr r0,[pc,#4]; b.w 0x2000c; nop; .word 0x20014; 0x2000c: bx lr; nop; .word 0x40020000; "no carrier\n"
    let mut words = vec![0xf0004801, 0xbf00b803, 0x00020014, 0xbf004770, 0x40020000];
    words.extend(b"no carrier\n\0".chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())));
    let on = functions(&words, &["0x20000"], "thumb", "on");
    assert!(code(&on, 0x20000).contains("\"no carrier\\n\""), "{on:?}");
}
