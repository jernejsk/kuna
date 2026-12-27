//! (kuna) The arithmetic helpers of libgcc that ARCompact and 32-bit RISC-V code
//! calls. The ARC cores have no divide instruction and an ARC600 may have no
//! multiplier, so `a / b` is `__divsi3(a, b)`; 64-bit division is a call on either.
//! The names are reserved and the machine modes in them fix each
//! prototype. ARC passes `float` and `double` in core registers, as declared here.

use super::{Sig, Ty};

const fn sig(ret: Ty, params: &'static [Ty]) -> Sig {
    Sig { ret, params, vararg: -1 }
}

const I2: &[Ty] = &[Ty::Int, Ty::Int];
const U2: &[Ty] = &[Ty::UInt, Ty::UInt];
const L2: &[Ty] = &[Ty::Int64, Ty::Int64];
const UL2: &[Ty] = &[Ty::UInt64, Ty::UInt64];
const F2: &[Ty] = &[Ty::Float, Ty::Float];
const D2: &[Ty] = &[Ty::Double, Ty::Double];

pub(super) const LIBGCC: &[(&str, Sig)] = &[
    ("__mulsi3", sig(Ty::Int, I2)),
    ("__divsi3", sig(Ty::Int, I2)),
    ("__modsi3", sig(Ty::Int, I2)),
    ("__udivsi3", sig(Ty::UInt, U2)),
    ("__umodsi3", sig(Ty::UInt, U2)),
    ("__umulsidi3", sig(Ty::UInt64, U2)),
    ("__muldi3", sig(Ty::Int64, L2)),
    ("__divdi3", sig(Ty::Int64, L2)),
    ("__moddi3", sig(Ty::Int64, L2)),
    ("__udivdi3", sig(Ty::UInt64, UL2)),
    ("__umoddi3", sig(Ty::UInt64, UL2)),
    ("__ashldi3", sig(Ty::Int64, &[Ty::Int64, Ty::Int])),
    ("__ashrdi3", sig(Ty::Int64, &[Ty::Int64, Ty::Int])),
    ("__lshrdi3", sig(Ty::UInt64, &[Ty::UInt64, Ty::Int])),
    ("__addsf3", sig(Ty::Float, F2)),
    ("__subsf3", sig(Ty::Float, F2)),
    ("__mulsf3", sig(Ty::Float, F2)),
    ("__divsf3", sig(Ty::Float, F2)),
    ("__adddf3", sig(Ty::Double, D2)),
    ("__subdf3", sig(Ty::Double, D2)),
    ("__muldf3", sig(Ty::Double, D2)),
    ("__divdf3", sig(Ty::Double, D2)),
    ("__floatsisf", sig(Ty::Float, &[Ty::Int])),
    ("__floatunsisf", sig(Ty::Float, &[Ty::UInt])),
    ("__floatsidf", sig(Ty::Double, &[Ty::Int])),
    ("__floatunsidf", sig(Ty::Double, &[Ty::UInt])),
    ("__fixsfsi", sig(Ty::Int, &[Ty::Float])),
    ("__fixunssfsi", sig(Ty::UInt, &[Ty::Float])),
    ("__fixdfsi", sig(Ty::Int, &[Ty::Double])),
    ("__fixunsdfsi", sig(Ty::UInt, &[Ty::Double])),
    ("__extendsfdf2", sig(Ty::Double, &[Ty::Float])),
    ("__truncdfsf2", sig(Ty::Float, &[Ty::Double])),
];
