/* AArch64 exception vector tables, stripped.  `_start` forms the address of
   `vectors` once and installs it in the VBAR of the exception level it runs at;
   `other` overwrites the register before `msr`, so `plain` is no table;
   `short` holds 8 slots, and the code of `after` runs over where slot 9 would lie.  Build:
   clang --target=aarch64-unknown-elf -nostdlib -static -fuse-ld=lld -Wl,-Ttext=0x400000,-z,max-page-size=0x1000 \
     -o a64vectors_aarch64 a64vectors_aarch64.S
   llvm-objcopy --strip-all -R .comment a64vectors_aarch64 a64vectors_aarch64 */
	.text
	.globl	_start
_start:	adr	x0, vectors
	mrs	x1, CurrentEL
	cmp	x1, #8
	b.gt	3f
	b.eq	2f
	b	1f
3:	msr	vbar_el3, x0
	b	0f
2:	msr	vbar_el2, x0
	b	0f
1:	msr	vbar_el1, x0
0:	bl	other
	b	.
other:	adr	x0, plain
	str	x0, [sp, #-16]!
	mov	x0, #0
	msr	vbar_el1, x0
	adrp	x8, short
	add	x8, x8, :lo12:short
	msr	vbar_el1, x8
	ret
	.macro	slot n
	.balign	0x80, 0
	stp	x29, x30, [sp, #-16]!
	mov	x0, #\n
	bl	report
	ldp	x29, x30, [sp], #16
	eret
	.endm
	.balign	0x800, 0
vectors:
	.irp	n, 0,1,2,3,4,5,6,7,8,9,10,11
	slot	\n
	.endr
	.balign	0x80, 0
	b	.			/* 12: a one-instruction slot; 13-15 are empty */
	.balign	0x800, 0
plain:	mov	x0, #1
	ret
	.balign	0x80, 0
	mov	x0, #2
	ret
	.balign	0x800, 0
short:	.irp	n, 0,1,2,3,4,5,6,7
	slot	\n
	.endr
	.balignl 0x80, 0xd503201f
after:	.rept	40
	add	x0, x0, #3
	.endr
	ret
report:	add	x0, x0, #1
	ret
