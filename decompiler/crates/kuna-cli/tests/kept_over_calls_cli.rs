//! Registers that callees leave alone, read by a square and by the second push for two calls.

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
fn a_square_reads_its_register() {
    // __attribute__((naked)) int leaf(int x){__asm__("muls r0,r0\n adds r0,#12\n bx lr");}
    // __attribute__((naked)) int f(int a,int b){__asm__("push {r4,lr}\n adds r3,r1,#5\n bl leaf\n muls r3,r3\n adds r0,r0,r3\n pop {r4,pc}");}
    let bytes = [
        0x40, 0x43, 0x0c, 0x30, 0x70, 0x47, 0x00, 0xbf, 0x10, 0xb5, 0x4b, 0x1d, 0xff, 0xf7, 0xf8, 0xff, 0x5b,
        0x43, 0xc0, 0x18, 0x10, 0xbd, 0x00, 0xbf,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "ARM:LE:32:v7:default", "--base", "0x10000", "--isa", "thumb",
        "--entry", "0x10000", "--entry", "0x10008",
    ]);
    let code = body(&output, 0x10008);
    assert!(code.contains("(a1 + 5) * (a1 + 5)"), "{code}");
}

#[test]
fn a_register_pushed_for_each_of_three_calls() {
    // __attribute__((naked)) int leaf(char*p,int x){__asm__("mov 4(%esp),%eax\n mov 8(%esp),%edx\n add (%eax),%edx\n mov %edx,%eax\n mov %eax,%edx\n ret");}
    // __attribute__((naked)) int f(char*p){__asm__("mov 4(%esp),%ecx\n push $1\n push %ecx\n call leaf\n add $8,%esp\n push %eax\n push %ecx\n call leaf\n add $8,%esp\n push %eax\n push %ecx\n call leaf\n add $8,%esp\n ret");}
    let bytes = [
        0x8b, 0x44, 0x24, 0x04, 0x8b, 0x54, 0x24, 0x08, 0x03, 0x10, 0x89, 0xd0, 0x89, 0xc2, 0xc3, 0x0f, 0x0b,
        0x2e, 0x8d, 0xb4, 0x26, 0x00, 0x00, 0x00, 0x00, 0x8d, 0xb4, 0x26, 0x00, 0x00, 0x00, 0x00, 0x8b, 0x4c,
        0x24, 0x04, 0x6a, 0x01, 0x51, 0xe8, 0xd4, 0xff, 0xff, 0xff, 0x83, 0xc4, 0x08, 0x50, 0x51, 0xe8, 0xca,
        0xff, 0xff, 0xff, 0x83, 0xc4, 0x08, 0x50, 0x51, 0xe8, 0xc0, 0xff, 0xff, 0xff, 0x83, 0xc4, 0x08, 0xc3,
        0x0f, 0x0b,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:32:default:gcc", "--base", "0x10000", "--entry", "0x10000",
        "--entry", "0x10020",
    ]);
    let code = body(&output, 0x10020);
    assert!(code.contains("  v1 = a0;"), "{code}");
    assert!(code.contains("sub_10000(v1,sub_10000(v1,v2));"), "{code}");
}
