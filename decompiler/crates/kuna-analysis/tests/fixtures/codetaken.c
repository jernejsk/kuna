/* Fixture source for codetaken_*: functions whose address only an instruction
   takes (AArch64 adr / adrp+add, RISC-V auipc+addi). Build:
   CF="-O2 -ffreestanding -fno-asynchronous-unwind-tables -fno-unwind-tables -fno-stack-protector -nostdlib -static"
   aarch64-linux-gnu-gcc $CF -fno-pie -no-pie -Wl,-z,max-page-size=0x1000 -o codetaken_aarch64 codetaken.c
   clang --target=riscv64-unknown-elf -march=rv64gc -mcmodel=medany $CF -fuse-ld=lld -fno-pie -o codetaken_riscv64 codetaken.c
   each then: llvm-objcopy --strip-all -R .eh_frame -R .comment <f> <f> */
typedef int (*handler)(int);

volatile handler slot;
volatile int sink;

static __attribute__((noinline)) int helper(int x) { return x * 5 + 1; }   /* called only by on_open */
static __attribute__((noinline)) int on_open(int x) { return helper(x) ^ 0x55; }
static __attribute__((noinline)) int on_close(int x) { return x - 17; }
static __attribute__((noinline)) int on_zero(int x) { (void)x; return 0; } /* tiny leaf */

static __attribute__((noinline)) void install(handler h) { slot = h; }

static __attribute__((noinline)) int pick(int sel, int x)   /* a jump table: its labels are no functions */
{
	switch (sel) {
	case 0: return x + 3;
	case 1: return x * 9;
	case 2: return x ^ 0x77;
	case 3: return x - 41;
	case 4: return x << 4;
	case 5: return x >> 2;
	case 6: return ~x;
	case 7: return helper(x) + 7;
	case 8: return helper(x) * 3;
	case 9: return helper(x ^ 9);
	case 10: return helper(x) - x;
	case 11: return helper(x + 11) | 1;
	default: return 0;
	}
}

void _start(void)
{
	install(on_open);
	sink = slot(1);
	install(on_close);
	sink = slot(2);
	slot = on_zero;
	sink = slot(3) + pick(sink, sink + 1);
	for (;;)
		;
}
