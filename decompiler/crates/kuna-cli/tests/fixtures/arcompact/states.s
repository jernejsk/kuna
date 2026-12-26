; The first state is a constant, and the check in front of it can never let it through.
; arc-linux-gnu-as -mcpu=arc700.
	.text
	.global f
	.type f,@function
f:	mov_s r3,0
	mov_s r0,r1
	sub r2,r3,1
	brlo r2,6,7f
8:	mov_s r3,0
	add_s r0,r0,r1
	add_s r3,r3,1
	sub r2,r3,1
	brhs r2,6,8b
7:	ld.as r2,[tab,r2]
	j_s [r2]
1:	xor r0,r0,5
	mov_s r2,1
	b 7b
2:	add_s r0,r0,9
	mov_s r2,2
	b 7b
3:	lsr r0,r0,2
	mov_s r2,3
	b 7b
4:	sub r0,r0,r1
	j_s [blink]
	.section .rodata
	.align 4
tab:	.word 1b,2b,3b,4b,4b,4b
