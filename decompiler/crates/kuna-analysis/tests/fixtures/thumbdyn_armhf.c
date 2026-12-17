/* arm-linux-gnueabihf-gcc -O2 -mthumb thumbdyn_armhf.c -o thumbdyn_armhf
   llvm-objcopy --strip-all thumbdyn_armhf */
#include <stdio.h>
static int __attribute__((noinline)) twice(int x) { return x * 2 + 1; }
int main(int argc, char **argv) { printf("%d %s\n", twice(argc), argv[0]); return 0; }
