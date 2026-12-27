! mul: the 64-bit product of two registers, high word returned. area: 2*pi*r as floats.
! pick: a switch over halfword offsets. sum: a 64-bit sum in register pairs.
	.text
	.globl	high
	.type	high, @function
high:
	mulsr64	$r0, $r0, $r1
	move	$r0, $r1
	ret
	.size	high, .-high
	.globl	area
	.type	area, @function
area:
	fmtsr	$r0, $fs0
	fmtsr	$r1, $fs1
	fmuls	$fs0, $fs0, $fs1
	fmadds	$fs1, $fs0, $fs0
	fdivs	$fs0, $fs1, $fs0
	fmfsr	$r0, $fs0
	ret
	.size	area, .-area
	.globl	sum
	.type	sum, @function
sum:
	add64	$r0, $r0, $r2
	ret
	.size	sum, .-sum
	.globl	pick
	.type	pick, @function
pick:
	slti	$ta, $r0, 4
	beqz	$ta, .Lnone
	la	$r2, .Ltable
	lh	$r1, [$r2 + $r0 << 1]
	add	$r2, $r1, $r2
	jr	$r2
	.align	1
.Ltable:
	.half	.L0-.Ltable
	.half	.L1-.Ltable
	.half	.L2-.Ltable
	.half	.L3-.Ltable
.L0:	movi	$r0, 11
	ret
.L1:	movi	$r0, 22
	ret
.L2:	movi	$r0, 33
	ret
.L3:	movi	$r0, 44
	ret
.Lnone:	movi	$r0, -1
	ret
	.size	pick, .-pick
	.globl	probe
	.type	probe, @function
probe:
	add64 $r2,$r6,$r4
	sub64 $r4,$r8,$r2
	wext $r2,$r10,$r6
	wexti $r5,$r2,#24
	insb $r1,$r0,#0
	insb $r1,$r0,#3
	sunpkd810 $r2,$r3
	sunpkd820 $r2,$r3
	sunpkd830 $r2,$r3
	sunpkd831 $r2,$r3
	zunpkd810 $r2,$r3
	zunpkd820 $r2,$r3
	zunpkd830 $r2,$r3
	zunpkd831 $r2,$r3
	ffzmism $r2,$r4,$r5
	pkbb16 $r1,$r9,$r2
	pkbt16 $r1,$r9,$r2
	pktb16 $r1,$r9,$r2
	pktt16 $r1,$r9,$r2
	fmuls $fs1,$fs2,$fs3
	fdivs $fs1,$fs2,$fs3
	fsqrts $fs1,$fs2
	fadds $fs1,$fs2,$fs3
	fsubs $fs1,$fs2,$fs3
	fcpynss $fs1,$fs2,$fs3
	fcpyss $fs1,$fs2,$fs3
	fmadds $fs1,$fs2,$fs3
	fmsubs $fs1,$fs2,$fs3
	fcmovns $fs1,$fs2,$fs3
	fcmovzs $fs1,$fs2,$fs3
	fnmadds $fs1,$fs2,$fs3
	fnmsubs $fs1,$fs2,$fs3
	fmuls $fs1,$fs2,$fs3
	fdivs $fs1,$fs2,$fs3
	fs2d $fd1,$fs2
	fsqrts $fs1,$fs2
	fabss $fs1,$fs2
	fui2s $fs1,$fs2
	fsi2s $fs1,$fs2
	fs2ui $fs1,$fs2
	fs2si $fs1,$fs2
	fs2ui.z $fs1,$fs2
	fs2si.z $fs1,$fs2
	fcmpeqs $fs1,$fs2,$fs3
	fcmplts $fs1,$fs2,$fs3
	fcmples $fs1,$fs2,$fs3
	fcmpuns $fs1,$fs2,$fs3
	faddd $fd1,$fd2,$fd3
	fmuld $fd1,$fd2,$fd3
	fdivd $fd1,$fd2,$fd3
	fd2s $fs1,$fd2
	fsqrtd $fd1,$fd2
	fsi2d $fd1,$fs2
	fd2si.z $fs1,$fd2
	fcmpltd $fs1,$fd2,$fd3
	ret
	.size	probe, .-probe
