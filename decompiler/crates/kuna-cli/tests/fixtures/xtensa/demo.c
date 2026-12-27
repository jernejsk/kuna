/* Literals, calls, branches and a jump table of an object that no linker has seen. */
extern int ext(int,int); extern int table[]; int g;
int f(int a,int b){ int s=0; for(int i=0;i<b;i++){ if(table[i]>a) s+=ext(i,a); else s^=i; } g=s; return s; }
int sw(int x){ switch(x){case 0:return 5;case 1:return ext(1,2);case 2:return g;case 3:return 9;case 4:return ext(7,x);case 5:return table[3];} return -1;}
static int __attribute__((noinline)) loc(int x){return x*3+g;}
int h(int x){return loc(x)+1;}
