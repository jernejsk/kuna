//! The calls of an image's own `printf`, which no symbol names, pass what the literal takes.

use crate::common;

fn decompile(formatstring: &str) -> String {
    // start(a, b): r4 = a[0]; r3 = a[1]; log("first = %x\n", r4);
    //              if (r4 == 5) log("both = %d %d\n", r4, *b); log("done\n"); return r4;
    // log: push {r0,r1,r2,r3}; push {lr}; out(fmt, sp + 8)     out: stores both in registers
    let words = [
        0x460db530, 0x68436804, 0x480e4621, 0xf80cf000, 0xd1042c05, 0x4621682a, 0xf000480b, 0x480bf805,
        0xf802f000, 0xbd304620, 0xb500b40f, 0x9801a902, 0xf804f000, 0xeb04f85d, 0x4770b004, 0x60104a04,
        0x47706051, 0x00008054, 0x00008060, 0x00008070, 0x40020000, 0x73726966, 0x203d2074, 0x000a7825,
        0x68746f62, 0x25203d20, 0x64252064, 0xbf00000a, 0x656e6f64, 0xbf00000a,
    ];
    let image = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(image.path(), words.iter().flat_map(|word: &u32| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) = common::run_kuna(&[
        "decompile-all", image.path().to_str().unwrap(), "--raw-image", "--target", "ARM:LE:32:v7:default", "--base",
        "0x8000", "--isa", "thumb", "--entry", "0x8000", "--option", "formatstring", formatstring, "--sleighpath",
        specs.to_str().unwrap(),
    ]);
    assert_eq!(status, 0, "{stderr}");
    stdout
}

#[test]
fn a_variadic_function_called_with_formats_is_recognized() {
    let on = decompile("static");
    assert!(on.contains("sub_8000(unsigned int *a0,int *a1)"), "{on}");
    assert!(on.contains("(\"first = %x\\n\",v1);"), "{on}");
    assert!(on.contains("(\"both = %d %d\\n\",5,*a1);") && on.contains("(\"done\\n\");"), "{on}");
    let off = decompile("off");
    assert!(!off.contains("(\"first = %x\\n\",v1);"), "{off}");
}
