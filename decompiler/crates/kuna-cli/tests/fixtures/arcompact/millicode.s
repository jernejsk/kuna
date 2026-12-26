; A stripped image: main at 0x1000 saves and restores r13 to r17 through helpers laid out as
; libgcc's millicode is, add at 0x1040. arc-linux-gnu-as -mcpu=arc600; objcopy -O binary.
	.text
main:	push_s blink
	bl.d save17
	sub_s sp,sp,20
	mov_s r15,r2
	mov_s r13,r1
	mov r16,r0
	bl add
	mov_s r14,r0
	mov_s r1,r15
	mov_s r0,r13
	bl add
	mov r17,r0
	add_s r0,r0,r14
	add_s r0,r0,r15
	add r0,r0,r16
	mov_s r12,20
	b load17
	.balign 0x40
add:	add1 r0,r1,r0
	j_s [blink]
	.balign 4
save17:	st r17,[sp,16]
	st r16,[sp,12]
	st_s r15,[sp,8]
	st_s r14,[sp,4]
	j_s.d [blink]
	st_s r13,[sp,0]
load17:	ld r17,[sp,16]
	ld r16,[sp,12]
	ld r15,[sp,8]
	ld blink,[sp,r12]
	ld_s r14,[sp,4]
	ld.ab r13,[sp,r12]
	j_s.d [blink]
	add_s sp,sp,4
