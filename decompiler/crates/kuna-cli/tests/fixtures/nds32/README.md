# NDS32 image

Assembled with GNU binutils 2.42 configured for `--target=nds32le-elf`.

```sh
nds32le-elf-as -mall-ext -mdsp-ext ops.s -o ops.o
nds32le-elf-ld -Ttext=0x1000 -e high ops.o -o ops.elf
```

| File | SHA-256 |
|---|---|
| `ops.elf` | `6e506816fc6e6898d1c8dc289e3616638171e40774897dbf43ac24c9868f32b6` |
