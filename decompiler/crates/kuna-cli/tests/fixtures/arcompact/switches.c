typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef int i32; typedef short i16; typedef signed char i8; typedef unsigned long long u64;
i32 use(u8);
/* A table of byte offsets behind a masked index: eight rows. */
__attribute__((noinline)) i32 rows(u8 x) {
  i32 v = ((u32)x << 13) | ((u32)x >> 19);
  switch (x & 7) {
  case 6: x ^= (i32)x >> 5; x = (256u + x) / 7; break;
  case 5: x -= (~256u) >> 11; break;
  case 4: v += __builtin_clz(__builtin_bswap32(x) | 1u);
  case 3: x ^= __builtin_clz((u32)(v / 5) | 1u);
  case 7: x = (u16)v > 100; break;
  case 0: x = ((u32)x << 11) & (10 - v); break;
  default: v -= (7u >> (v & 31)) - ((i16)x % 1000); x -= __builtin_bswap32(v) | v | 8u;
  }
  for (u32 i = 0; i < 7; i++) v ^= ((i16)v % 6) - (i >> (i & 31));
  return x | v;
}
/* The compare for 3 also moves a value, and the next block sets it for the other cases. */
__attribute__((noinline)) i32 chain(u32 x, i8 y) {
  i32 v = (i32)x >> 23;
  switch (v & 7) {
  case 3: x = 31; break;
  case 1: v = ((i32)x % 10) * ((x << 9) | (x >> 23)); break;
  case 6: x -= (v + y) * 1023; break;
  default: break;
  }
  return x << (v & 31);
}
/* One path returns the argument as it came, both words. */
__attribute__((noinline)) u64 half(u64 x, u32 y) {
  switch ((u32)x & 7) { case 1: return (u32)x * 5u; case 3: return y << 10 | y >> 22; default: return x; }
}
/* The inner loop ends on the first compare of the switch: two branches of one instruction. */
__attribute__((noinline)) u32 nested(u32 x, u32 y, u16 z) {
  u32 v = x - 2;
  for (u32 i = 0; i < 8; i++) {
    for (u32 k = 0; k < 8; k++) { v += x + (60 & y); y += 65548u * ((u64)v * 127u >> 16); }
    switch (i & 7) { case 5: v += (i * v) | (z - v); break; case 1: v = 0; break; case 3: y = v * v >> 8; }
  }
  return v * 16u;
}
