//! Synopsys ARC language selection. The `object` crate has no ARC architecture,
//! so the ELF machine is read from the header: `EM_ARC_COMPACT` (ARC600 and
//! ARC700) takes the ARCompact language of the image's byte order. ARCv2
//! (`EM_ARC_COMPACT2`) has another 16-bit encoding and no language.
use object::read::elf::FileHeader;
use object::Object;

const EM_ARC_COMPACT: u16 = 93;

pub(crate) fn language_ids() -> impl Iterator<Item = String> {
    ["LE", "BE"].into_iter().map(id)
}

fn id(endian: &str) -> String {
    format!("ARCompact:{endian}:32:default:default")
}

pub(crate) fn is_arcompact(file: &object::File<'_>) -> bool {
    matches!(file, object::File::Elf32(elf) if elf.elf_header().e_machine(elf.endian()) == EM_ARC_COMPACT)
}

pub(crate) fn language_id(file: &object::File<'_>) -> Option<String> {
    is_arcompact(file).then(|| id(if file.is_little_endian() { "LE" } else { "BE" }))
}

#[cfg(test)]
mod tests {
    fn selected(machine: u16, little: bool) -> Option<String> {
        let half = |v: u16| if little { v.to_le_bytes() } else { v.to_be_bytes() };
        let word = |v: u32| if little { v.to_le_bytes() } else { v.to_be_bytes() };
        let mut bytes = vec![0u8; 52];
        bytes[..7].copy_from_slice(&[0x7f, b'E', b'L', b'F', 1, if little { 1 } else { 2 }, 1]);
        bytes[16..18].copy_from_slice(&half(1));
        bytes[18..20].copy_from_slice(&half(machine));
        bytes[20..24].copy_from_slice(&word(1));
        bytes[40..42].copy_from_slice(&half(52));
        super::language_id(&object::File::parse(&*bytes).unwrap())
    }

    #[test]
    fn arcompact_machine_selects_the_language_of_its_byte_order() {
        assert_eq!(selected(93, true).as_deref(), Some("ARCompact:LE:32:default:default"));
        assert_eq!(selected(93, false).as_deref(), Some("ARCompact:BE:32:default:default"));
        assert_eq!(selected(195, true), None, "ARCv2 has no language");
        assert_eq!(selected(40, true), None, "ARM");
    }
}
