@ kuna fixture: a Thumb-2 switch through a table of case addresses
@ (`adr r2,tbl; ldr.w pc,[r2,r0,lsl #2]`, as GCC emits for some Cortex-M
@ switches) in a Cortex-M image. Case 1 opens with a prologue and is the
@ only caller of `helper`.
@ Build: arm-linux-gnueabihf-as -mthumb -march=armv7-m thumbwordswitch_le32.s -o tw.o &&
@   arm-linux-gnueabihf-ld -nostdlib -e _start -Ttext=0x10000 tw.o -o thumbwordswitch_le32 &&
@   arm-linux-gnueabihf-strip thumbwordswitch_le32
	.syntax unified
	.thumb
	.text
	.align	2
vectors:
	.word	0x20001000, _start, def, def
	.globl	_start
	.type	_start, %function
	.thumb_func
_start:
	movs	r0, #1
	bl	disp
	b	_start
	.type	helper, %function
	.thumb_func
helper:
	movs	r0, #7
	bx	lr
	.type	disp, %function
	.thumb_func
disp:
	cmp	r0, #2
	bhi	def
	adr	r2, tbl
	ldr.w	pc, [r2, r0, lsl #2]
	.align	2
tbl:
	.word	c0 + 1, c1 + 1, c2 + 1
c0:
	movs	r0, #1
	bx	lr
c1:
	push	{r4, lr}
	bl	helper
	adds	r0, #4
	pop	{r4, pc}
c2:
	movs	r0, #3
	bx	lr
def:
	movs	r0, #0
	bx	lr
