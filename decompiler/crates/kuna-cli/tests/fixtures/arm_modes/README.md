# Stripped ARM programs

Built with gcc 13.3.0 (Ubuntu `gcc-arm-linux-gnueabihf`), whose C runtime files are
Thumb code. `v8m.s` is assembled by GNU as 2.42.

```sh
for m in arm thumb; do for p in pie no-pie; do
  arm-linux-gnueabihf-gcc -O2 -m$m -$p -s app.c -o ${m}_$p
done; done
arm-linux-gnueabihf-as v8m.s -o v8m.o
```

| File | SHA-256 |
|---|---|
| `arm_pie` | `8c4cc5087025119c63852e9f7d67cf372af838569a171dd1bb54df91370d766f` |
| `arm_no-pie` | `295be8cef809886245d1772600117b91ca350a3d3e1bdc67d834ec56eac9b926` |
| `thumb_pie` | `fc9b44cad1e343f489fa15d4f5f42123d3fa407fc7d30746669efcfe8f450d3f` |
| `thumb_no-pie` | `5fb5aa5ce96d57b7bbbe7838f7ecd31e3ea402026da7203000488e6861271efe` |
| `v8m.o` | `9c797574a5bc88c6cf3a21fc6d27f7ba95e35fce2fe60befa744c87eb6328bfb` |
