/* A double-word argument of printf, on each way a target passes it.
   arm-linux-gnueabi-gcc -Os -mthumb -mcpu=cortex-a7 -fno-builtin -c fmtwide.c -o fmtwide_thumb.o
   arm-linux-gnueabihf-gcc -Os -mthumb -fno-builtin -c fmtwide.c -o fmtwide_armhf.o
   aarch64-linux-gnu-gcc -Os -fno-builtin -c fmtwide.c -o fmtwide_aarch64.o
   gcc -m64 -Os -fno-builtin -c fmtwide.c -o fmtwide_x86_64.o */
int printf(const char *, ...);
int wide(long long a, int b) { printf("%lld %d\n", a, b); return b; }
int dbl(double d, int b, int c) { printf("%f %d %d\n", d, b, c); return b; }
int pick(int *p, int b) { printf(*p ? "on %d\n" : "off %d\n", b); return p[1]; }
