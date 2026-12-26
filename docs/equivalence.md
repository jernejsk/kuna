# Does the printed C do what the machine code does?

`scripts/equivalence` finds decompilations that read well and compute something else. It
writes random C functions, compiles them for each target, decompiles the object files,
compiles the printed C for this machine, and runs the original and the printed function on
the same inputs. The result, the memory behind the pointer argument and the calls of two
external functions are compared. Only code the tool generated is executed.

```sh
make binaries specs
python3 -m scripts.equivalence --seeds 1-4 --functions 100 --calls
```

```text
x64         same 400
aarch64     same 398  differs 1  uncompilable 1
seed 3 f41 aarch64: differs x0=39 x1=ff want=8f got=ff8f
seed 2 f12 aarch64: uncompilable 'MISSING_ARGUMENT' undeclared
```

| Result | Meaning |
|---|---|
| `same` | Equal on all 220 inputs |
| `differs` | Another result, other memory (`memory`) or other calls (`calls`). The exit status is 1 |
| `crashed` | The printed function ended with a signal or ran for 5 seconds |
| `uncompilable` | The printed C does not compile. `MISSING_ARGUMENT` stands for an argument a call lost. The others call its original, with all the arguments they print |
| `unsettled` | Printed as returning nothing, and only the result differs, or the code reads the program's own data |

`--show f41` prints the source and every target's C of a function. `--calls` lets the
functions call each other, which gcc uses to keep values in registers a call normally
destroys. `--targets x64,arm` picks targets; one whose compiler is not installed is
skipped with a note. `--option name=value` passes an option to Kuna, `--source FILE`
checks a file of your own that is written as `scripts/equivalence/generate.py` writes one,
and `--work DIR` keeps all files. The 32-bit targets need `gcc -m32`, and
a big-endian one `powerpc-linux-gnu-gcc` and `qemu-ppc-static`, which run its C.

A seed always gives the same functions, so a finding is named by its seed, target and
function. Cut it down to a few lines and pin it with a test that fails before the fix.
Equal results are strong evidence and no proof: the generator writes integer code with
small loops and one structure, and no floating point, recursion or library calls.

The printed C is compiled without optimization, with a pattern in unset variables: a register
half that the machine code leaves unset prints as one, and only what depends on it differs.
It needs helpers for operators such as `CONCAT44` and `SUB168`. Reads of data
that a listing only declares, such as a switch table that was not recovered, have no
bytes, and count as `crashed`. The checker is not part of CI. Run it after a change to
calls, types, arithmetic or structuring. `scripts/tests/test_equivalence.py` tests the
tool itself.
