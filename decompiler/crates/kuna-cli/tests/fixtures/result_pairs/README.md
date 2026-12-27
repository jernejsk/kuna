# Halves of a 64-bit result, and arguments in place

Built with GCC 13.2.0 (OpenRISC), 13.3.0 (PowerPC), 13.3.0 (ARC) and 13.3.0 (RISC-V).

```sh
F="-O2 -fno-ipa-cp -fno-ipa-sra -fno-ipa-icf -fno-ipa-ra -fno-asynchronous-unwind-tables -fno-ident -c"
or1k-elf-gcc $F pairs.c -o pairs_or1k.o
powerpc-linux-gnu-gcc $F -fno-pic -mno-sdata pairs.c -o pairs_ppc.o
arc-linux-gnu-gcc $F -mcpu=arc700 -mbig-endian -mno-sdata pairs.c -o pairs_arceb.o
riscv64-linux-gnu-gcc $F -march=rv32gc -mabi=ilp32d -fwrapv -fno-ipa-vrp kept.c -o kept_rv32.o
```

| File | SHA-256 |
|---|---|
| `kept_rv32.o` | `9e0d43710e215c38ddd9ed08425027f4f572990823e13fa663b140c0bbec47a6` |
| `pairs_arceb.o` | `9a7c8592f6d0bfe0fbd68c45edf7438a971a948004f8d41a66d982ed5b1eb5f9` |
| `pairs_or1k.o` | `635b54680fc66633ba493679ef8069ff6957ec7a92586220b811d9a82855c6aa` |
| `pairs_ppc.o` | `6105af777958ed610f72aab3e2a44ccba6c596609b15f64c12ae33fb0a3cd31c` |
