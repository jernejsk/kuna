//! Language selection for ELF machines the `object` crate has no architecture for. The
//! machine is read from the header, as for ARCompact ([`super::kuna_arctarget`]).
use object::read::elf::FileHeader;
use object::Object;

const EM_OPENRISC: u16 = 92;
const EM_NDS32: u16 = 167;

pub(crate) fn language_ids() -> impl Iterator<Item = String> {
    [(EM_NDS32, "LE"), (EM_NDS32, "BE"), (EM_OPENRISC, "BE")].into_iter().filter_map(|(machine, endian)| id(machine, endian))
}

fn id(machine: u16, endian: &str) -> Option<String> {
    let processor = match (machine, endian) {
        (EM_NDS32, _) => "NDS32",
        (EM_OPENRISC, "BE") => "OpenRISC",
        _ => return None,
    };
    Some(format!("{processor}:{endian}:32:default:default"))
}

fn machine(file: &object::File<'_>) -> Option<u16> {
    let object::File::Elf32(elf) = file else { return None };
    Some(elf.elf_header().e_machine(elf.endian()))
}

pub(crate) fn is_openrisc(file: &object::File<'_>) -> bool {
    machine(file) == Some(EM_OPENRISC)
}

pub(crate) fn language_id(file: &object::File<'_>) -> Option<String> {
    id(machine(file)?, if file.is_little_endian() { "LE" } else { "BE" })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_machine_selects_the_language_of_its_byte_order() {
        let selected = |machine: u8, little: bool| {
            let mut bytes = vec![0u8; 52];
            bytes[..7].copy_from_slice(&[0x7f, b'E', b'L', b'F', 1, if little { 1 } else { 2 }, 1]);
            for (at, value) in [(16, 2), (18, machine), (40, 52)] {
                bytes[at + usize::from(!little)] = value;
            }
            bytes[if little { 20 } else { 23 }] = 1;
            super::language_id(&object::File::parse(&*bytes).unwrap())
        };
        assert_eq!(selected(167, true).as_deref(), Some("NDS32:LE:32:default:default"));
        assert_eq!(selected(167, false).as_deref(), Some("NDS32:BE:32:default:default"));
        assert_eq!(selected(92, false).as_deref(), Some("OpenRISC:BE:32:default:default"));
        assert_eq!(selected(92, true), None, "OpenRISC instructions are big-endian");
        assert_eq!(selected(243, true), None, "RISC-V");
    }
}
