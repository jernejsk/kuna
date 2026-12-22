#!/usr/bin/env python3
"""Generate `aifstring_le32` — a stripped Thumb ELF with strings between its
functions, one of which decodes as a routine.

No cross toolchain is needed; the ELF and its Thumb code are assembled here.
Regenerate with:

    python3 aifstring_le32.py

One R-X PT_LOAD at 0x8000 (file offset == vma - 0x8000). `.text` opens with a
Cortex-M vector table (initial SP, then the reset vector `_start`), so the image
is Thumb throughout:

  _start  bl leaf0 .. leaf21, bl namer, b .
  leafN   movs r3,#N; adds r0,r0,r3; bx lr
  namer   ldr r0,[pc,#0]; bx lr          (loads the pool word below)
  pool    .word text
  text    "mode  B A0(G) on"             (from its seventh byte on it reads as
                                          `movs r0,#0x42; adds r0,#0x41; bx r5`)
  ascii   movs r0,#0x42; adds r0,#0x41; bx lr  (nothing calls it; its bytes are
                                          the printable "B A0pG" between zeros)
  lone    movs r3,#9; adds r0,r0,r3; bx lr  (nothing calls it)

The tail of `text`, `ascii` and `lone` all open with the leaves' `movs; adds`.
"""
import os
import struct

BASE = 0x8000
TEXT = 0x8100
CODE = TEXT + 16
LEAVES = 22


def bl(at, target):
    off = target - (at + 4)
    assert -(1 << 24) <= off < (1 << 24) and off % 2 == 0
    s = (off >> 24) & 1
    i1, i2 = (off >> 23) & 1, (off >> 22) & 1
    j1, j2 = (~i1 ^ s) & 1, (~i2 ^ s) & 1
    hi = 0xF000 | (s << 10) | ((off >> 12) & 0x3FF)
    lo = 0xD000 | (j1 << 13) | (j2 << 11) | ((off >> 1) & 0x7FF)
    return [hi, lo]


def build():
    start_len = 4 * (LEAVES + 1) + 2
    leaf_at = [CODE + start_len + 6 * i for i in range(LEAVES)]
    namer = (leaf_at[-1] + 6 + 3) & ~3
    text = namer + 8
    code = []
    for t in leaf_at + [namer]:
        code += bl(CODE + 2 * len(code), t)
    code += [0xE7FE]
    for n in range(LEAVES):
        code += [0x2300 | n, 0x18C0, 0x4770]
    out = b"".join(struct.pack("<H", h) for h in code)
    out = out.ljust(namer - CODE, b"\0")
    out += struct.pack("<HHI", 0x4800, 0x4770, text)
    out += b"mode  B A0(G) on\0\0\0\0"
    ascii_at = CODE + len(out)
    out += struct.pack("<HHHH", 0x2042, 0x3041, 0x4770, 0)
    lone = CODE + len(out)
    out += struct.pack("<HHHH", 0x2309, 0x18C0, 0x4770, 0)
    labels = dict(namer=namer, text=text, tail=text + 6, ascii=ascii_at, lone=lone)
    return struct.pack("<IIII", 0x20001000, CODE | 1, 0, 0) + out, labels


def elf(text):
    shstr = b"\0.text\0.shstrtab\0"
    text_off = TEXT - BASE
    shstr_off = text_off + len(text)
    shoff = (shstr_off + len(shstr) + 3) & ~3
    ehdr = struct.pack("<16sHHIIIIIHHHHHH",
                       b"\x7fELF\x01\x01\x01" + b"\0" * 9, 2, 40, 1, CODE | 1, 52, shoff,
                       0x05000200, 52, 32, 1, 40, 3, 2)
    phdr = struct.pack("<IIIIIIII", 1, 0, BASE, BASE, text_off + len(text),
                       text_off + len(text), 5, 0x1000)
    out = bytearray(ehdr + phdr)
    out += b"\0" * (text_off - len(out)) + text + shstr
    out += b"\0" * (shoff - len(out))
    out += b"\0" * 40
    out += struct.pack("<IIIIIIIIII", 1, 1, 6, TEXT, text_off, len(text), 0, 0, 2, 0)
    out += struct.pack("<IIIIIIIIII", 7, 3, 0, 0, shstr_off, len(shstr), 0, 0, 1, 0)
    return bytes(out)


if __name__ == "__main__":
    text, labels = build()
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "aifstring_le32")
    with open(path, "wb") as f:
        f.write(elf(text))
    print(" ".join(f"{k}={v:#x}" for k, v in labels.items()))
