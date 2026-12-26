; A linked image without symbols: the startup code sets gp to 0x1080, and bump, built with
; -msdata, reaches a word at 0x108c and a halfword at 0x107e through it.
; arc-linux-gnu-as -mcpu=arc600; objcopy -O binary.
	.text
start:	mov gp,0x1080
	mov_s r0,4
	bl bump
	b .
	.balign 4
bump:	ld r1,[gp,12]
	add_s r0,r0,r1
	st r0,[gp,12]
	sth r0,[gp,-2]
	j_s [blink]
	.balign 0x80
	.space 16
