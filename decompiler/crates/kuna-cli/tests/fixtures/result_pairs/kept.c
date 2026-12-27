/* The callee hands its first argument back in the register it came in. */
struct S { int a; short b; signed char f; };
extern unsigned ext(unsigned, unsigned);
__attribute__((noinline)) int id(long long x, struct S *p, unsigned z) { return z != 4095 ? x : 5 << 15; }
__attribute__((noinline)) short get(struct S *p, short x) { unsigned v = x ^ 24; if ((int)v <= p->a) x = x % 7; return ext(v, x); }
int run(struct S *p, short x, short y)
{
    int v = get(p, 2);
    if ((v & 32) && p->f != x)
        v ^= id(v, p, y);
    return (-v ^ (x - y)) << (v & 31);
}
