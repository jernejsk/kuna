//! (kuna) The integer and memory helpers of the Run-time ABI for the Arm
//! Architecture (RTABI32, "Run-time helper functions"), which a compiler calls
//! where the core has no instruction for the operation: `a % b` without `udiv`
//! is `__aeabi_uidivmod(a, b)`. The names are reserved and the ABI fixes each
//! prototype, so an import or a definition of that name has it.
//!
//! `__aeabi_idivmod` and `__aeabi_uidivmod` return `{ quotient, remainder }` in
//! `r0` and `r1`. That is the storage of an 8-byte integer, which is how the
//! result is declared here: the remainder is its high word on a little-endian
//! core. `__aeabi_ldivmod` and `__aeabi_uldivmod` leave the remainder in
//! `r2`/`r3`, which no return type of this ABI covers; they are declared by
//! their quotient. `__aeabi_memset` takes the size before the value.
//!
//! The floating-point helpers are absent: they pass `float` and `double` in core
//! registers whatever the image's own calling convention is, which a declared
//! type would override on a hard-float image.

use super::{Sig, Ty};

const DIV: &[Ty] = &[Ty::Int, Ty::Int];
const UDIV: &[Ty] = &[Ty::UInt, Ty::UInt];
const LONG2: &[Ty] = &[Ty::Int64, Ty::Int64];
const ULONG2: &[Ty] = &[Ty::UInt64, Ty::UInt64];
const COPY: Sig = Sig { ret: Ty::Void, params: &[Ty::VoidPtr, Ty::VoidPtr, Ty::Size], vararg: -1 };
const SET: Sig = Sig { ret: Ty::Void, params: &[Ty::VoidPtr, Ty::Size, Ty::Int], vararg: -1 };
const CLR: Sig = Sig { ret: Ty::Void, params: &[Ty::VoidPtr, Ty::Size], vararg: -1 };

pub(super) const AEABI: &[(&str, Sig)] = &[
    ("__aeabi_idiv", Sig { ret: Ty::Int, params: DIV, vararg: -1 }),
    ("__aeabi_uidiv", Sig { ret: Ty::UInt, params: UDIV, vararg: -1 }),
    ("__aeabi_idivmod", Sig { ret: Ty::Int64, params: DIV, vararg: -1 }),
    ("__aeabi_uidivmod", Sig { ret: Ty::UInt64, params: UDIV, vararg: -1 }),
    ("__aeabi_ldivmod", Sig { ret: Ty::Int64, params: LONG2, vararg: -1 }),
    ("__aeabi_uldivmod", Sig { ret: Ty::UInt64, params: ULONG2, vararg: -1 }),
    ("__aeabi_lmul", Sig { ret: Ty::Int64, params: LONG2, vararg: -1 }),
    ("__aeabi_llsl", Sig { ret: Ty::Int64, params: &[Ty::Int64, Ty::Int], vararg: -1 }),
    ("__aeabi_llsr", Sig { ret: Ty::UInt64, params: &[Ty::UInt64, Ty::Int], vararg: -1 }),
    ("__aeabi_lasr", Sig { ret: Ty::Int64, params: &[Ty::Int64, Ty::Int], vararg: -1 }),
    ("__aeabi_lcmp", Sig { ret: Ty::Int, params: LONG2, vararg: -1 }),
    ("__aeabi_ulcmp", Sig { ret: Ty::Int, params: ULONG2, vararg: -1 }),
    ("__aeabi_memcpy", COPY),
    ("__aeabi_memcpy4", COPY),
    ("__aeabi_memcpy8", COPY),
    ("__aeabi_memmove", COPY),
    ("__aeabi_memmove4", COPY),
    ("__aeabi_memmove8", COPY),
    ("__aeabi_memset", SET),
    ("__aeabi_memset4", SET),
    ("__aeabi_memset8", SET),
    ("__aeabi_memclr", CLR),
    ("__aeabi_memclr4", CLR),
    ("__aeabi_memclr8", CLR),
];
