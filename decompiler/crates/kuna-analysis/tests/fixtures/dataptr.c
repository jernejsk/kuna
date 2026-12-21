/* Fixture source for dataptr_*: functions named only by data pointers. Build:
   CF="-O2 -ffreestanding -fno-asynchronous-unwind-tables -fno-unwind-tables -fno-stack-protector -nostdlib -static"
   aarch64-linux-gnu-gcc $CF -fno-pie -no-pie -Wl,-z,max-page-size=0x1000 -o dataptr_aarch64 dataptr.c
   aarch64-linux-gnu-gcc $CF -fPIE -static-pie -Wl,-z,max-page-size=0x1000 -o dataptr_aarch64_pie dataptr.c
   clang --target=riscv64-unknown-elf -march=rv64gc $CF -fuse-ld=lld -fno-pie -o dataptr_riscv64 dataptr.c
   x86_64-linux-gnu-gcc $CF -fno-pie -no-pie -o dataptr_x86_64 dataptr.c
   each then: llvm-objcopy --strip-all -R .eh_frame -R .comment <f> <f> */
struct ops { int (*open)(int); int (*close)(int); const char *name; };

static __attribute__((noinline)) int helper_a(int x) { return x * 7 + 3; }   /* called only by op_open */
static __attribute__((noinline)) int op_open(int x) { return helper_a(x) ^ 0x1234; }
static __attribute__((noinline)) int op_close(int x) { return x - 99; }
static __attribute__((noinline)) int cb_zero(int x) { (void)x; return 0; }   /* tiny leaf */
static __attribute__((noinline)) int cb_twice(int x) { return x + x + 11; }
static __attribute__((noinline)) int cb_mix(int x) { return (x << 3) ^ (x >> 2); }

static const struct ops dev_ops = { op_open, op_close, "dev" };          /* struct of pointers */
static int (*const callbacks[])(int) = { cb_zero, cb_twice, cb_mix };   /* array of callbacks */

volatile int sink;
static __attribute__((constructor, noinline)) void init_hook(void) { sink = 42; }  /* .init_array */

const struct ops *volatile ops_ref = &dev_ops;
int (*const *volatile cb_ref)(int) = callbacks;

__attribute__((noreturn)) void _start(void)
{
    int v = sink;
    v += ops_ref->open(v);
    v += ops_ref->close(v);
    for (int i = 0; i < 3; i++)
        v += cb_ref[i](v);
    sink = v;
    for (;;)
        ;
}
