//! A prologue inside a sized function symbol starts no function.

use object::write::{Object, StandardSection, Symbol, SymbolSection};
use object::{Architecture, BinaryFormat, Endianness, SymbolFlags, SymbolKind, SymbolScope};

use crate::common;

#[test]
fn a_frame_push_behind_endbr64_is_the_same_function() {
    // f: endbr64; mov %edi,%eax; ret; nop..   g at 12: endbr64; push %rbp; mov %rsp,%rbp;
    // lea 1(%rdi),%eax; pop %rbp; ret
    let f = [0xf3, 0x0f, 0x1e, 0xfa, 0x89, 0xf8, 0xc3, 0x0f, 0x1f, 0x44, 0x00, 0x00];
    let g = [0xf3, 0x0f, 0x1e, 0xfa, 0x55, 0x48, 0x89, 0xe5, 0x8d, 0x47, 0x01, 0x5d, 0xc3];
    let mut object = Object::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
    let text = object.section_id(StandardSection::Text);
    object.append_section_data(text, &[&f[..], &g[..]].concat(), 16);
    for (name, value, size) in [("f", 0, 7), ("g", 12, 13)] {
        object.add_symbol(Symbol {
            name: name.into(), value, size, kind: SymbolKind::Text, scope: SymbolScope::Linkage, weak: false,
            section: SymbolSection::Section(text), flags: SymbolFlags::None,
        });
    }
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), object.write().unwrap()).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) =
        common::run_kuna(&["decompile-all", file.path().to_str().unwrap(), "--sleighpath", specs.to_str().unwrap()]);
    assert_eq!(status, 0, "{stderr}");
    assert!(stdout.contains("a0 + 1") && !stdout.contains("sub_"), "{stdout}");
}
