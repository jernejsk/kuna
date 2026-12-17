/* (kuna callrettype) A call result stored through itself.  pick hands back a
 * pointer into an array of pointers (`long **`); head stores the result into
 * its own first two words, the empty list head `h->next = h->prev = h`.
 * Auditing pick's stated return in head asked for the same statement again
 * through the stored value, without end (stack overflow in decompile-all).
 *
 *   aarch64-linux-gnu-gcc -O2 -nostdlib -static -fno-pie -no-pie \
 *     -Wl,--build-id=none -o callretself_aarch64 callretself_aarch64.c
 */
long **pool;

__attribute__((noinline)) long **pick(unsigned long n)
{
	long **p = pool;
	pool = p + n;
	if (n > 2) {
		*p[1] += 1;
		p[0] = p[1];
	}
	return p;
}

__attribute__((noinline)) void *head(unsigned long n)
{
	void **h = (void **)pick(n);
	h[0] = h;
	h[1] = h;
	return h;
}

void _start(void)
{
	head(3);
	for (;;)
		;
}
