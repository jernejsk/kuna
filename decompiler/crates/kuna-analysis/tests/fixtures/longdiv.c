/* A core without udiv divides in libgcc, linked in here with its symbols.
   arm-linux-gnueabi-gcc -Os -mcpu=cortex-a8 -mthumb -nostdlib -Wl,-S -Wl,-z,max-page-size=0x100 -Wl,-z,noseparate-code
     -Wl,--build-id=none longdiv.c -lgcc -o longdiv_thumb
   arm-linux-gnueabi-gcc -Os -mcpu=cortex-a8 -mthumb -c longdiv.c -o longdiv_thumb.o
   arm-linux-gnueabi-gcc -Os -mbig-endian -march=armv7-a -mthumb -c longdiv.c -o longdiv_armbe.o */
unsigned long long quo(unsigned long long a, unsigned long long b) { return a / b; }
unsigned long long rem(unsigned long long a, unsigned long long b) { return a % b; }
long long srem(long long a, long long b) { return a % b; }
unsigned mod(unsigned a, unsigned b) { return a % b; }
int raise(int n) { return n; }
int _start(unsigned *p) { p[0] = mod(p[1], p[2]); return quo(p[3], p[4]) + rem(p[5], p[6]) + srem(p[7], p[8]); }
