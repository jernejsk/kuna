/* Calls, data, a switch and 64-bit values of an object that no linker has seen. */
extern int ext(int, int);
extern int table[];
extern unsigned char bytes[];
int state;
int walk(int a, int b)
{
    int s = 0;
    for (int i = 0; i < b; i++) {
        if (table[i] > a) s += ext(i, a);
        else s ^= i;
    }
    state = s;
    bytes[a] = s;
    return s;
}
int choose(int x)
{
    switch (x) {
    case 0: return 5;
    case 1: return ext(1, 2);
    case 2: return state;
    case 3: return 9;
    }
    return -1;
}
long long total(long long a, int b) { return a + b; }
int ratio(int a, int b) { return a / b; }
unsigned status(void) { unsigned v; __asm__("l.mfspr %0,r0,17" : "=r"(v)); return v & 6; }
