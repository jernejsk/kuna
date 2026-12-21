/* Fixture source for labeltable_*: tables of code labels in read-only data
   that are no function pointers, next to a real callback table. Build:
   CF="-O2 -ffreestanding -fno-asynchronous-unwind-tables -fno-unwind-tables -fno-stack-protector -nostdlib -static"
   aarch64-linux-gnu-gcc $CF -fno-pie -no-pie -Wl,-z,max-page-size=0x1000 -Wl,--build-id=none -o labeltable_aarch64 labeltable.c
   clang --target=riscv64-unknown-elf -march=rv64gc -mcmodel=medany $CF -fuse-ld=lld -fno-pie -o labeltable_riscv64 labeltable.c
   each then: llvm-objcopy --strip-all -R .eh_frame -R .comment <f> <f> */
volatile int sink;

static __attribute__((noinline)) int cb_a(int x) { return x * 3 + 1; }
static __attribute__((noinline)) int cb_b(int x) { return x ^ 0x5a; }
static int (*const callbacks[])(int) = { cb_a, cb_b };

/* A computed goto through a table of label addresses (glibc's printf). */
static __attribute__((noinline)) int run(const unsigned char *ops, int acc)
{
	static const void *const table[] = { &&op_end, &&op_add, &&op_mul, &&op_xor, &&op_neg };
	goto *table[*ops++];
op_add:
	acc += sink;
	goto *table[*ops++];
op_mul:
	acc *= sink | 1;
	goto *table[*ops++];
op_xor:
	acc ^= sink << 3;
	goto *table[*ops++];
op_neg:
	acc = -acc;
	goto *table[*ops++];
op_end:
	return acc;
}

/* A switch whose case addresses the compiler may store absolute. */
static __attribute__((noinline)) int pick(int sel, int x)
{
	switch (sel) {
	case 0: return x + 3;
	case 1: return x * 9;
	case 2: return x ^ 0x77;
	case 3: return x - 41;
	case 4: return x << 4;
	case 5: return x >> 2;
	case 6: return ~x;
	case 7: return x * x;
	default: return 0;
	}
}

void _start(void)
{
	static const unsigned char prog[] = { 1, 2, 3, 4, 0 };
	sink = run(prog, sink) + pick(sink, sink + 1) + callbacks[sink & 1](sink);
	for (;;)
		;
}
