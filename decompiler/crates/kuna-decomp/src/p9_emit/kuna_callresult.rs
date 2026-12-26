//! Preserve low scalar return storage when a recovered callee prints a wider integer.

use std::rc::Rc;

use crate::architecture::Architecture;
use crate::context::{OpId, VarnodeId};
use crate::dtype::{type_metatype, Datatype};
use crate::funcdata::Funcdata;
use crate::kuna_lang::OutLang;
use crate::printc::{declarator_parts, op_key, tokens, PrintC};
use crate::printlanguage::{Atom, SyntaxHighlight, TagType};
use kuna_base::address::Address;
use kuna_base::space::spacetype;
use kuna_num::opcodes::OpCode;

fn integer(ty: &Datatype) -> bool {
    matches!(ty.get_size(), 1 | 2 | 4 | 8) && !ty.is_enum_type()
        && matches!(ty.get_metatype(), type_metatype::TYPE_INT
            | type_metatype::TYPE_UINT | type_metatype::TYPE_UNKNOWN)
}

fn low_storage(source: &Address, source_size: i32, target: &Address, target_size: i32) -> bool {
    let (Some(space), Some(target_space)) = (source.get_space(), target.get_space())
        else { return false; };
    if space.get_type() == spacetype::IPTR_JOIN {
        // A pair: its last piece is the low one.
        return space.find_join(source.get_offset()).is_ok_and(|join| {
            let low = join.get_piece(join.num_pieces() - 1);
            low.space.as_ref().is_some_and(|space| space.get_index() == target_space.get_index() && !space.is_big_endian())
                && low.offset == target.get_offset() && low.size as i32 >= target_size && source_size > target_size
        });
    }
    if source_size <= target_size || target_size <= 0
        || space.get_type() != spacetype::IPTR_PROCESSOR
        || target_space.get_type() != spacetype::IPTR_PROCESSOR
        || space.get_index() != target_space.get_index() || space.get_word_size() != 1
    {
        return false;
    }
    let start = source.get_offset();
    let Some(end) = start.checked_add(source_size as u64 - 1) else { return false; };
    if end > space.get_highest() { return false; }
    let low = if space.is_big_endian() { end - target_size as u64 + 1 } else { start };
    target.get_offset() == low
}

/// Does a call pass `vn`, `size` bytes wide, for a parameter that its callee takes wider?
/// `g(f(x) & 0xffff)` lost the mask: the argument was the low half of the result.
fn passed_wider(fd: &Funcdata, vn: VarnodeId, size: i32) -> bool {
    let Some(value) = fd.vbank().get(vn) else { return false };
    value.descend_iter().any(|reader| {
        let Some(call) = fd.obank().get(reader).filter(|op| op.code() == OpCode::CPUI_CALL) else { return false };
        let Some(entry) = fd.get_call_specs_index(reader).map(|i| fd.get_call_specs(i).get_entry_address()) else { return false };
        let slot = call.get_slot(vn);
        slot > 0 && fd.kuna_protoorder_types(entry).and_then(|stated| stated.inputs.get(slot as usize - 1)).is_none_or(|(_, width, _)| *width > size)
    })
}

/// Does a comparison or a condition read `vn`? `if (f(x))` tests all of a wider result
/// where `test %al,%al` tests its low byte.
fn tested(fd: &Funcdata, vn: VarnodeId) -> bool {
    fd.vbank().get(vn).is_some_and(|value| {
        value.descend_iter().filter_map(|reader| fd.obank().get(reader)).any(|op| {
            matches!(op.code(), OpCode::CPUI_INT_EQUAL | OpCode::CPUI_INT_NOTEQUAL | OpCode::CPUI_INT_LESS | OpCode::CPUI_INT_LESSEQUAL
                | OpCode::CPUI_INT_SLESS | OpCode::CPUI_INT_SLESSEQUAL)
        })
    })
}

/// Does eight-byte arithmetic read `vn`? `f(x) & 0xffffffff` is four bytes wide in C where `f`
/// returns an `int`, and so is a product with it.
fn computed_with(fd: &Funcdata, vn: VarnodeId) -> bool {
    fd.vbank().get(vn).is_some_and(|value| {
        value.get_size() == 8 && value.descend_iter().filter_map(|reader| fd.obank().get(reader)).any(|op| {
            matches!(op.code(), OpCode::CPUI_INT_AND | OpCode::CPUI_INT_OR | OpCode::CPUI_INT_XOR | OpCode::CPUI_INT_ADD | OpCode::CPUI_INT_SUB
                | OpCode::CPUI_INT_MULT | OpCode::CPUI_INT_LEFT | OpCode::CPUI_INT_RIGHT | OpCode::CPUI_INT_SRIGHT | OpCode::CPUI_INT_2COMP
                | OpCode::CPUI_INT_NEGATE)
        })
    })
}

/// Does an operation that reads its operand as signed take `vn`, or what the statement computes
/// from it? `(f(x) + y) >> 31` is no arithmetic shift where `f` returns an `unsigned int`.
fn read_as_signed(fd: &Funcdata, vn: VarnodeId, depth: u32) -> bool {
    use OpCode::*;
    fd.vbank().get(vn).is_some_and(|value| {
        value.is_implied() && value.descend_iter().filter_map(|reader| fd.obank().get(reader)).any(|op| match op.code() {
            CPUI_INT_SRIGHT | CPUI_INT_SDIV | CPUI_INT_SREM | CPUI_INT_SLESS | CPUI_INT_SLESSEQUAL | CPUI_INT_SEXT => op.get_in(0) == Some(vn) || op.code() != CPUI_INT_SRIGHT,
            CPUI_INT_ADD | CPUI_INT_SUB | CPUI_INT_MULT | CPUI_INT_LEFT | CPUI_INT_AND | CPUI_INT_OR | CPUI_INT_XOR | CPUI_INT_NEGATE | CPUI_INT_2COMP => {
                depth < 8 && op.get_out().is_some_and(|out| read_as_signed(fd, out, depth + 1))
            }
            _ => false,
        })
    })
}

/// The sign of the one-byte integer that the function called by `op` is printed as returning,
/// where the call prints as it stands: `f(x) == '\x80'` never holds for an `unsigned char`.
pub(crate) fn stated_byte_sign(fd: &Funcdata, op: OpId) -> Option<bool> {
    fd.obank().get(op).filter(|call| call.code() == OpCode::CPUI_CALL)?;
    let call = fd.get_call_specs(fd.get_call_specs_index(op)?);
    if call.proto().is_output_locked() {
        return None;
    }
    let entry = call.get_entry_address();
    let ty = match fd.kuna_callret_stated((entry.get_space()?.get_index(), entry.get_offset())) {
        Some(stated) => &stated.ct,
        None => &fd.kuna_protoorder_types(entry)?.output.as_ref()?.2,
    };
    let sign = match ty.get_metatype() {
        type_metatype::TYPE_INT => true,
        type_metatype::TYPE_UINT => false,
        _ => return None,
    };
    (ty.get_size() == 1 && !ty.is_enum_type()).then_some(sign)
}

pub(crate) struct CallResultPlan {
    pub target: Rc<Datatype>,
    cast_type: Rc<Datatype>,
    boolean: bool,
}

impl PrintC {
    pub(crate) fn call_result_plan(
        &self, fd: &Funcdata, arch: &Architecture, op: OpId,
    ) -> Option<CallResultPlan> {
        // C: a variable or a parameter of the narrow type converts by itself.
        let c = !matches!(self.out_lang, OutLang::Go | OutLang::Rust);
        if self.out_lang != OutLang::Go && self.options.nocasts {
            return None;
        }
        let operation = fd.obank().get(op)?;
        if operation.code() != OpCode::CPUI_CALL { return None; }
        let output = operation.get_out()?;
        let node = fd.vbank().get(output)?;
        if c && !(node.is_implied() && (passed_wider(fd, output, node.get_size()) || tested(fd, output) || computed_with(fd, output) || read_as_signed(fd, output, 0))) {
            return None;
        }
        let call = fd.get_call_specs(fd.get_call_specs_index(op)?);
        if call.proto().is_output_locked() || call.get_entry_address() == fd.get_address() {
            return None;
        }
        let entry = call.get_entry_address();
        let (source_addr, source_size, source_type) = if let Some(stated) =
            fd.kuna_callret_stated((entry.get_space()?.get_index(), entry.get_offset()))
        {
            (&stated.addr, stated.size, &stated.ct)
        } else {
            let (addr, size, ty) = fd.kuna_protoorder_types(entry)?.output.as_ref()?;
            (addr, *size, ty)
        };
        let widened = c && source_size < node.get_size() && source_addr == node.get_addr() && computed_with(fd, output);
        let resigned = c && source_size == node.get_size() && source_size >= 4 && source_addr == node.get_addr()
            && source_type.get_metatype() != type_metatype::TYPE_INT
            && read_as_signed(fd, output, 0);
        if !integer(source_type) || source_size != source_type.get_size()
            || !widened && !resigned && !low_storage(source_addr, source_size, node.get_addr(), node.get_size())
        {
            return None;
        }
        if let Some(proto_type) = call.proto().has_store().then(|| call.proto().get_output_type()).flatten() {
            if proto_type.get_metatype() != type_metatype::TYPE_VOID
                && (!integer(proto_type) || declarator_parts(proto_type, self.rt_ctx.clone())
                    != declarator_parts(source_type, self.rt_ctx.clone()))
            {
                return None;
            }
        }
        let target = if resigned {
            arch.types().get_base(source_size, type_metatype::TYPE_INT).ok()?
        } else if self.out_lang == OutLang::Rust {
            self.rust_integer_output_type(fd, arch, output)
        } else if node.is_implied() {
            fd.vn_type_def_facing(output)
        } else {
            self.go_value_type(fd, arch, output, op)
        };
        let boolean = target.get_metatype() == type_metatype::TYPE_BOOL && target.get_size() == 1;
        if target.get_size() != node.get_size() || (!boolean && !integer(&target)) {
            return None;
        }
        let cast_type = if boolean {
            arch.types().get_base(1, type_metatype::TYPE_UINT).ok()?
        } else { Rc::clone(&target) };
        Some(CallResultPlan { target, cast_type, boolean })
    }

    pub(crate) fn push_call_result_open(
        &mut self, fd: &Funcdata, arch: &Architecture, op: OpId,
    ) -> Option<CallResultPlan> {
        let plan = self.call_result_plan(fd, arch, op)?;
        if plan.boolean {
            if self.out_lang == OutLang::Rust {
                self.push_op(self.byte_test_token(), Some(op_key(op)));
            } else {
                self.push_go_conversion(&plan.target, &plan.cast_type, op);
            }
        }
        self.push_cast_open(&plan.cast_type, op);
        Some(plan)
    }

    pub(crate) fn push_call_result_close(&mut self, plan: Option<CallResultPlan>, op: OpId) {
        let Some(plan) = plan else { return; };
        self.push_cast_close(&plan.cast_type);
        if plan.boolean && self.out_lang == OutLang::Rust {
            self.push_atom(&Atom::with_op(
                "0", TagType::Syntax, SyntaxHighlight::const_color, op_key(op),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuna_base::space::AddrSpace;

    fn space(big: bool, index: i32, width: u32, word: u32) -> Rc<AddrSpace> {
        Rc::new(AddrSpace::new(spacetype::IPTR_PROCESSOR, "register", big, width, word, index, 0, 1, 1))
    }

    #[test]
    fn narrowing_requires_the_low_storage_slice_in_either_byte_order() {
        for big in [false, true] {
            let register = space(big, 2, 8, 1);
            for source_size in [2, 4, 8] {
                for target_size in [1, 2, 4].into_iter().filter(|size| *size < source_size) {
                    let source = Address::new(register.clone(), 0x100);
                    for offset in 0..source_size {
                        let target = Address::new(register.clone(), 0x100 + offset as u64);
                        assert_eq!(low_storage(&source, source_size, &target, target_size),
                            offset == if big { source_size - target_size } else { 0 });
                    }
                }
            }
        }
    }

    #[test]
    fn ambiguous_storage_and_wrapped_ranges_are_rejected() {
        let register = space(false, 2, 8, 1);
        let source = Address::new(register.clone(), 0x100);
        assert!(!low_storage(&source, 8, &Address::new(space(false, 3, 8, 1), 0x100), 1));
        for size in [0, 8, 16] { assert!(!low_storage(&source, 8, &source, size)); }
        let wrapped = Address::new(register, u64::MAX - 3);
        assert!(!low_storage(&wrapped, 8, &wrapped, 1));
        let limited = Address::new(space(false, 2, 1, 1), 0xfc);
        assert!(!low_storage(&limited, 8, &limited, 1));
        let word = Address::new(space(false, 2, 8, 2), 0x100);
        assert!(!low_storage(&word, 8, &word, 1));
        for kind in [spacetype::IPTR_INTERNAL, spacetype::IPTR_JOIN, spacetype::IPTR_SPACEBASE] {
            let address = Address::new(Rc::new(AddrSpace::new(kind, "other", false, 8, 1, 2, 0, 1, 1)), 0x100);
            assert!(!low_storage(&address, 8, &address, 1));
        }
    }
}
