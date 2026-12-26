# Synopsys ARCompact (ARC600, ARC700)

Languages `ARCompact:LE:32:default` and `ARCompact:BE:32:default`. ARCv2 (ARC EM and HS) has
another 16-bit instruction set and is not covered.

An ELF file of machine 93 (`EM_ARC_COMPACT`) selects its language by its byte order. A headerless
image needs it named:

```sh
kuna decompile-all fw.bin --raw-image --target ARCompact:LE:32:default:default \
    --base 0x0 --entry 0x100
```

## Where it comes from

Adapted from [AV-Ghidra-SLEIGH-Synopsys-ARCompact](https://github.com/aleph-void/AV-Ghidra-SLEIGH-Synopsys-ARCompact)
at commit `cdcd97602002` (Apache License 2.0), a tested and corrected copy of Ghidra pull request
[#3006](https://github.com/NationalSecurityAgency/ghidra/pull/3006) by Nicolas Iooss; the
big-endian layout follows Jackson Donaldson's port. `ARCompact_ops.sinc` is as generated there.

Changed here:

- The test at the end of a zero-overhead loop no longer keeps a flag that says whether the loop
  runs. The core tests only when the instruction before LP_END runs on into it, and kuna's flow
  enters behind the test on a branch (`kuna_loopend.rs`). With the flag, a path that skips the
  loop was printed as part of it, on a counter that was never set.
- LP_START and LP_END (auxiliary registers 2 and 3) are registers, so `lp` leaves no store in the
  output. `sr` to them stays a visible store as well.
- The compiler specs have call-fixups for libgcc's millicode, state that values over 8 bytes are
  returned in memory, and in little-endian code join `r1:r0` by rule.

## What was checked

- Decoding against GNU objdump 2.42 (ARC700): all 39,758 16-bit opcodes that it decodes, and
  about 51,000 random 32-bit words, except `ldbit`, an instruction of the EZchip NPS-400.
  `arcompact_decode.tsv` in `kuna-sleigh/tests` keeps 734 of them.
- Semantics by `scripts/equivalence`: random C compiled by gcc 13 for `arc700` (`-O2`) and `arc600`
  (`-Os -mmillicode`), decompiled, compiled again and run beside the original, for big-endian code on
  an emulated big-endian CPU.

## Known limits

- Extension instructions, extension condition codes and the DSP and SIMD options that have no
  public description are opaque operations.
- Big-endian: a 64-bit result has its low word in r1, and nothing in some functions tells it from a
  value left there. A pair whose r0 is the sign of r1 is taken for one, and so is one whose low word
  a caller reads (`kuna_bejoin`). About 0.6% of random functions still return the wrong half, against
  less than 0.01% in little-endian code.
- In a relocatable object the GOT and TLS relocations are reported and not applied.
- `gp` is a constant only where one `mov gp,limm`, or the symbol `__SDATA_BEGIN__`, states it. An
  image that sets it to two values reaches its small data through an unknown register.
