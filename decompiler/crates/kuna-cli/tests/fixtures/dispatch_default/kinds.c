/* The kind of a character comes from a table, or is a constant where the character is out of
   its range: a switch on a variable that only one of its paths looks up. */
extern void out(int);
static const unsigned char kind[] = {0, 1, 2, 3, 4, 5, 6, 1, 2, 3, 4, 5, 6, 0, 1, 2, 3, 4, 5, 6, 0, 1, 2, 3, 4, 5};
int run(const char *p, int a)
{
    static const void *const steps[] = {&&end, &&add, &&sub, &&mul, &&neg, &&dbl, &&half};
#define NEXT { unsigned c = *p++ - 32; goto *(c <= 25 ? steps[kind[c]] : &&end); }
    NEXT
add: a += *p; out(a); NEXT
sub: a -= *p; out(1); NEXT
mul: a *= 7; out(2); NEXT
neg: a = -a; out(3); NEXT
dbl: a <<= 1; out(4); NEXT
half: a >>= 1; out(5); NEXT
end: return a;
}
