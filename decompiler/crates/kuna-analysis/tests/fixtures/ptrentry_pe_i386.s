# kuna fixture: i386 PE functions reached only through relocated addresses
# (`ptrentry`). `start` calls one of three handlers through a `.data` table,
# stores `cb` in a structure field and pushes `cbp` as an argument: all are
# functions, and so is `helper`, which only `h0` calls. Not functions: the
# labels of a `jmp` through a `.data` table (`l0`, `l1`), the filter and
# handler of an SEH scope table (`filt`, `hand`), a label stored in the stack
# frame (`pad`) and a pushed return address (`back`).
# Build: clang --target=i686-pc-windows-msvc -c ptrentry_pe_i386.s -o p.obj &&
#   lld-link /nodefaultlib /entry:start /subsystem:console /safeseh:no
#   /out:ptrentry_pe_i386.exe p.obj
	.intel_syntax noprefix
	.text
	.globl	_start
_start:
	push	ebp
	mov	ebp, esp
	push	-1
	.byte	0x68		# push offset scope
	.long	scope
	mov	eax, dword ptr [ebp + 8]
	and	eax, 3
	call	dword ptr [4*eax + handlers]
	mov	esi, dword ptr [ebp + 12]
	mov	dword ptr [esi + 16], offset cb
	mov	dword ptr [ebp - 8], offset pad
	.byte	0x68		# push offset cbp
	.long	cbp
	call	dword ptr [esi + 20]
	.byte	0x68		# push offset back
	.long	back
	jmp	dword ptr [esi + 24]
back:
	mov	eax, dword ptr [ebp + 8]
	and	eax, 1
	jmp	dword ptr [4*eax + labels]
l0:
	mov	eax, 1
	pop	ebp
	ret
l1:
	mov	eax, 2
	pop	ebp
	ret
	int3
filt:
	mov	eax, 1
	ret
hand:
	mov	esp, dword ptr [ebp - 24]
	xor	eax, eax
	pop	ebp
	ret
	int3
pad:
	mov	esp, dword ptr [ebp - 28]
	pop	ebp
	ret
	int3
h0:
	mov	ecx, dword ptr [esp + 4]
	call	helper
	ret
	int3
h1:
	mov	eax, dword ptr [esp + 4]
	add	eax, eax
	ret
	int3
h2:
	mov	eax, dword ptr [esp + 4]
	neg	eax
	ret
	int3
helper:
	lea	eax, [ecx + 4*ecx]
	ret
	int3
cb:
	mov	eax, dword ptr [esp + 4]
	inc	eax
	ret
	int3
cbp:
	xor	eax, eax
	ret

	.data
handlers:
	.long	h0
	.long	h1
	.long	h2
	.long	h0
labels:
	.long	l0
	.long	l1
scope:
	.long	-1
	.long	filt
	.long	hand
