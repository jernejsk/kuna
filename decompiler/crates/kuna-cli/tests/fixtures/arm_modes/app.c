/* An A32 program whose functions only a table names, behind a C runtime that is Thumb. */
#include <stdio.h>
#include <string.h>
#define F(n, op) static int __attribute__((noinline)) n##_leaf(int a, int b) { return (a op b) * 3 + (a & b); } \
    static int n(int a, int b, const char *s) { int t = 0; for (; *s; s++) t += n##_leaf(a + *s, b); printf(#n " %d\n", t); return t; }
F(add, +) F(sub, -) F(mul, *) F(or, |) F(xor, ^) F(shl, <<)
static const struct { const char *name; int (*run)(int, int, const char *); } table[] = {
    {"add", add}, {"sub", sub}, {"mul", mul}, {"or", or}, {"xor", xor}, {"shl", shl}};
int main(int argc, char **argv)
{
    for (unsigned i = 0; argc > 1 && i < 6; i++)
        if (!strcmp(argv[1], table[i].name)) return table[i].run(argc, 3, argv[0]);
    return 1;
}
