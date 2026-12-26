; A table indexed by twice the selector: three rows pass the check, and the two words behind
; them are no rows. arc-linux-gnu-as -mcpu=arc700; linked at 0x1000; objcopy -O binary.
	.text
	.global f
f:	asl_s r3,r0,1
	and r2,r3,7
	brhs r2,6,9f
	ld.as r2,[tab,r2]
	j_s [r2]
9:	add_s r0,r1,1
	j_s [blink]
4:	add_s r0,r1,7
	j_s [blink]
5:	neg r0,r1
	j_s [blink]
6:	mov r0,99
	j_s [blink]
11:	xor r0,r1,0x77
	j_s [blink]
	.align 4
tab:	.word 4b,9b,5b,9b,6b,9b,11b,11b
