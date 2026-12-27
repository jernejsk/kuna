# RISC-V objects

`calls.c` is the source of `calls*.o`, built with gcc 13.3.0 (Ubuntu
`gcc-riscv64-linux-gnu`). `thead64.s` and `thead32.s` list the forms of T-Head's
instructions and are assembled by GNU as 2.42.

```sh
G="riscv64-linux-gnu-gcc -O2 -fno-asynchronous-unwind-tables -c calls.c"
$G -o calls64.o
$G -fPIC -o calls64_pic.o
$G -march=rv32gc -mabi=ilp32d -o calls32.o
X=xtheadba_xtheadbb_xtheadbs_xtheadcondmov_xtheadmac_xtheadmemidx_xtheadmempair_xtheadfmemidx_xtheadcmo_xtheadsync
riscv64-linux-gnu-as -march=rv64gc_$X thead64.s -o thead64.o
riscv64-linux-gnu-as -march=rv32gc_${X}_xtheadfmv_xtheadint -mabi=ilp32d thead32.s -o thead32.o
```

| File | SHA-256 |
|---|---|
| `calls64.o` | `0a8c319f5527cdfff1496ad0c08dbf88fa462827d21c0a8e43af3ef982bd7b06` |
| `calls64_pic.o` | `6bccf8dd6071cfdedb3c9224a0ba90f0c0c8b7a6c7db781c9aba60c0530c0b55` |
| `calls32.o` | `c0613025b5da9fe02f58058f32a9475ca0632f0979eab196cce7a3e8f74d78a5` |
| `thead64.o` | `4d0fd4f409dd7ed21585974a95a842fcabaeab844c05cb55cee1cfea8b266cee` |
| `thead32.o` | `8feb30e1945c6563c57ab6634e9e2d4fdaa19de3f808aa7817d152d8864bcfd1` |
