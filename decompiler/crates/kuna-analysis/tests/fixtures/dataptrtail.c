/* Fixture source for dataptrtail_aarch64{,_pie}: a callback named only by a
   data pointer that tail-calls past a function the walk decodes. Build:
   CF="-O2 -ffreestanding -fno-toplevel-reorder -fno-asynchronous-unwind-tables -fno-unwind-tables -fno-stack-protector -nostdlib -static"
   aarch64-linux-gnu-gcc $CF -fno-pie -no-pie -Wl,-z,max-page-size=0x1000 -o dataptrtail_aarch64 dataptrtail.c
   aarch64-linux-gnu-gcc $CF -fPIE -static-pie -Wl,-z,max-page-size=0x1000 -o dataptrtail_aarch64_pie dataptrtail.c
   each then: llvm-objcopy --strip-all -R .eh_frame -R .comment <f> <f> */
volatile int sink;

static __attribute__((noinline)) int far_helper(int x);
static __attribute__((noinline)) int cb_tail(int x) { return far_helper(x + 2); }   /* add; b far_helper */
static __attribute__((noinline)) int mid(int x) { return x * 3 - sink; }             /* called by _start */
static __attribute__((noinline)) int far_helper(int x) { return (x << 4) ^ (x * 5 + sink); }

static int (*const callbacks[])(int) = { cb_tail };
int (*const *volatile cb_ref)(int) = callbacks;

__attribute__((noreturn)) void _start(void)
{
    int v = sink;
    v += mid(v);
    v += cb_ref[0](v);
    sink = v;
    for (;;)
        ;
}
