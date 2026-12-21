# kuna fixture: switches of an i386 PE with base relocations.
# start (0x401000) jumps to the address its caller passes (`jmp eax`), the
# shape a stated `jumptable` labels; pick (0x401020) indexes a relocated
# table after its code with no range check, which only the relocations end.
# Build: clang --target=i686-pc-windows-msvc -c jumptable_pe_i386.s -o j.obj &&
#   lld-link /nodefaultlib /entry:start /subsystem:console /safeseh:no
#   /out:jumptable_pe_i386.exe j.obj
	.intel_syntax noprefix
	.text
	.globl	_start
_start:
	mov	eax, dword ptr [esp + 4]
	jmp	eax
one:
	mov	eax, 11
	ret
two:
	mov	eax, 22
	ret
	.p2align 4, 0xcc
	.globl	_pick
_pick:
	mov	eax, dword ptr [esp + 4]
	jmp	dword ptr [4*eax + .Ltab]
.Ltab:
	.long	.Lc0
	.long	.Lc1
	.long	.Lc2
.Lc0:
	mov	eax, 100
	ret
.Lc1:
	mov	eax, 101
	ret
.Lc2:
	mov	eax, 102
	ret
	.p2align 4, 0xcc
	.globl	_main
_main:
	push	2
	call	_pick
	add	esp, 4
	mov	eax, offset one
	push	eax
	call	_start
	add	esp, 4
	ret

	.data
labels:
	.long	one
	.long	two
