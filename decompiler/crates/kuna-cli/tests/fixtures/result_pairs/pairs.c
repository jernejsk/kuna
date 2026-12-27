/* 64-bit results of which a caller uses one half, and 32-bit ones beside a leftover. */
typedef unsigned u32;
typedef unsigned long long u64;
extern u32 ext(u32);
extern u64 ext64(u32);

__attribute__((noinline)) u64 wide(u64 x, signed char y) { ext(y); return x * __builtin_clz((u32)x | 1u); }
u32 low(short x) { return (u32)wide(x, x); }
u32 low_masked(u32 x) { return ext((u32)wide(x, 3) & (x / 10)); }
u32 low_extern(u32 x) { return (u32)ext64(x) + 1; }

__attribute__((noinline)) int narrow(u64 x, signed char y) { if ((short)x < 7) ext(y + 99); return -(int)y; }
int scale(short x) { return x - narrow(x, 3) * 12; }

u32 high(u32 x, u32 y) { return (x >> (y & 31)) - (u32)(((u64)x * x) >> 33); }

__attribute__((noinline)) int byte_sum(int *p, signed char y) { return p[2] + (signed char)(y * 3); }
int hand_on(u64 x, int *p) { return byte_sum(p, (signed char)x); }

u64 sign_of_byte(int a, signed char *p) { return p[13]; }
