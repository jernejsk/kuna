/* A core without udiv calls the run-time ABI for each division.
   arm-linux-gnueabi-gcc -Os -mcpu=cortex-a8 -mthumb -c aeabidiv.c -o aeabidiv_thumb.o */
unsigned mod(unsigned a, unsigned b) { return a % b; }
int smod(int a, int b) { return a % b; }
unsigned up(unsigned a, unsigned b) { return a / b + (a % b != 0); }
unsigned long long l(unsigned long long a, unsigned long long b) { return a / b; }
void clear(int *p, int n) { __builtin_memset(p, 0, n * 4); }
