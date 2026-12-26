; An overlay: padding, functions that only the table of pointers at the end reaches, a switch over
; bytes behind its jump, a conditional return, a tail call out of the image and a string.
; arc-linux-gnu-as -mcpu=arc700; ld -Ttext=0x10000; objcopy -O binary.
	.text
	.long 0, 0
leaf:	ld_s r0,[r0,4]
	j_s.d [blink]
	add_s r0,r0,1
	.balignw 4,0x78e0
pick:	cmp_s r0,3
	bhi 1f
	ldb r2,[table,r0]
	add_s r2,r2,table
	j_s [r2]
table:	.byte c0-table, c1-table, c2-table, c3-table
c0:	mov_s r0,10
	j_s [blink]
c1:	mov_s r0,20
	j_s [blink]
c2:	b_s 1f
c3:	mov_s r0,40
	j_s [blink]
1:	mov_s r0,0
	j_s [blink]
	.balignw 4,0x78e0
early:	tst_s r0,r0
	jeq_s [blink]
	ld_s r1,[r0,0]
	tst_s r1,r1
	jne_s [blink]
	push_s blink
	bl leaf
	pop_s blink
	j_s [blink]
	.balignw 4,0x78e0
out:	mov_s r1,r0
	mov_s r0,7
	b 0x8000
	.balign 4
names:	.asciz "sector %d of %d is bad"
	.balign 4
	.long leaf, pick, early, names, out
	.long last
	.long 0xffffffff
last:	st_s r1,[r0,8]
	j_s [blink]
