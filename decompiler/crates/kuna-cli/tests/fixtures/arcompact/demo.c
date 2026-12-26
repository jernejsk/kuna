unsigned ext(unsigned, unsigned);
extern unsigned char table[256];
int sum(const int *p, int n) { int s = 0; for (int i = 0; i < n; i++) s += p[i]; return s; }
unsigned look(unsigned i) { return table[i & 0xff]; }
int divmod(int a, int b) { return a / b + a % b; }
/* Where bit 3 is clear a branch enters the instruction at the end of the loop. */
unsigned skip(unsigned x, unsigned y) {
  if (x & 8) { for (unsigned i = 0; i < 5; i++) { x -= (x >= y); x += (signed char)~x; } } else { x ^= y * 8; }
  return (x & 7) * 5;
}
unsigned two(unsigned short x, unsigned v) {
  switch (x & 7) { case 4: v = 0; break; case 3: x = 9 - (x + x); break; case 1: x = ext(v, 1); break; case 0: x ^= x >> 4; break; default: v -= x; }
  switch (x & 7) { case 7: v -= ext(v, 2); break; case 6: v = ~(v * 24u); case 4: ext(v, 6); break; case 1: v += ~(x + x); case 2: v += (x + 3600u) ^ v; break; case 0: v = 26; break; default: break; }
  return v * 3;
}
__attribute__((noinline)) unsigned short bit7(unsigned short x) { return -x & 128u; }
unsigned flag(unsigned x) { unsigned step = (unsigned char)bit7(x) == 128 ? 65535 : 3, y = 0; for (int i = 0; i < 6; i++) { x -= ext(0, y); y += step; } return x; }
/* Big-endian: r1 holds the value and r0 its sign. */
__attribute__((noinline)) long long wide(int x, int y) { return (int)(x * 5 + y); }
int low(int x) { return (int)wide(x, 1) + 1; }
/* The same with no caller to show that r1 is read. */
long long lone(int x, int y) { return x * 3 - y; }
