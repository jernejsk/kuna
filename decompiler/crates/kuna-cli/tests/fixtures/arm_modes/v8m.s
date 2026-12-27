@ The stack limit registers that ARMv8-M adds.
	.syntax unified
	.arch armv8-m.main
	.thumb
	.text
	.globl	swap
	.type	swap, %function
swap:
	mrs	r1, psplim
	msr	psplim, r0
	mov	r0, r1
	bx	lr
	.size	swap, .-swap
