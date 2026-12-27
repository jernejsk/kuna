/* Calls and data of an object that no linker has seen. */
int atoi(const char *); int abs(int); _Noreturn void abort(void);
int state;
extern int limits[];
static int __attribute__((noinline)) twice(int x) { return x * 2 + state; }
int parse(const char *s) { return atoi(s) + 1; }
int bits(int a, int b) { return __builtin_popcount(a * b); }
int pick(int i) { state = i; return limits[i & 3] + twice(i); }
int choose(int x)
{
    switch (x) {
    case 0: return 5;
    case 1: return twice(9);
    case 2: return state;
    case 3: return abs(x - 7) + 100;
    case 4: return limits[2];
    case 5: return -40;
    }
    return -1;
}
int check(int x) { if (x < 0) abort(); return x + 3; }
