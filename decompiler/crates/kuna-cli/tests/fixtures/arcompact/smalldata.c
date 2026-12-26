int counter;
short state;
char flag;
int bump(int x) { counter += x; state = 3; flag ^= 1; return counter; }
extern int other;
int *where(void) { return &other; }
int take(void) { return other + counter; }
