; An overlay with the words that its functions load relative to pcl between and behind their
; blocks, behind zeros and a return alone. arc-linux-gnu-as -mcpu=arc600; linked at 0x30000.
	.text
	.long 0,0,0,0
stub:	j_s [blink]
	nop_s
a:	push_s r13
	push_s r14
	push_s blink
	mov_s r13,r0
	ld_s r0,[pcl,16]
	ld_s r1,[pcl,20]
	bl b
	brne r0,0,2f
	b 1f
	.balign 4
	.long 0xf0002000,0x00ff00ff,0x81234567
2:	mov_s r14,3
1:	pop_s blink
	pop_s r14
	pop_s r13
	j_s [blink]
	.balignw 4,0x78e0
b:	ld_s r1,[pcl,8]
	st_s r0,[r1,0]
	j_s.d [blink]
	mov_s r0,0
	.balign 4
	.long 0xf0001000
e:	push_s blink
	ld_s r0,[pcl,20]
	mov_s r1,1
	stb_s r1,[r0,0]
	bl a
	pop_s blink
	b 0x10000
	.balign 4
	.long 0xf0003000
; A jump over a block that nothing reaches, to an address off a word boundary.
over:	push_s r13
	mov_s r13,r0
	mov_s r0,1
	b_s 3f
	mov_s r0,2
	mov_s r1,3
	mov_s r2,4
3:	pop_s r13
	j_s [blink]
	.balignw 4,0x78e0
; One branch into two halfwords that are no instruction.
bad:	push_s r13
	brne r0,0,4f
	.rept 8
	add_s r0,r0,1
	asl_s r0,r0,1
	.endr
	pop_s r13
	j_s [blink]
	.balignw 4,0x78e0
4:	.short 0x2522, 0x8beb
; A load whose offset counts words: read as bytes it is inside the code that follows.
words:	push_s r13
	mov_s r13,r0
	ld.as r0,[pcl,6]
	add r1,r1,r13
	add r1,r1,r13
	add_s r0,r0,r1
	pop_s r13
	j_s [blink]
	.balign 4
	.long 0,0,0,0xf0004000
