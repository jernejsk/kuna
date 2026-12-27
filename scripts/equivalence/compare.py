"""Compile C for a target, decompile it, compile the printed C for this machine, and run both."""
import json
import re
import shutil
import subprocess
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class Target:
    compiler: tuple[str, ...]
    host: str  # -m32 or -m64: the width the printed C is compiled for
    big: bool = False  # big-endian: the printed C runs on an emulated PowerPC, not on this machine
    signs: bool = False  # RV64: a register holds a narrow argument extended, a 32-bit one by its sign even if unsigned


THEAD = "_".join(f"xthead{name}" for name in ("ba", "bb", "bs", "condmov", "mac", "memidx", "mempair"))
TARGETS = {
    "x64": Target(("gcc", "-O2", "-fcf-protection=none"), "-m64"),
    "x64-O0": Target(("gcc", "-O0"), "-m64"),
    "x64-Os": Target(("gcc", "-Os"), "-m64"),
    "x64-clang": Target(("clang", "-O2", "-fno-vectorize", "-fno-slp-vectorize"), "-m64"),
    "x86": Target(("gcc", "-m32", "-O2", "-fno-pic", "-mno-sse"), "-m32"),
    "arm": Target(("arm-linux-gnueabi-gcc", "-marm", "-march=armv7-a", "-O2"), "-m32"),
    "thumb": Target(("arm-linux-gnueabi-gcc", "-mthumb", "-mcpu=cortex-a7", "-O2"), "-m32"),
    "cortex-m3": Target(("arm-linux-gnueabi-gcc", "-mthumb", "-mcpu=cortex-m3", "-Os"), "-m32"),
    "aarch64": Target(("aarch64-linux-gnu-gcc", "-O2"), "-m64"),
    "aarch64-O1": Target(("aarch64-linux-gnu-gcc", "-O1"), "-m64"),
    "arc700": Target(("arc-linux-gnu-gcc", "-mcpu=arc700", "-O2", "-mno-sdata"), "-m32"),
    "arc600": Target(("arc-linux-gnu-gcc", "-mcpu=arc600", "-Os", "-mmillicode", "-mno-sdata"), "-m32"),
    "arc700-eb": Target(("arc-linux-gnu-gcc", "-EB", "-mcpu=arc700", "-O1", "-mno-sdata"), "-m32", big=True),
    "powerpc": Target(("powerpc-linux-gnu-gcc", "-O2", "-fno-pic", "-mno-sdata"), "-m32", big=True),
    "or1k": Target(("or1k-elf-gcc", "-O2"), "-m32", big=True),
    "or1k-Os": Target(("or1k-elf-gcc", "-Os", "-mcmov", "-msext", "-msfimm", "-mshftimm", "-mror"), "-m32", big=True),
    "riscv64": Target(("riscv64-linux-gnu-gcc", "-march=rv64gc", "-O2"), "-m64", signs=True),
    "riscv64-thead": Target(("riscv64-linux-gnu-gcc", "-mtune=thead-c906", f"-march=rv64gc_{THEAD}", "-O2"), "-m64", signs=True),
    "riscv32": Target(("riscv64-linux-gnu-gcc", "-march=rv32gc", "-mabi=ilp32d", "-O2"), "-m32"),
    "riscv32-thead": Target(("riscv64-linux-gnu-gcc", "-march=rv32gc_" + THEAD, "-mabi=ilp32d", "-Os"), "-m32"),
}
# What compiles and runs the C printed for a big-endian target: a byte of a word is another one here.
BIG_PREFIX, BIG_RUNNER = "powerpc-linux-gnu-", "qemu-ppc-static"
# Whole-program tricks would specialize a function for the callers it happens to have here.
SEPARATE = ("-fno-ipa-cp", "-fno-ipa-sra", "-fno-ipa-icf", "-fno-ipa-vrp")
EXTERNS = ("prototype ext1 unsigned int ext1(unsigned int x)", "prototype ext2 unsigned int ext2(unsigned int x,unsigned int y)")
SIGNATURE = re.compile(r"^//SIG (\S+) (\S+) (\S+)$", re.M)
IMAGE_READ = re.compile(r"\*\([^()]*\*\)\([^;]*\b0x40[0-9a-f]{4}\)")
SCALARS = {"unsigned char", "char", "signed char", "short", "unsigned short", "int", "unsigned int", "long", "unsigned long",
           "long long", "unsigned long long", "bool"}


def run(command, **options):
    return subprocess.run([str(part) for part in command], capture_output=True, text=True, **options)


def helpers(host: str) -> str:
    """The operators the decompiler prints as functions."""
    widest = 16 if host == "-m64" else 8
    unsigned = {1: "uint8_t", 2: "uint16_t", 4: "uint32_t", 8: "uint64_t", 16: "unsigned __int128"}
    signed = {1: "int8_t", 2: "int16_t", 4: "int32_t", 8: "int64_t", 16: "__int128"}
    top = unsigned[widest]
    holds = lambda size: next(width for width in sorted(unsigned) if width >= size)
    mask = lambda size: f"(({top})-1>>{8 * (widest - size)})"
    out = ["#include <stdint.h>\n"]
    for a in range(1, widest):
        for b in range(1, widest + 1 - a):
            out.append(f"#define CONCAT{a}{b}(a,b) (({unsigned[holds(a + b)]})((({top})(a)&{mask(a)})<<{8 * b}|(({top})(b)&{mask(b)})))\n")
    for a in range(2, widest + 1):
        for b in range(1, a):
            low, high = unsigned[holds(b)], unsigned[holds(a)]
            out.append(f"#define SUB{a}{b}(a,o) (({low})((({top})(a)>>8*(o))&{mask(b)}))\n#define ZEXT{b}{a}(a) (({high})({low})(a))\n")
            if b in signed:
                out.append(f"#define SEXT{b}{a}(a) (({high})({signed[holds(a)]})({signed[b]})(a))\n")
    for size in (1, 2, 4, 8):
        u, s = unsigned[size], signed[size]
        out.append(f"#define CARRY{size}(a,b) (__extension__({{{u} r_; __builtin_add_overflow(({u})(a),({u})(b),&r_);}}))\n")
        out.append(f"#define SCARRY{size}(a,b) (__extension__({{{s} r_; __builtin_add_overflow(({s})(a),({s})(b),&r_);}}))\n")
        out.append(f"#define SBORROW{size}(a,b) (__extension__({{{s} r_; __builtin_sub_overflow(({s})(a),({s})(b),&r_);}}))\n")
    for name, count in (("POPCOUNT", "__builtin_popcountll(v_)"), ("LZCOUNT", "(v_?__builtin_clzll(v_)-(64-w_):w_)")):
        out.append(f"#define {name}(a) (__extension__({{ __typeof__(a) a_=(a); int w_=8*(int)sizeof a_; "
                   f"uint64_t v_=(uint64_t)a_&~0ull>>64-w_; (int){count}; }}))\n")
    return "".join(out)


def parameters(name: str, code: str) -> list[str]:
    """The parameters `name` is printed with."""
    header = re.search(rf"(?m)^[\w ]+?[ *]+{name}\((.*?)\)(?: *//.*)?$", code)
    text = header[1].strip() if header else ""
    return [] if text in ("", "void") else [part.strip() for part in text.split(",")]


def open_calls(head: str, names: set[str]) -> str:
    """`head` with the declarations of the functions `names` taking any arguments."""
    return re.sub(r"(?m)^([^\n(]*\b(f\d+)\()[^;]*;", lambda m: f"{m[1]}...);" if m[2] in names else m[0], head)


def fit_calls(code: str, arity: dict[str, int]) -> str:
    """`code` with each call of a function in `arity` given as many arguments as it has.

    A surplus one is still evaluated. A missing one stays an error, `MISSING_ARGUMENT`.
    """
    out, at = [], 0
    for call in re.finditer(r"\b(f\d+)\(", code):
        name = call[1]
        if call.start() < at or name not in arity or re.fullmatch(r"\w[\w ]*[ *]+", code[: call.start()].rsplit("\n", 1)[-1]):
            continue
        depth, parts, start, end = 1, [], call.end(), call.end()
        while depth and end < len(code):
            char = code[end]
            if char in "\"'":
                end += len(re.match(r"\"(?:\\.|[^\"\\])*\"|'(?:\\.|[^'\\])*'", code[end:])[0]) - 1
            depth += (char in "([{") - (char in ")]}")
            if depth == 0 or depth == 1 and char == ",":
                parts.append(code[start:end])
                start = end + 1
            end += 1
        parts = [fit_calls(part, arity) for part in parts if part.strip()]
        kept, surplus = parts[: arity[name]], parts[arity[name]:]
        kept += ["MISSING_ARGUMENT"] * (arity[name] - len(kept))
        fitted = f"{name}({','.join(kept)})"
        if surplus:
            fitted = f"({','.join(f'(void)({part})' for part in surplus)},{fitted})"
        out.append(code[at:call.start()] + fitted)
        at = end
    return "".join(out) + code[at:]


DRIVER = r"""#include <stdbool.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <signal.h>
#include <sys/wait.h>
static u32 calls, count;
static u32 mix(u32 h, u32 v) { h ^= v; h *= 0x9E3779B1u; return h ^ h >> 15; }
/* C leaves the order of two calls in one expression open, so the record has none. */
u32 ext1(u32 x) { count++; calls += mix(7, x); return mix(x, 0x1234u); }
u32 ext2(u32 x, u32 y) { count++; calls += mix(mix(11, x), y); return mix(x, y) >> 3; }
#ifndef __x86_64__
u64 __aeabi_idivmod(i32 a, i32 b) { return b ? (u32)(a / b) | (u64)(u32)(a % b) << 32 : 0; }
u64 __aeabi_uidivmod(u32 a, u32 b) { return b ? (a / b) | (u64)(a % b) << 32 : 0; }
i32 __aeabi_idiv(i32 a, i32 b) { return b ? a / b : 0; }
u32 __aeabi_uidiv(u32 a, u32 b) { return b ? a / b : 0; }
i32 __mulsi3(i32 a, i32 b) { return a * b; }
i32 __divsi3(i32 a, i32 b) { return b ? a / b : 0; }
i32 __modsi3(i32 a, i32 b) { return b ? a % b : 0; }
u32 __udivsi3(u32 a, u32 b) { return b ? a / b : 0; }
u32 __umodsi3(u32 a, u32 b) { return b ? a % b : 0; }
u64 __umulsidi3(u32 a, u32 b) { return (u64)a * b; }
#endif
static u64 state;
static u64 next(void) { state ^= state << 13; state ^= state >> 7; state ^= state << 17; return state; }
static const u64 edges[] = {0,1,2,3,5,7,8,9,10,31,32,48,57,60,97,122,127,128,255,256,1000,0x7fff,0x8000,0xffff,0x10000,
  0x7fffffff,0x80000000u,0xfffffffeu,0xffffffffu,0xffffffffffffffffull,0x8000000000000000ull,0x123456789abcdefull,600,3600,86400};
static u64 pick(void) {
  u64 r = next();
  if (r & 3) return edges[(r >> 8) % (sizeof edges / sizeof *edges)];
  return r & 4 ? next() : (u64)(i64)(i32)(next() >> 40) - 0x800000;
}
"""


def positions(arguments: list[str], declared: list[str], words: bool) -> list[int]:
    """The place of each argument in the printed list, where `words` splits a 64-bit one in two."""
    out, at = [], 0
    for kind in arguments:
        out.append(at)
        whole = at < len(declared) and "long long" in declared[at]
        at += 2 if words and kind in ("u64", "i64") and not whole else 1
    return out


def driver(signatures, functions: dict[str, str], prelude: str, words: bool = False, big: bool = False, signs: bool = False) -> str:
    """A program that calls each function and its printed form, `K_name`, on the same inputs."""
    out = [prelude, DRIVER]
    for name, result, arguments in signatures:
        header = re.search(rf"(?m)^([\w ]+?) \*?{name}\(", functions[name])
        printed = header[1] if header and header[1] in SCALARS else result
        if re.search(rf"(?m)^[\w ]+? \*+ ?{name}\(", functions[name]) and result != "S*":
            # A pointer is a word: what stands beside it in a 64-bit result is not part of it.
            printed = "u32" if words else "u64"
        declared = parameters(name, functions[name])
        places = positions(arguments, declared, words)
        kinds = ["bool" if at < len(declared) and re.match(r"bool\b", declared[at]) else kind for at, kind in zip(places, arguments)]
        # The low word of a split argument is a `bool` of its own.
        kinds = ["bool, u32" if kind == "bool" and words and source in ("u64", "i64") else kind for kind, source in zip(kinds, arguments)]
        if big:
            kinds = ["u32, u32" if source in ("u64", "i64") and not (at < len(declared) and "long long" in declared[at]) else kind
                     for at, kind, source in zip(places, kinds, arguments)]
        if signs:
            kinds = ["i64" if kind in ("u8", "u16", "u32", "i8", "i16", "i32") else kind for kind in kinds]
        out.append(f"{result} {name}({', '.join(arguments)}); {printed} K_{name}({', '.join(kinds)});\n")
        scalars = [at for at, kind in enumerate(arguments) if kind != "S*"]
        make = "".join(f"{arguments[at]} x{at} = ({arguments[at]})pick(); " for at in scalars)
        left = ", ".join("&m" if kind == "S*" else f"x{at}" for at, kind in enumerate(arguments))
        # The caller of a `bool` parameter passes 0 or 1, for the byte the function tests.
        right = ", ".join("&o" if kind == "S*" else f"(u8)x{at} != 0" if kind == "bool" else f"(u8)x{at} != 0, (u32)((u64)x{at} >> 32)" if kind == "bool, u32" else f"(u32)((u64)x{at} >> 32), (u32)x{at}" if kind == "u32, u32" else f"(i32)x{at}" if signs and arguments[at] == "u32" else f"x{at}" for at, kind in enumerate(kinds))
        shown, values = " ".join(f"x{at}=%llx" for at in scalars), "".join(f", (u64)x{at}" for at in scalars)
        width = f"sizeof(K_{name}({right}))"
        out.append(f"""static int test_{name}(void) {{
  for (int k = 0; k < 220; k++) {{
    state = 0x9E3779B97F4A7C15ull * (k + 1); S m, o;
    for (unsigned i = 0; i < sizeof m; i++) ((u8 *)&m)[i] = pick();
    o = m; {make}
    calls = count = 0; {result} want = {name}({left}); u32 c = calls, n = count;
    calls = count = 0; {result} got = K_{name}({right});
    int value = {int(signs and result == "u32")} ? (u32)want != (u32)got : {width} == 1 ? (u8)want != (u8)got : {width} == 2 ? (u16)want != (u16)got : {width} == 4 ? (u32)want != (u32)got : want != got;
    int called = c != calls || n != count, memory = memcmp(&m, &o, sizeof m) != 0;
    if (value || called || memory) {{
      printf("{name} differs {shown} want=%llx got=%llx%s%s\\n"{values}, (u64)want, (u64)got, called ? " calls" : "", memory ? " memory" : "");
      return 1;
    }}
  }}
  return 0;
}}
""")
    rows = ",".join(f'{{"{name}",test_{name}}}' for name, _, _ in signatures)
    out.append(f"""int main(void) {{
  struct {{ const char *name; int (*test)(void); }} tests[] = {{{rows}}};
  for (unsigned i = 0; i < sizeof tests / sizeof *tests; i++) {{
    int status; fflush(stdout); pid_t child = fork();
    if (!child) {{ alarm(5); int bad = tests[i].test(); fflush(stdout); _exit(bad); }}
    waitpid(child, &status, 0);
    if (WIFSIGNALED(status)) printf("%s crashed signal %d\\n", tests[i].name, WTERMSIG(status));
    else if (!WEXITSTATUS(status)) printf("%s same\\n", tests[i].name);
  }}
  return 0;
}}
""")
    return "".join(out)


def available(target: Target) -> bool:
    needed = [target.compiler[0], *([f"{BIG_PREFIX}gcc", BIG_RUNNER] if target.big else [])]
    return all(shutil.which(tool) for tool in needed)


def check(kuna: str, source: str, target: Target, work: Path, options: list[str] = []) -> dict[str, str]:
    """What became of each function of `source`: `same`, `differs ..`, `crashed ..`, `uncompilable ..`, `missing`,
    or `unsettled`, a function printed as returning nothing whose unused result differs."""
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    (work / "source.c").write_text(source)
    signatures = [(m[1], m[2], m[3].split(",")) for m in SIGNATURE.finditer(source)]
    separate = SEPARATE if "gcc" in target.compiler[0] else ()
    built = run([*target.compiler, *separate, "-w", "-fwrapv", "-fno-tree-vectorize", "-fno-asynchronous-unwind-tables",
                 "-fno-stack-protector", "-c", work / "source.c", "-o", work / "target.o"])
    if built.returncode:
        raise RuntimeError(f"{target.compiler[0]}: {built.stderr.strip()[:400]}")
    asserted = [part for text in EXTERNS for part in ("--assert", text)]
    printed = run([kuna, "decompile-project", work / "target.o", "-o", work / "printed", *asserted, "--option", "symbolnamechars", "ident", *options])
    listing = work / "printed" / "target.o.c"
    if not listing.exists():
        raise RuntimeError(f"kuna: {printed.stderr.strip()[-400:]}")
    head, *parts = re.split(r"(?m)^// Function: (\S+) @ .*\n", listing.read_text())
    functions = dict(zip(parts[::2], parts[1::2]))
    (work / "functions.json").write_text(json.dumps(functions))
    arity = {name: len(parameters(name, code)) for name, code in functions.items() if re.fullmatch(r"f\d+", name)}
    support, usable = helpers(target.host), []
    # A register half that the machine code leaves unset prints as an unset variable. Whatever it
    # holds must not matter; an optimizer would assume of it what suits it.
    prefix = BIG_PREFIX if target.big else ""
    host = [f"{prefix}gcc", *(["-static", "-fsigned-char"] if target.big else []), target.host, "-O0", "-w", "-fwrapv", "-fno-strict-aliasing", "-ftrivial-auto-var-init=pattern"]
    printed = {name for name, _, _ in signatures if name in functions}
    results = {name: "missing" for name, _, _ in signatures if name not in functions}
    # What does not compile runs as the original, so its callers keep all its arguments.
    broken: set[str] = set()
    while printed:
        arity = {name: count for name, count in arity.items() if name not in broken}
        for declarations in (work / "printed").glob("*.h"):
            declarations.write_text(open_calls(declarations.read_text(), broken))
        for name in sorted(printed):
            code = work / "printed" / f"{name}.c"
            code.write_text(support + head + fit_calls(functions[name], arity))
            made = run([*host, "-fno-builtin", "-std=gnu2x", "-c", code, "-o", work / f"{name}.o", "-I", work / "printed"])
            if made.returncode:
                errors = [line.split("error: ")[-1] for line in made.stderr.splitlines() if "error" in line]
                results[name] = f"uncompilable {(errors or ['?'])[0][:140]}"
                broken.add(name)
        printed = {name for name in functions if name in arity and name not in broken
                   and set(re.findall(r"\b(f\d+)\(", functions[name])) & (broken & set(arity))}
    for name, _, _ in signatures:
        if name in results:
            continue
        # Data of the image, such as clang's `.Lswitch.table`, is not in the driver.
        lacks = [word for line in run([f"{prefix}nm", "-u", work / f"{name}.o"]).stdout.splitlines()
                 if (word := line.split()[-1]) not in ("ext1", "ext2") and not re.fullmatch(r"f\d+|__\w+|mem\w+|str\w+|_GLOBAL_OFFSET_TABLE_", word)]
        if lacks:
            results[name] = f"unsettled needs {lacks[0]}"
        else:
            usable.append(name)
    if not usable:
        return results
    # The printed functions call each other as K_name, and what does not compile in its original form.
    machine = "elf32ppclinux" if target.big else "elf_i386" if target.host == "-m32" else "elf_x86_64"
    renames = [f"--redefine-sym={name}=K_{name}" for name in usable]
    for step in ([f"{prefix}ld", "-m", machine, "-r", "-o", work / "all.o", *(work / f"{name}.o" for name in usable)],
                 [f"{prefix}objcopy", *renames, work / "all.o", work / "printed.o"]):
        done = run(step)
        if done.returncode:
            raise RuntimeError(done.stderr[:400])
    prelude = SIGNATURE.split(source)[0].replace("u32 ext1(u32 x); u32 ext2(u32 x, u32 y);", "")
    (work / "driver.c").write_text(driver([s for s in signatures if s[0] in usable], functions, prelude, target.host == "-m32", target.big, target.signs))
    linked = run([*host, "-no-pie", "-Wl,--unresolved-symbols=ignore-all", work / "driver.c", work / "source.c", work / "printed.o",
                  "-o", work / "driver"])
    if linked.returncode:
        raise RuntimeError(linked.stderr[:400])
    for line in run([*([BIG_RUNNER] if target.big else []), work / "driver"], timeout=900).stdout.splitlines():
        name, _, result = line.partition(" ")
        void = re.search(rf"(?m)^void {name}\(", functions.get(name, ""))
        if void and result.startswith("differs") and not result.endswith((" calls", " memory")):
            result = "unsettled" + result.removeprefix("differs")
        # What does not compile runs as the original, which a call fitted to its printed form
        # may not suit.
        called = set(re.findall(r"\b(f\d+)\(", functions.get(name, ""))) - {name}
        if result.startswith("differs") and any(results.get(other, "").startswith("uncompilable") for other in called):
            result = "unsettled" + result.removeprefix("differs")
        # A jump table that the code reads is not in the driver either.
        if result.startswith("crashed") and (IMAGE_READ.search(functions.get(name, "")) or any(results.get(other, "").endswith("reads the image") for other in called)):
            result = "unsettled reads the image"
        results[name] = result
    return results
