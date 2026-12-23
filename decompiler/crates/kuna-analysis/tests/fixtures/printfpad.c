/* push {r3,r4,r5,lr} saves r3 only to keep the stack aligned; the slot is where
   a fifth argument of printf would be. The branch makes it cross a merge.
   arm-linux-gnueabi-gcc -Os -mthumb -mcpu=cortex-a7 -fno-builtin -c printfpad.c -o printfpad_thumb.o
   gcc -m32 -Os -fno-builtin -fno-pic -fno-asynchronous-unwind-tables -c printfpad.c -o printfpad_i386.o */
int printf(const char *, ...);
int ready(int *);
void delay(int);
int kind(int *p) { int v = ready(p); printf("type %x\n", v); delay(5); p[1] = v; return 1; }
int merge(int *p) { int v = ready(p); if (v & 4) delay(v); printf("open\n"); p[1] = v; return 1; }
int five(int a, int b, int c, int d) { printf("%d %d %d %d %d\n", a, b, c, d, a + b); return 0; }
