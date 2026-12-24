import contextlib
import io
import re
import shutil
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from scripts.equivalence import __main__ as cli
from scripts.equivalence import compare, generate


class Generate(unittest.TestCase):
    def test_a_seed_always_gives_the_same_program(self):
        self.assertEqual(generate.program(5, 20, True), generate.program(5, 20, True))
        self.assertNotEqual(generate.program(5, 20), generate.program(6, 20))

    def test_every_function_has_a_signature_line(self):
        source = generate.program(1, 25)
        names = [m[1] for m in compare.SIGNATURE.finditer(source)]
        self.assertEqual(names, [f"f{n}" for n in range(25)])

    @unittest.skipUnless(shutil.which("gcc"), "no gcc")
    def test_the_programs_compile(self):
        with tempfile.TemporaryDirectory() as work:
            for seed in range(6):
                path = Path(work, "program.c")
                path.write_text(generate.program(seed, 40, seed % 2 == 1))
                done = compare.run(["gcc", "-w", "-fsyntax-only", path])
                self.assertEqual(done.returncode, 0, done.stderr)


class FitCalls(unittest.TestCase):
    def fit(self, text):
        return compare.fit_calls(text, {"f0": 0, "f1": 1, "f2": 2})

    def test_a_surplus_argument_is_evaluated(self):
        self.assertEqual(self.fit("  v = f1(a,ext1(b));"), "  v = ((void)(ext1(b)),f1(a));")
        self.assertEqual(self.fit("  f0(a);"), "  ((void)(a),f0());")

    def test_a_missing_argument_does_not_compile(self):
        self.assertEqual(self.fit("  f2(a);"), "  f2(a,MISSING_ARGUMENT);")

    def test_nested_calls_strings_and_headers(self):
        self.assertEqual(self.fit('  f2(f1(1,2),")");'), '  f2(((void)(2),f1(1)),")");')
        self.assertEqual(self.fit("int f1(int a0,int a1)\n{\n  return f9(1);\n}"), "int f1(int a0,int a1)\n{\n  return f9(1);\n}")
        self.assertEqual(self.fit("void * f1(void *a0,int a1)\n{\n}"), "void * f1(void *a0,int a1)\n{\n}")


class Parameters(unittest.TestCase):
    def test_a_printed_header(self):
        self.assertEqual(compare.parameters("f1", "int f1(int a0,bool a1) // ternary\n{\n}"), ["int a0", "bool a1"])
        self.assertEqual(compare.parameters("f1", "void * f1(void *a0,int a1)\n{\n}"), ["void *a0", "int a1"])
        self.assertEqual(compare.parameters("f1", "void f1(void)\n{\n}"), [])

    def test_a_64_bit_argument_printed_as_two_words(self):
        split = ["unsigned int a0", "unsigned int a1", "bool a2"]
        self.assertEqual(compare.positions(["u64", "u8"], split, True), [0, 2])
        self.assertEqual(compare.positions(["u64", "u8"], ["unsigned long long a0", "bool a1"], True), [0, 1])
        self.assertEqual(compare.positions(["u64", "u8"], ["unsigned long a0", "bool a1"], False), [0, 1])


@unittest.skipUnless(shutil.which("gcc"), "no gcc")
class Check(unittest.TestCase):
    SOURCE = generate.PRELUDE + (
        "//SIG f0 u32 u32\nu32 f0(u32 x0)\n{\n  return x0 / 3;\n}\n"
        "//SIG f1 i32 i32,u8\ni32 f1(i32 x0, u8 x1)\n{\n  return x1 ? (i32)ext1(x0) : -1;\n}\n")

    def check(self, *printed):
        """What the checker says of `printed`, handed out by a stand-in for kuna."""
        with tempfile.TemporaryDirectory() as work:
            stand_in = Path(work, "kuna")
            listing = "unsigned ext1(unsigned);\n" + "".join(f"// Function: f{n} @ 0x0\n{code}\n" for n, code in enumerate(printed))
            Path(work, "listing").write_text(listing)
            stand_in.write_text(f'#!/bin/sh\nmkdir -p "$4" && cp "{work}/listing" "$4/target.o.c"\n')
            stand_in.chmod(0o755)
            return compare.check(str(stand_in), self.SOURCE, compare.TARGETS["x64"], Path(work, "run"))

    def test_equal_and_different_functions(self):
        got = self.check("unsigned int f0(unsigned int a0)\n{\n  return a0 / 3;\n}",
                         "int f1(int a0,bool a1)\n{\n  return a1 ? ext1(a0) : -1;\n}")
        self.assertEqual(got, {"f0": "same", "f1": "same"})
        got = self.check("unsigned int f0(int a0)\n{\n  return a0 / 3;\n}",
                         "int f1(int a0,bool a1)\n{\n  return a1 ? ext1(a0 + 1) : -1;\n}")
        self.assertTrue(got["f0"].startswith("differs "), got)
        self.assertTrue(got["f1"].startswith("differs ") and got["f1"].endswith(" calls"), got)

    def test_code_that_does_not_compile_or_ends_badly(self):
        got = self.check("unsigned int f0(unsigned int a0)\n{\n  return a9;\n}",
                         "int f1(int a0,bool a1)\n{\n  return *(int *)0;\n}")
        self.assertTrue(got["f0"].startswith("uncompilable ") and "a9" in got["f0"], got)
        self.assertTrue(got["f1"].startswith("crashed "), got)

    def test_a_helper_calls_its_operand_once(self):
        got = self.check("unsigned int f0(unsigned int a0)\n{\n  return a0 / 3;\n}",
                         "int f1(int a0,bool a1)\n{\n  return a1 ? CARRY4(ext1(a0),0) + ext1(a0) : -1;\n}")
        self.assertTrue(got["f1"].startswith("differs ") and " calls" in got["f1"], got)
        self.assertEqual(compare.helpers("-m64").count("#define CARRY4(a,b) (__extension__"), 1)

    def test_an_unset_variable_counts_where_it_matters(self):
        got = self.check("unsigned int f0(unsigned int a0)\n{\n  unsigned int v1;\n  return (a0 / 3) + (v1 & 0xffffff00 | 5) * 0;\n}",
                         "int f1(int a0,bool a1)\n{\n  int v1;\n  return a1 ? v1 : -1;\n}")
        self.assertEqual(got["f0"], "same")
        self.assertTrue(got["f1"].startswith("differs "), got)

    def test_helpers_of_sixteen_bytes(self):
        got = self.check("unsigned int f0(unsigned int a0)\n{\n"
                         "  return SUB168(ZEXT816(0xaaaaaaaaaaaaaaab) * ZEXT816((unsigned long)a0),8) >> 1;\n}",
                         "int f1(int a0,bool a1)\n{\n  return a1 ? ext1(a0) : -1;\n}")
        self.assertEqual(got["f0"], "same")


class Cli(unittest.TestCase):
    def test_seed_lists(self):
        self.assertEqual(cli.seeds("1,5,9-11"), [1, 5, 9, 10, 11])

    def test_a_difference_is_the_exit_status(self):
        for result, status in (("same", 0), ("differs x0=1", 1), ("uncompilable x", 0)):
            out = io.StringIO()
            with mock.patch.object(compare, "check", return_value={"f0": result}), \
                    mock.patch.object(compare, "available", return_value=True), contextlib.redirect_stdout(out):
                self.assertEqual(cli.main(["--targets", "x64", "--functions", "1"]), status)
            self.assertTrue(re.match(r"x64 +" + result.split()[0] + " 1", out.getvalue()), out.getvalue())

    def test_a_function_that_does_not_compile_takes_any_arguments(self):
        head = "int f7(void);\nunsigned int f8(void *a0,int a1);\nstruct s { int (*f7)(void); };\n"
        self.assertEqual(compare.open_calls(head, {"f7"}).splitlines()[:2], ["int f7(...);", "unsigned int f8(void *a0,int a1);"])
        self.assertEqual(compare.open_calls(head, set()), head)


if __name__ == "__main__":
    unittest.main()
