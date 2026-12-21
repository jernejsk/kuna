# kuna fixture: i386 nested calls (`calleeargs`) whose outer callee saves and
# restores its frame pointer around a stretch that reuses EBP, then leaves
# through `leave; ret 28`. `_start` pushes the outer call's arguments before
# calling `get` (one argument, cleaned with `add esp,4`), then calls `outer`
# with seven.
# Build: clang --target=i686-pc-windows-msvc -c calleeargs_savedframe_pe_i386.s -o s.obj &&
#   lld-link /nodefaultlib /entry:start /subsystem:console /safeseh:no
#   /out:calleeargs_savedframe_pe_i386.exe s.obj
	.intel_syntax noprefix
	.text
	.globl	_start
_start:
	push	ebx
	mov	ebx, dword ptr [esp + 8]
	mov	eax, dword ptr [esp + 12]
	push	eax
	push	-1
	push	-32768
	push	-32768
	push	eax
	push	ebx
	call	get
	add	esp, 4
	push	eax
	push	dword ptr [g]
	call	outer
	pop	ebx
	ret
	int3
get:
	mov	eax, dword ptr [esp + 4]
	mov	ax, word ptr [eax]
	ret
	int3
outer:
	push	ebp
	mov	ebp, esp
	sub	esp, 8
	mov	eax, dword ptr [ebp + 8]
	add	eax, dword ptr [ebp + 12]
	add	eax, dword ptr [ebp + 16]
	add	eax, dword ptr [ebp + 20]
	add	eax, dword ptr [ebp + 24]
	add	eax, dword ptr [ebp + 28]
	add	eax, dword ptr [ebp + 32]
	push	ebp
	mov	ebp, eax
	mov	dword ptr [g + 4], ebp
	pop	ebp
	leave
	ret	28
	.data
g:	.long 0, 0
