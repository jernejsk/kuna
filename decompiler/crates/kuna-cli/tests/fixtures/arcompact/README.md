# ARCompact fixtures

`demo.c` is the source of `demo.o` and `demo_be.o`, `smalldata.c` of `smalldata.o` and `switches.c` of
`switches.o` and `switches700.o`, built with gcc 13.3.0 (Ubuntu `gcc-arc-linux-gnu`).
`millicode.s`, `smalldata.s`, `stride.s`, `states.s`, `overlay.s` and `pools.s` are hand-written; the images have no symbols.

```sh
F="-mcpu=arc700 -O2 -mno-sdata -fno-ipa-cp -fno-ipa-ra -fno-asynchronous-unwind-tables"
arc-linux-gnu-gcc -EL $F -c demo.c -o demo.o
arc-linux-gnu-gcc -EB $F -c demo.c -o demo_be.o
arc-linux-gnu-as -mcpu=arc600 millicode.s -o millicode.o
arc-linux-gnu-objcopy -O binary -j .text millicode.o millicode.bin
arc-linux-gnu-gcc -mcpu=arc600 -Os -msdata -G 8 -fno-asynchronous-unwind-tables -c smalldata.c -o smalldata.o
arc-linux-gnu-as -mcpu=arc600 smalldata.s -o start.o
arc-linux-gnu-objcopy -O binary -j .text start.o smalldata.bin
arc-linux-gnu-gcc -mcpu=arc600 -Os -mno-sdata -fwrapv -fno-asynchronous-unwind-tables -c switches.c -o switches.o
arc-linux-gnu-gcc -mcpu=arc700 -O2 -mno-sdata -fwrapv -fno-asynchronous-unwind-tables -c switches.c -o switches700.o
arc-linux-gnu-as -mcpu=arc700 states.s -o states.o
arc-linux-gnu-as -mcpu=arc700 stride.s -o stride.o
arc-linux-gnu-ld -Ttext=0x1000 -e f stride.o -o stride.elf
arc-linux-gnu-objcopy -O binary -j .text stride.elf stride.bin
arc-linux-gnu-as -mcpu=arc700 overlay.s -o overlay.o
arc-linux-gnu-ld -Ttext=0x10000 -e 0x10008 overlay.o -o overlay.elf
arc-linux-gnu-objcopy -O binary -j .text overlay.elf overlay.bin
arc-linux-gnu-as -mcpu=arc600 pools.s -o pools.o
arc-linux-gnu-ld -Ttext=0x30000 -e 0x30010 pools.o -o pools.elf
arc-linux-gnu-objcopy -O binary -j .text pools.elf pools.bin
```

| File | SHA-256 |
|---|---|
| `demo.o` | `6901302848cb8469315065014531e44acaa8ee18d8b82da72ddbc07fff04e15f` |
| `demo_be.o` | `7b67a2d324eaa6cf681ad7e9077cd1c58bfb9d5958fde19f2432c3302b73bcbd` |
| `millicode.bin` | `ad2ddb9a50450af7da3a5e11a1ffe1d1081705215a9bf6c40f7ea81e6fa0f022` |
| `smalldata.o` | `1fddc735fd8ad968ec1e9d82b4892b2f522134bc79c61e9f3fb373e18b67b92a` |
| `smalldata.bin` | `3ca47eb2ff64b5f2c0e9c958ed0c0575cecb5870619a3b852ac202a5c62b2826` |
| `switches.o` | `e75f7d3a7864c61baefb902317007e7ec42b03f827400ecc7f23b4dcb7e8e12a` |
| `switches700.o` | `5e2e7a8c76e0354efd535495c875d5579d93204df6fe591ccba2cc5fac5ac3ce` |
| `stride.bin` | `e98f94339521056e263e192a35c2745e5f36ce6da0c58493c779cb0aec64c2dd` |
| `overlay.bin` | `07b2d49d7bdd4014fe3ef614a24b1fa291f26f7d1502e6b9a6337c88af558fd4` |
| `pools.bin` | `ba08d14b8504d4447ea3c37151f32aaa56662379457caab121f38d318ce183c1` |
| `states.o` | `a19d115299be29227786d2ce77f6f7fe70caed6a90c875f3d7a57a67092ac8ee` |
