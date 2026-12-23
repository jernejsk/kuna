//! A register that a leaf leaves alone keeps its value into the cases of a switch.

use crate::common;

fn decompile(bytes: &[u8], options: &[&str]) -> String {
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), bytes).unwrap();
    let specs = common::repo_root().join("specs");
    let mut args = vec!["decompile-all", image.path().to_str().unwrap(), "--sleighpath", specs.to_str().unwrap()];
    args.extend(options);
    let (stdout, stderr, status) = common::run_kuna(&args);
    assert_eq!(status, 0, "{stderr}");
    stdout
}

fn body(output: &str, entry: u32) -> &str {
    let start = output.find(&format!(" @ {entry:#x}")).unwrap_or_else(|| panic!("{entry:#x}: {output}"));
    output[start..].split("\n}\n").next().unwrap()
}

#[test]
fn a_value_read_in_the_cases() {
    // __attribute__((naked)) int leaf(int x){__asm__("mov r0,#28\n bx lr");}
    // __attribute__((naked)) int f(signed char*p,int s){__asm__("push {r4,lr}\n ldrsb r3,[r0]\n and r4,r1,#3\n bl leaf\n cmp r4,#3\n ldrls pc,[pc,r4,lsl #2]\n b 5f\n .word 1f,2f,3f,4f\n 1: add r0,r3,r0\n pop {r4,pc}\n 2: mul r0,r3,r3\n pop {r4,pc}\n 3: eor r0,r3,#77\n pop {r4,pc}\n 4: rsb r0,r3,#9\n pop {r4,pc}\n 5: mov r0,#0\n pop {r4,pc}");}
    let bytes = [
        0x1c, 0x00, 0xa0, 0xe3, 0x1e, 0xff, 0x2f, 0xe1, 0x10, 0x40, 0x2d, 0xe9, 0xd0, 0x30, 0xd0, 0xe1, 0x03,
        0x40, 0x01, 0xe2, 0xf9, 0xff, 0xff, 0xeb, 0x03, 0x00, 0x54, 0xe3, 0x04, 0xf1, 0x9f, 0x97, 0x0b, 0x00,
        0x00, 0xea, 0x34, 0x00, 0x01, 0x00, 0x3c, 0x00, 0x01, 0x00, 0x44, 0x00, 0x01, 0x00, 0x4c, 0x00, 0x01,
        0x00, 0x00, 0x00, 0x83, 0xe0, 0x10, 0x80, 0xbd, 0xe8, 0x93, 0x03, 0x00, 0xe0, 0x10, 0x80, 0xbd, 0xe8,
        0x4d, 0x00, 0x23, 0xe2, 0x10, 0x80, 0xbd, 0xe8, 0x09, 0x00, 0x63, 0xe2, 0x10, 0x80, 0xbd, 0xe8, 0x00,
        0x00, 0xa0, 0xe3, 0x10, 0x80, 0xbd, 0xe8,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "ARM:LE:32:v7:default", "--base", "0x10000", "--isa", "arm", "--entry",
        "0x10000", "--entry", "0x10008",
    ]);
    let code = body(&output, 0x10008);
    assert!(code.contains("switch"), "{code}");
    assert!(code.contains("*a0"), "{code}");
    assert!(!code.contains("register 0x"), "{code}");
    assert!(!code.contains("// r3
  unsigned int v2; // r3"), "{code}");
}
