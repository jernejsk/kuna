# kuna fixture: a switch of an i386 PE on a halfword read from a record, with no
# range check; only the relocations of its table end it.
# Build: clang --target=i686-pc-windows-msvc -c jumptable_word_pe_i386.s -o j.obj &&
#   lld-link /nodefaultlib /entry:start /subsystem:console /safeseh:no /Brepro
#   /out:jumptable_word_pe_i386.exe j.obj
	.intel_syntax noprefix
	.text
	.globl	_start
_start:
	push	dword ptr [esp + 4]
	call	kind
	add	esp, 4
	ret
	.p2align 4, 0xcc
kind:
	mov	eax, dword ptr [esp + 4]
	movzx	ecx, word ptr [eax + 2]
	jmp	dword ptr [4*ecx + .Ltab]
.Lc0:
	mov	eax, 15
	ret
.Lc1:
	mov	eax, 17
	ret
.Lc2:
	mov	eax, 19
	ret
	.p2align 2, 0xcc
.Ltab:
	.long	.Lc0
	.long	.Lc1
	.long	.Lc2
	.long	.Lc1
