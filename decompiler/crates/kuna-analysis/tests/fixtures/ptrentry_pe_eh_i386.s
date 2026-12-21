# kuna fixture: i386 PE code that relocated addresses name but that is no
# function (`ptrentry`). `start` has an MSVC C++ EH frame: it pushes the
# handler thunk `ehthunk` (`mov eax, offset info; jmp frame`), whose FuncInfo
# `info` names the unwind funclets `unw0`, `unw1` and the catch block
# `catch0`; all run on `start`'s frame. `start` also jumps through a frame
# slot loaded from the `.data` table `gotos` (labels `g0`, `g1`). Functions:
# `start`, `frame`, `dtor`, `h0`, `h1` (called through the `.data` table
# `calls` from `other`), `cb` (stored in a structure field).
# Build: clang --target=i686-pc-windows-msvc -c ptrentry_pe_eh_i386.s -o p.obj &&
#   lld-link /nodefaultlib /entry:start /subsystem:console /safeseh:no
#   /out:ptrentry_pe_eh_i386.exe p.obj
	.intel_syntax noprefix
	.text
	.globl	_start
_start:
	push	ebp
	mov	ebp, esp
	push	-1
	.byte	0x68		# push offset ehthunk
	.long	ehthunk
	mov	eax, dword ptr fs:[0]
	push	eax
	mov	dword ptr fs:[0], esp
	sub	esp, 16
	mov	dword ptr [ebp - 4], 0
	push	dword ptr [ebp + 8]
	call	other
	call	frame
	mov	ecx, dword ptr [ebp + 12]
	call	dtor
	mov	esi, dword ptr [ebp + 12]
	mov	dword ptr [esi + 16], offset cb
	mov	eax, dword ptr [ebp + 8]
	and	eax, 1
	mov	eax, dword ptr [4*eax + gotos]
	mov	dword ptr [ebp - 20], eax
	jmp	dword ptr [ebp - 20]
g0:
	mov	eax, 1
	jmp	done
g1:
	mov	eax, 2
done:
	mov	ecx, dword ptr [ebp - 12]
	mov	dword ptr fs:[0], ecx
	mov	esp, ebp
	pop	ebp
	ret
	int3
unw0:
	lea	ecx, [ebp - 16]
	jmp	dtor
unw1:
	mov	ecx, dword ptr [ebp - 20]
	jmp	dtor
catch0:
	mov	eax, offset done
	ret
	int3
ehthunk:
	.byte	0xb8		# mov eax, offset info
	.long	info
	jmp	frame
	int3
frame:
	xor	eax, eax
	ret
	int3
dtor:
	mov	dword ptr [ecx], 0
	ret
	int3
other:
	push	ebp
	mov	ebp, esp
	sub	esp, 4
	mov	eax, dword ptr [ebp + 8]
	and	eax, 1
	mov	eax, dword ptr [4*eax + calls]
	mov	dword ptr [ebp - 4], eax
	call	dword ptr [ebp - 4]
	mov	esp, ebp
	pop	ebp
	ret	4
	int3
h0:
	mov	eax, 3
	ret
	int3
h1:
	mov	eax, 4
	ret
	int3
cb:
	mov	eax, dword ptr [esp + 4]
	inc	eax
	ret

	.section	.rdata,"dr"
	.p2align	2
info:
	.long	0x19930520
	.long	2
	.long	unwind
	.long	1
	.long	tryblocks
	.long	0, 0
unwind:
	.long	-1, unw0
	.long	0, unw1
tryblocks:
	.long	0, 0, 1, 1, handlers
handlers:
	.long	0, 0, 0, catch0

	.data
gotos:
	.long	g0
	.long	g1
calls:
	.long	h0
	.long	h1
