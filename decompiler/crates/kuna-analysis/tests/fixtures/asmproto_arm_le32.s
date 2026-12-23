@ `as -gdwarf-5` lists scale in the debug info with no parameter and an unspecified type,
@ which is no `void scale(void)`.
@ arm-linux-gnueabi-as -gdwarf-5 --debug-prefix-map "$PWD"=. asmproto_arm_le32.s -o asmproto_arm_le32.o
	.syntax unified
	.arm
	.text
	.globl	scale
	.type	scale, %function
scale:	add	r0, r0, r1, lsl #2
	bx	lr
	.size	scale, .-scale
	.globl	twice
	.type	twice, %function
twice:	push	{r4, lr}
	mov	r4, r0
	mov	r1, #3
	bl	scale
	add	r0, r0, r4
	pop	{r4, pc}
	.size	twice, .-twice
