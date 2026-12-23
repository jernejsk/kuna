//! `kuna match-names`: names carried over from a similar image.

use crate::common;

/// The document of an image with these functions, as `decompile-all --json` writes it.
fn document(functions: &[(&str, u64, &str)]) -> tempfile::NamedTempFile {
    let rows: Vec<_> = functions
        .iter()
        .map(|(name, address, code)| serde_json::json!({ "name": name, "address": address, "code": code }))
        .collect();
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), serde_json::json!({ "functions": rows }).to_string()).unwrap();
    file
}

const CRC: &str = "{\n  v1 = ~a0;\n  while (a2) {\n    v1 = v1 ^ *a1;\n    for (v2 = 0; v2 < 8; v2++)\n      v1 = v1 >> 1 ^ \
    -(v1 & 1) & 0xedb88320;\n    a1 = &a1[1];\n    a2--;\n  }\n  return ~v1;\n}";
const LOAD: &str = "{\n  v1 = HELPER(a0,0x1f4);\n  if (v1 == 0x55aa) {\n    CRCFN(0,a0,0x200);\n    a0->field_0x24 = 0x1234;\n    \
    printf(\"bad header %x\\n\",v1);\n    return -5;\n  }\n  return a0->field_0x18 + 0x40;\n}";
const HELPER: &str = "{\n  return *(unsigned short *)(a0 + a1);\n}";
const OTHER: &str = "{\n  dat_9000 = 3;\n}";

fn load(helper: &str, crc: &str) -> String {
    LOAD.replace("HELPER", helper).replace("CRCFN", crc)
}

fn suggest(target: &tempfile::NamedTempFile, reference: &tempfile::NamedTempFile) -> String {
    let (stdout, stderr, status) = common::run_kuna(&[
        "match-names", target.path().to_str().unwrap(), "--reference", reference.path().to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    stdout
}

#[test]
fn code_names_two_functions_and_their_calls_a_third() {
    let named = load("read_half", "crc32");
    let reference = document(&[
        ("crc32", 0x100, CRC), ("read_half", 0x200, HELPER), ("load_header", 0x300, &named), ("set_mode", 0x400, OTHER),
    ]);
    let bare = load("sub_8010", "sub_8100").replace("0x1f4", "0x1f8");
    let target = document(&[("sub_8010", 0x8010, HELPER), ("sub_8100", 0x8100, CRC), ("sub_8200", 0x8200, &bare)]);
    let out = suggest(&target, &reference);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "{out}");
    assert!(lines[0].starts_with("function 0x8010=read_half  # ") && lines[0].ends_with(" calls"), "{out}");
    assert!(lines[1].starts_with("function 0x8100=crc32  # ") && lines[1].ends_with(" code"), "{out}");
    assert!(lines[2].starts_with("function 0x8200=load_header  # ") && lines[2].ends_with(" code"), "{out}");
}

#[test]
fn unlike_code_and_twins_are_not_named() {
    let reference = document(&[("crc32", 0x100, CRC), ("crc32_copy", 0x200, CRC), ("set_mode", 0x400, OTHER)]);
    let target = document(&[("sub_8100", 0x8100, CRC), ("sub_8300", 0x8300, "{\n  dat_9000 = dat_9004 * 7;\n}")]);
    assert_eq!(suggest(&target, &reference), "");
}
