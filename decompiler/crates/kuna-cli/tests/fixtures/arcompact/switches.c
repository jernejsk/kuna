typedef unsigned char u8; typedef unsigned short u16; typedef unsigned u32; typedef int i32; typedef short i16; typedef signed char i8;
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
