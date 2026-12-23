"""Random small C functions, the same ones for the same seed.

Every function is plain integer C: arithmetic, shifts, narrow types, a structure, loops,
switches, and calls of `ext1` and `ext2`, which the checker defines. With `calls` a function
also calls earlier ones. Shift counts are masked and nothing divides by a variable, so with
-fwrapv every result is defined. A `//SIG name return arguments` line stands before each.
"""
import random

PRELUDE = """typedef unsigned u32; typedef int i32; typedef unsigned long long u64; typedef long long i64;
typedef unsigned short u16; typedef short i16; typedef unsigned char u8; typedef signed char i8;
typedef struct { u32 a; i32 b; u16 c; i16 d; u8 e; i8 f; u8 g[6]; u32 h[4]; u32 pad; u64 q; } S;
u32 ext1(u32 x); u32 ext2(u32 x, u32 y);
"""
CONSTANTS = [1, 2, 3, 5, 7, 8, 10, 12, 15, 16, 24, 31, 60, 63, 64, 100, 127, 128, 255, 256, 1000, 1023, 3600, 4095,
             65535, 0x10000, 0xFF00, 0xFF0000, 0x80000000, 0xAAAAAAAA]
DIVISORS = [2, 3, 4, 5, 6, 7, 8, 10, 12, 16, 25, 60, 100, 1000, 3600]
NARROW = ["u32", "i32", "u16", "i16", "u8", "i8"]
WIDE = NARROW + ["u64", "i64"]
FIELDS = ["p->a", "p->b", "p->c", "p->d", "p->e", "p->f"]


class Function:
    def __init__(self, rng: random.Random, name: str, earlier: list[tuple[str, list[str]]]):
        self.rng, self.name, self.earlier = rng, name, earlier
        self.names: list[str] = []
        self.arguments: list[str] = []
        self.memory = self.wide = False
        self.counters = 0

    def call(self):
        """A call of an earlier function, unless that needs a structure this one has not."""
        name, arguments = self.rng.choice(self.earlier[-6:])
        if "S*" in arguments and not self.memory:
            return None
        return f"{name}({','.join('p' if t == 'S*' else f'({t}){self.name_()}' for t in arguments)})"

    def name_(self) -> str:
        return self.rng.choice(self.names)

    def field(self, store: bool = False) -> str:
        places = FIELDS + [f"p->g[{self.rng.randrange(6)}]", f"p->h[{self.name_()}&3]"]
        if store and self.wide:
            places.append("p->q")
        return self.rng.choice(places)

    def atom(self) -> str:
        roll = self.rng.random()
        if roll < 0.65:
            return self.name_()
        if roll < 0.85 or not self.memory:
            return f"{self.rng.choice(CONSTANTS)}u" if self.rng.random() < 0.5 else str(self.rng.choice(CONSTANTS[:26]))
        return self.field()

    def value(self, depth: int) -> str:
        if depth <= 0:
            return self.atom()
        rng, sub = self.rng, lambda: self.value(depth - 1)
        kinds = ["binary"] * 33 + ["divide"] * 10 + ["shift"] * 12 + ["shift by"] * 5 + ["select"] * 8 + ["cast"] * 6
        kinds += ["unary"] * 4 + ["rotate"] * 4 + ["swap"] * 3 + ["test"] * 3 + ["extern"] * 3 + ["call"] * 2 + ["count"] * 4
        kinds += ["high"] * 2 + ["atom"] * 2
        kind = rng.choice(kinds)
        if kind == "binary":
            return f"({sub()} {rng.choice('+-*&|^+-')} {sub()})"
        if kind == "divide":
            types = ["u32", "i32", "u32", "i32", "u64", "i64", "u16", "u8"] if self.wide else ["u32", "i32", "u16", "u8", "i16"]
            return f"(({rng.choice(types)}){sub()} {rng.choice('/%')} {rng.choice(DIVISORS)})"
        if kind == "shift":
            return f"(({rng.choice(['u32', 'i32'])}){sub()} {rng.choice(['<<', '>>'])} {rng.randrange(1, 31)})"
        if kind == "shift by":
            return f"((u32){sub()} {rng.choice(['<<', '>>'])} ({self.name_()}&31))"
        if kind == "select":
            return f"({self.condition(depth - 1)} ? {sub()} : {sub()})"
        if kind == "cast":
            return f"({rng.choice(WIDE if self.wide else NARROW)})({sub()})"
        if kind == "unary":
            return f"({rng.choice('~-')}{sub()})"
        if kind == "rotate":
            name, by = self.name_(), rng.randrange(1, 31)
            return f"(((u32){name}<<{by})|((u32){name}>>{32 - by}))"
        if kind == "swap":
            return f"__builtin_bswap32({sub()})"
        if kind == "test":
            return f"(u32){self.condition(depth - 1)}"
        if kind == "extern":
            return f"ext1({sub()})" if rng.random() < 0.5 else f"ext2({sub()},{sub()})"
        if kind == "call" and self.earlier:
            call = self.call()
            if call:
                return f"(u32){call}"
        if kind == "count":
            return f"__builtin_popcount({sub()})" if rng.random() < 0.5 else f"__builtin_clz((u32){sub()}|1u)"
        if kind == "high" and self.wide:
            return f"((u64)(u32){sub()}*(u32){sub()}>>{rng.choice([0, 16, 32, 33])})"
        return self.atom()

    def condition(self, depth: int) -> str:
        rng, roll = self.rng, self.rng.random()
        if roll < 0.2:
            return f"({self.atom()} & {1 << rng.randrange(31)}u)"
        if roll < 0.3 and depth > 0:
            return f"({self.condition(depth - 1)} {rng.choice(['&&', '||'])} {self.condition(depth - 1)})"
        if roll < 0.4:
            return f"(({rng.choice(['u32', 'i32'])}){self.atom()} % {rng.choice(DIVISORS[1:])} == 0)"
        cast = rng.choice(NARROW[:5])
        return f"(({cast}){self.value(depth - 1)} {rng.choice(['<', '<=', '>', '>=', '==', '!='])} ({cast}){self.value(depth - 1)})"

    def statement(self, depth: int, indent: int) -> str:
        rng, pad = self.rng, "  " * indent
        if self.earlier and rng.random() < 0.25:
            call = self.call()
            if call:
                return f"{pad}{call};\n"
        roll = rng.random()
        if roll < 0.45 or depth <= 0:
            if self.memory and rng.random() < 0.3:
                return f"{pad}{self.field(store=True)} = {self.value(2)};\n"
            target = rng.choice([name for name in self.names if not name.startswith("i_")])
            return f"{pad}{target} {rng.choice(['=', '+=', '^=', '-=', '='])} {self.value(2)};\n"
        if roll < 0.75:
            text = f"{pad}if {self.condition(1)} {{\n{self.block(depth - 1, indent + 1)}{pad}}}"
            if rng.random() < 0.5:
                text += f" else {{\n{self.block(depth - 1, indent + 1)}{pad}}}"
            return text + "\n"
        if roll < 0.88:
            self.counters += 1
            i = f"i_{self.counters}"
            head = f"{pad}for ({rng.choice(['u32', 'i32'])} {i} = 0; {i} < {rng.randrange(2, 9)}; {i}++) {{\n"
            self.names.append(i)
            body = self.block(depth - 1, indent + 1)
            self.names.remove(i)
            return f"{head}{body}{pad}}}\n"
        if roll < 0.95:
            text = f"{pad}switch ({self.name_()} & 7) {{\n"
            for case in rng.sample(range(8), rng.randrange(3, 7)):
                text += f"{pad}case {case}:\n{self.block(0, indent + 1)}" + (f"{pad}  break;\n" if rng.random() < 0.8 else "")
            return f"{text}{pad}default:\n{self.block(0, indent + 1)}{pad}}}\n"
        return f"{pad}if {self.condition(1)} return {self.value(1)};\n"

    def block(self, depth: int, indent: int) -> str:
        return "".join(self.statement(depth, indent) for _ in range(self.rng.randrange(1, 3)))

    def source(self) -> str:
        rng = self.rng
        self.wide, self.memory = rng.random() < 0.35, rng.random() < 0.45
        result = rng.choice(["u32", "i32", "u32", "i32", "u8", "i16", "u16"] + (["u64", "i64", "u64"] if self.wide else []))
        if self.wide and rng.random() < 0.7:
            self.arguments.append(rng.choice(["u64", "i64"]))
        if self.memory:
            self.arguments.append("S*")
        self.arguments += [rng.choice(["u32", "i32", "u32", "i32", "u16", "i16", "u8", "i8"]) for _ in range(rng.randrange(1, 3))]
        parameters = []
        for at, kind in enumerate(self.arguments):
            parameters.append("S*p" if kind == "S*" else f"{kind} x{at}")
            if kind != "S*":
                self.names.append(f"x{at}")
        body, size = "", rng.random()
        if size > 0.3:
            for name in ("v", "w")[: rng.randrange(1, 3)]:
                body += f"  {rng.choice(['u32', 'i32'] + (['u64'] if self.wide else []))} {name} = {self.value(1)};\n"
                self.names.append(name)
            for _ in range(rng.randrange(1, 4)):
                body += self.statement(2 if size > 0.6 else 1, 1)
        return (f"//SIG {self.name} {result} {','.join(self.arguments)}\n__attribute__((noinline)) {result} {self.name}"
                f"({', '.join(parameters)})\n{{\n{body}  return {self.value(rng.randrange(1, 4))};\n}}\n")


def program(seed: int, count: int, calls: bool = False) -> str:
    """The prelude and `count` functions, `f0` and on."""
    rng, earlier, out = random.Random(seed), [], [PRELUDE]
    for at in range(count):
        function = Function(rng, f"f{at}", earlier if calls else [])
        out.append(function.source())
        earlier.append((function.name, function.arguments))
    return "".join(out)
