//! A second return register that a path only frees the stack with, or uses as scratch, is no result.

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
fn a_pop_that_frees_the_stack_after_other_uses() {
    // unsigned ext2(unsigned,unsigned);
    // __attribute__((naked)) int f(int x){__asm__("push %rcx\n mov %edi,%eax\n mov $25,%ecx\n xor %edx,%edx\n div %ecx\n mov %edx,%esi\n call ext2\n mov $2,%al\n pop %rdx\n ret");}
    let bytes = [
        0x51, 0x89, 0xf8, 0xb9, 0x19, 0x00, 0x00, 0x00, 0x31, 0xd2, 0xf7, 0xf1, 0x89, 0xd6, 0xe8, 0xed, 0x1f,
        0x00, 0x00, 0xb0, 0x02, 0x5a, 0xc3, 0x0f, 0x0b,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
        "--assert", "prototype 0x12000 unsigned int ext2(unsigned int x,unsigned int y)",
    ]);
    let code = body(&output, 0x10000);
    assert!(!code.contains("undefined16"), "{code}");
    assert!(!code.contains("_1_7_"), "{code}");
}

#[test]
fn a_divisor_in_the_low_byte_is_scratch() {
    // unsigned long f(unsigned long x,int*p,signed char c){ return (long)((unsigned short)x==(unsigned short)c?256u:(unsigned)p[0])/7 - __builtin_bswap32((unsigned char)c/10); }
    let bytes = [
        0x48, 0x89, 0xf8, 0x89, 0xd1, 0x66, 0x0f, 0xbe, 0xd2, 0xbf, 0x24, 0x00, 0x00, 0x00, 0x66, 0x39, 0xc2,
        0x74, 0x0f, 0x8b, 0x06, 0xbe, 0x07, 0x00, 0x00, 0x00, 0x48, 0x99, 0x48, 0xf7, 0xfe, 0x48, 0x89, 0xc7,
        0xb2, 0x0a, 0x0f, 0xb6, 0xc1, 0xf6, 0xf2, 0x0f, 0xb6, 0xc8, 0x48, 0x89, 0xf8, 0x0f, 0xc9, 0x89, 0xc9,
        0x48, 0x29, 0xc8, 0xc3,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:64:default:gcc", "--base", "0x10000", "--entry", "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(!code.contains("undefined16"), "{code}");
    assert!(!code.contains("_1_7_"), "{code}");
    assert!(!code.contains("_9_7_"), "{code}");
}

#[test]
fn pops_behind_a_call_free_its_arguments() {
    // unsigned ext2(unsigned,unsigned);
    // __attribute__((naked)) int f(int a,int b){__asm__("mov 8(%esp),%eax\n cmp $62,%al\n ja 1f\n movsbl 4(%esp),%edx\n push %edx\n push %eax\n call ext2\n pop %edx\n pop %ecx\n or $1,%eax\n ret\n 1: mov 4(%esp),%eax\n sar $30,%eax\n or $1,%eax\n ret");}
    let bytes = [
        0x8b, 0x44, 0x24, 0x08, 0x3c, 0x3e, 0x77, 0x12, 0x0f, 0xbe, 0x54, 0x24, 0x04, 0x52, 0x50, 0xe8, 0xec,
        0x1f, 0x00, 0x00, 0x5a, 0x59, 0x83, 0xc8, 0x01, 0xc3, 0x8b, 0x44, 0x24, 0x04, 0xc1, 0xf8, 0x1e, 0x83,
        0xc8, 0x01, 0xc3, 0x0f, 0x0b,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "x86:LE:32:default:gcc", "--base", "0x10000", "--entry", "0x10000",
        "--assert", "prototype 0x12000 unsigned int ext2(unsigned int x,unsigned int y)",
    ]);
    let code = body(&output, 0x10000);
    assert!(!code.contains("long long"), "{code}");
    assert!(!code.contains("CONCAT44"), "{code}");
}

#[test]
fn an_untouched_upper_half_beside_one_worked_out() {
    // unsigned long long f(unsigned long long x,unsigned s){ switch(s&3){ case 0: return x^(s>>8); case 1: return x-__builtin_clz(s|1); case 2: return x+s; } return (unsigned)x^s; }
    let bytes = [
        0x03, 0x30, 0x02, 0xe2, 0x01, 0x00, 0x53, 0xe3, 0x0b, 0x00, 0x00, 0x0a, 0x02, 0x00, 0x53, 0xe3, 0x03,
        0x00, 0x00, 0x0a, 0x00, 0x00, 0x53, 0xe3, 0x04, 0x00, 0x00, 0x1a, 0x22, 0x04, 0x20, 0xe0, 0x1e, 0xff,
        0x2f, 0xe1, 0x00, 0x00, 0x92, 0xe0, 0x00, 0x10, 0xa1, 0xe2, 0x1e, 0xff, 0x2f, 0xe1, 0x02, 0x00, 0x20,
        0xe0, 0x00, 0x10, 0xa0, 0xe3, 0x1e, 0xff, 0x2f, 0xe1, 0x01, 0x20, 0x82, 0xe3, 0x12, 0x2f, 0x6f, 0xe1,
        0x02, 0x00, 0x50, 0xe0, 0x00, 0x10, 0xc1, 0xe2, 0x1e, 0xff, 0x2f, 0xe1,
    ];
    let output = decompile(&bytes, &[
        "--raw-image", "--target", "ARM:LE:32:v7:default", "--base", "0x10000", "--isa", "arm", "--entry",
        "0x10000",
    ]);
    let code = body(&output, 0x10000);
    assert!(code.contains("CONCAT44(a1,"), "{code}");
}
