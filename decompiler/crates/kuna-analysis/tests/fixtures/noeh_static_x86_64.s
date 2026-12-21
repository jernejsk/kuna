# kuna fixture: a stripped static x86-64 ELF with no symbols and no unwind
# tables. `_start` calls `f1`, `f1` calls `f2`, `f2` calls `f3`; nothing
# names `h1`, which follows `f3`'s closing short jump off a 16-byte boundary,
# opens with `endbr64; push rbp; mov rbp,rsp` and calls `h2`.
# Build: as --64 -o n.o noeh_static_x86_64.s && ld -static -s --build-id=none -o noeh_static_x86_64 n.o
	.intel_syntax noprefix
	.text
	.globl	_start
_start:
	mov	edi, 4
	call	f1
	mov	edi, eax
	mov	eax, 60
	syscall
	hlt
f1:
	lea	eax, [rdi + 1]
	mov	edi, eax
	call	f2
	add	eax, 2
	ret
f2:
	imul	eax, edi, 3
	mov	edi, eax
	call	f3
	ret
f3:
	mov	eax, edi
	jmp	2f
1:
	ret
2:
	xor	eax, 5
	jmp	1b
h1:
	endbr64
	push	rbp
	mov	rbp, rsp
	lea	eax, [rdi + 7]
	mov	edi, eax
	call	h2
	sub	eax, 1
	pop	rbp
	ret
h2:
	mov	eax, edi
	shl	eax, 2
	ret
