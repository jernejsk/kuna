//! (kuna) The bit counting helpers of the compiler runtime (libgcc, compiler-rt),
//! which a compiler calls where the core has no instruction for the operation:
//! `__builtin_popcount(x)` is `__popcountsi2(x)` on most targets. The names are
//! reserved and each argument has the width of its machine mode, so an import or a
//! definition of that name has this prototype.
//!
//! Only a call shows that the helper reads a register the caller did not set for it,
//! and without a prototype such a call printed with no argument.
//!
//! `int` is taken for four bytes; a target where it is not is left out.

use super::{Sig, Ty};

const WORD: Sig = Sig { ret: Ty::Int, params: &[Ty::UInt], vararg: -1 };
const LONG: Sig = Sig { ret: Ty::Int, params: &[Ty::UInt64], vararg: -1 };

pub(super) const BITS: &[(&str, Sig)] = &[
    ("__clzsi2", WORD),
    ("__ctzsi2", WORD),
    ("__ffssi2", WORD),
    ("__paritysi2", WORD),
    ("__popcountsi2", WORD),
    ("__clzdi2", LONG),
    ("__ctzdi2", LONG),
    ("__ffsdi2", LONG),
    ("__paritydi2", LONG),
    ("__popcountdi2", LONG),
    ("__bswapsi2", Sig { ret: Ty::UInt, params: &[Ty::UInt], vararg: -1 }),
];
