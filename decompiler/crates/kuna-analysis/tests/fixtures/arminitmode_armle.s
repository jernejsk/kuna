@ A shared object whose loader entries state their own instruction set in bit 0:
@ .init and .fini are A32, .init_array and .fini_array name Thumb functions that
@ no symbol names, and those call A32 PLT stubs with `blx`.
@ arm-linux-gnueabi-as arminitmode_armle.s -o arminitmode.o
@ arm-linux-gnueabi-ld -shared -s -z max-page-size=0x100 -z noseparate-code \
@   arminitmode.o -o arminitmode_armle.so
	.syntax unified
	.cpu cortex-a7
	.section .init,"ax",%progbits
	.arm
	.globl _init
	.type _init, %function
_init:	push {r3, lr}
	bl start
	pop {r3, pc}
	.text
	.arm
	.type start, %function
start:	mov r0, #1
	bx lr
	.thumb
	.type clones, %function
clones:	adds r0, r0, #5
	bx lr
	.type dtors, %function
dtors:	push {r4, lr}
	movs r0, #2
	blx finalize(PLT)
	movs r0, #6
	bl clones
	pop {r4, pc}
	.type frame, %function
frame:	push {r4, lr}
	movs r0, #1
	blx finalize(PLT)
	movs r0, #3
	bl clones
	adds r0, #9
	pop {r4, pc}
	.globl api
	.type api, %function
api:	movs r0, #7
	bx lr
	.size api, .-api
	.align 2
	.section .fini,"ax",%progbits
	.arm
	.globl _fini
	.type _fini, %function
_fini:	push {r3, lr}
	pop {r3, pc}
	.section .init_array,"aw",%init_array
	.word frame
	.section .fini_array,"aw",%fini_array
	.word dtors
	.section .note.GNU-stack,"",%progbits
