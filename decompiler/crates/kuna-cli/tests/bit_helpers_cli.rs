//! The compiler runtime's bit counting helpers take the argument the code passes.

use object::write::{Object, Relocation, StandardSection, Symbol, SymbolSection};
use object::{Architecture, BinaryFormat, Endianness, RelocationFlags, SymbolFlags, SymbolKind, SymbolScope};

use crate::common;

#[test]
fn a_population_count_helper_keeps_its_argument() {
    // f: sub $8,%rsp; call __popcountdi2; add $8,%rsp; add $1,%eax; ret
    let code = [0x48, 0x83, 0xec, 0x08, 0xe8, 0, 0, 0, 0, 0x48, 0x83, 0xc4, 0x08, 0x83, 0xc0, 0x01, 0xc3];
    let mut object = Object::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
    let text = object.section_id(StandardSection::Text);
    object.append_section_data(text, &code, 16);
    let mut symbol = |name: &str, size, kind, section| {
        object.add_symbol(Symbol {
            name: name.into(), value: 0, size, kind, scope: SymbolScope::Dynamic, weak: false, section,
            flags: SymbolFlags::None,
        })
    };
    symbol("f", code.len() as u64, SymbolKind::Text, SymbolSection::Section(text));
    let helper = symbol("__popcountdi2", 0, SymbolKind::Unknown, SymbolSection::Undefined);
    let flags = RelocationFlags::Elf { r_type: object::elf::R_X86_64_PLT32 };
    object.add_relocation(text, Relocation { offset: 5, symbol: helper, addend: -4, flags }).unwrap();
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), object.write().unwrap()).unwrap();
    let specs = common::repo_root().join("specs");
    let (stdout, stderr, status) =
        common::run_kuna(&["decompile-all", file.path().to_str().unwrap(), "--sleighpath", specs.to_str().unwrap()]);
    assert_eq!(status, 0, "{stderr}");
    assert!(stdout.contains("__popcountdi2(a0) + 1"), "{stdout}");
}
