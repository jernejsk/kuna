# OpenRISC 1000

Language `OpenRISC:BE:32:default`: ORBIS32 and the single precision half of ORFPX32, with the
delay slot of every jump and branch. An ELF file of machine 92 (`EM_OPENRISC`) selects it. A
headerless image needs it named:

```sh
kuna decompile-all fw.bin --raw-image --target OpenRISC:BE:32:default:default --base 0x0 --entry 0x100
```

Some SoCs put an OpenRISC core on a little-endian bus and store its program with the bytes of
each word reversed. `objcopy -I binary -O binary --reverse-bytes=4` puts them in order first.

## Where it comes from

Written for kuna from the OpenRISC 1000 architecture manual 1.3. The calling convention is that
of GCC 13.

## What was checked

- Decoding: every instruction form in `ops.s` (222 rows) against GNU as 2.42.
- Semantics by `scripts/equivalence` (`or1k`, `or1k-Os`): random C compiled by gcc 13, decompiled,
  compiled again and run beside the original on an emulated big-endian CPU. Of 7,200 functions
  99.0% behave the same.

## Known limits

- Big-endian: a 64-bit result has its low word in r12, and nothing in some functions tells it from
  a value left there (`kuna_bejoin`). About 0.8% of random functions return the wrong half or show
  a leftover word; ARCompact has the same limit.
- GCC passes the unnamed arguments of a variadic function on the stack; they are not shown.
- `r0` reads as zero, which the ABI makes software keep true.
- ORFPX64A32, ORVDX64 and ORBIS64 are not covered, and neither are cores without delay slots.
- In a relocatable object the GOT and TLS relocations are reported and not applied.
