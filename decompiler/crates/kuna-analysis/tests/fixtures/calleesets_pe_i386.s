# kuna fixture: hand-written i386 routines that return a status in the
# carry (`calleesets`). `check` sets it with stc or clears it with clc before
# each ret, `wrap` returns straight after calling `check`, and `start` and
# `twice` branch on the carry after the call. `cmpz` leaves the carry of an
# `xor`, which is no explicit write, so `other`'s jc after it reads the carry
# `other` set before the call.
# Build: clang --target=i686-pc-windows-msvc -c calleesets_pe_i386.s -o c.obj &&
#   lld-link /nodefaultlib /entry:start /subsystem:console /safeseh:no
#   /out:calleesets_pe_i386.exe c.obj
	.intel_syntax noprefix
	.text
	.globl	_start
_start:
	mov	eax, dword ptr [esp + 4]
	and	eax, 7
	call	check
	jc	1f
	xor	eax, eax
	ret
1:
	mov	eax, 1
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
wrap:
	add	eax, 1
	call	check
	ret
	int3
twice:
	mov	eax, dword ptr [esp + 4]
	call	wrap
	jnc	1f
	mov	dword ptr [g + 4], 2
1:
	ret
	int3
cmpz:
	mov	dword ptr [g + 8], eax
	xor	eax, eax
	ret
	int3
other:
	mov	eax, dword ptr [esp + 4]
	stc
	call	cmpz
	jc	1f
	mov	dword ptr [g + 12], 3
1:
	ret

	.data
g:
	.long	0, 0, 0, 0
ptrs:
	.long	twice
	.long	other
