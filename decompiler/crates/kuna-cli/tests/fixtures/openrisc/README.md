# OpenRISC objects

Built with gcc 13.2.0 (Ubuntu `gcc-or1k-elf`) and GNU as 2.42. `ops.s` lists the instructions
of the language.

```sh
or1k-elf-gcc -O2 -c demo.c -o demo.o
or1k-elf-as ops.s -o ops.o
```

| File | SHA-256 |
|---|---|
| `demo.o` | `3ea2bd08abf8a0fe7d774e34b57e7d0e46ada31f28216b4b2fe8ee4a2a3375a2` |
| `ops.o` | `aefa1a6ce0b464acf3cbf26b0584e2367a4b003a13009ae8e05bd29ae4aaaab3` |
