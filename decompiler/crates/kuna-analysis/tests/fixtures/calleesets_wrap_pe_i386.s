# kuna fixture: i386 wrappers of routines that return a status in the carry
# (`calleesets`). `wrapc` only forwards `check`'s carry and `start` branches
# on it. `wrapb` forwards `both`, which returns a value in EAX beside the
# carry; `usec` branches on the carry, `usev` stores the value.
# Build: clang --target=i686-pc-windows-msvc -c calleesets_wrap_pe_i386.s -o w.obj &&
#   lld-link /nodefaultlib /entry:start /subsystem:console /safeseh:no
#   /out:calleesets_wrap_pe_i386.exe w.obj
	.intel_syntax noprefix
	.text
	.globl	_start
_start:
	mov	eax, dword ptr [esp + 4]
	call	wrapc
	jnc	1f
	mov	dword ptr [g + 4], 2
1:
	call	usec
	call	usev
	ret
	int3
check:
	cmp	eax, 3
	jb	1f
	mov	dword ptr [g], eax
	stc
	ret
1:
	clc
	ret
	int3
wrapc:
	add	eax, 1
	call	check
	ret
	int3
both:
	mov	eax, dword ptr [g]
	cmp	eax, 3
	jb	1f
	mov	eax, 7
	stc
	ret
1:
	clc
	ret
	int3
wrapb:
	push	esi
	call	both
	pop	esi
	ret
	int3
usec:
	call	wrapb
	jnc	1f
	mov	dword ptr [g + 8], 1
1:
	ret
	int3
usev:
	call	wrapb
	mov	dword ptr [g + 12], eax
	ret
	.data
	.p2align	2
g:
	.long	0, 0, 0, 0
