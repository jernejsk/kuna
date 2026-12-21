# kuna fixture: an i386 routine that returns a status in the carry from the
# destinations of a jump table (`calleesets`). `disp` jumps through `table`
# to `yes` (stc; ret) or `no` (clc; ret); `start` branches on the carry.
# Build: clang --target=i686-pc-windows-msvc -c calleesets_jmptbl_pe_i386.s -o j.obj &&
#   lld-link /nodefaultlib /entry:start /subsystem:console /safeseh:no
#   /out:calleesets_jmptbl_pe_i386.exe j.obj
	.intel_syntax noprefix
	.text
	.globl	_start
_start:
	mov	eax, dword ptr [esp + 4]
	call	disp
	jc	1f
	xor	eax, eax
	ret
1:
	mov	eax, 1
	ret
	int3
disp:
	and	eax, 3
	jmp	dword ptr [table + 4*eax]
yes:
	mov	dword ptr [g], eax
	stc
	ret
no:
	clc
	ret
	.section	.rdata,"dr"
	.p2align	2
table:
	.long	yes
	.long	no
	.long	yes
	.long	no
	.data
	.p2align	2
g:
	.long	0
