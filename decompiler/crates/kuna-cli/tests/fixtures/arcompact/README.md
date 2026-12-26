# ARCompact fixtures

`demo.c` is the source of `demo.o` and `demo_be.o`, and `smalldata.c` of `smalldata.o`, built with gcc 13.3.0 (Ubuntu `gcc-arc-linux-gnu`).
`millicode.s` and `smalldata.s` are hand-written; their images have no symbols.

```sh
F="-mcpu=arc700 -O2 -mno-sdata -fno-ipa-cp -fno-ipa-ra -fno-asynchronous-unwind-tables"
arc-linux-gnu-gcc -EL $F -c demo.c -o demo.o
arc-linux-gnu-gcc -EB $F -c demo.c -o demo_be.o
arc-linux-gnu-as -mcpu=arc600 millicode.s -o millicode.o
arc-linux-gnu-objcopy -O binary -j .text millicode.o millicode.bin
arc-linux-gnu-gcc -mcpu=arc600 -Os -msdata -G 8 -fno-asynchronous-unwind-tables -c smalldata.c -o smalldata.o
arc-linux-gnu-as -mcpu=arc600 smalldata.s -o start.o
arc-linux-gnu-objcopy -O binary -j .text start.o smalldata.bin
```

| File | SHA-256 |
|---|---|
| `demo.o` | `59ed369f9fee09e67ee7d3f1874113191dccd227014b9428ae2ec2c14af9ee4f` |
| `demo_be.o` | `711b3a2f03edb12411cc542009677e64ef70d368b42b7e6d2ca7a6cac0e6488a` |
| `millicode.bin` | `ad2ddb9a50450af7da3a5e11a1ffe1d1081705215a9bf6c40f7ea81e6fa0f022` |
| `smalldata.o` | `1fddc735fd8ad968ec1e9d82b4892b2f522134bc79c61e9f3fb373e18b67b92a` |
| `smalldata.bin` | `3ca47eb2ff64b5f2c0e9c958ed0c0575cecb5870619a3b852ac202a5c62b2826` |
