#!/usr/bin/env python3
"""Generate ~5 MB stress documents in AsciiDoc, RST and Markdown.

    python3 -I tests/stress/generate.py OUTDIR [MEGABYTES]

Content is deterministic and mixes the common constructs: nested sections,
paragraphs with inline markup, lists, tables, code blocks and a few
diagrams, so the large-file test exercises the whole pipeline.
"""
import random
import sys
from pathlib import Path

WORDS = ("clock signal register timing bus address data latch strobe cycle "
         "refresh row column bank burst write read enable reset vector").split()


def sentence(rng):
    return " ".join(rng.choice(WORDS) for _ in range(rng.randint(8, 18))).capitalize() + "."


def para(rng, em, strong, code):
    s = [sentence(rng) for _ in range(rng.randint(3, 6))]
    s[0] = s[0].replace(" ", f" {em('timing')} ", 1)
    s[-1] = s[-1].replace(" ", f" {strong('note')} {code('R#17')} ", 1)
    return " ".join(s)


def build(fmt, target_bytes):
    rng = random.Random(42)
    out = []
    size = 0

    def add(s):
        nonlocal size
        out.append(s)
        size += len(s) + 1

    if fmt == "adoc":
        em, strong, code = (lambda w: f"_{w}_"), (lambda w: f"*{w}*"), (lambda w: f"`{w}`")
        add("= Stress test (AsciiDoc)\n:toc:\n")
    elif fmt == "rst":
        em, strong, code = (lambda w: f"*{w}*"), (lambda w: f"**{w}**"), (lambda w: f"``{w}``")
        add("==================\nStress test (RST)\n==================\n\n.. contents::\n")
    else:
        em, strong, code = (lambda w: f"*{w}*"), (lambda w: f"**{w}**"), (lambda w: f"`{w}`")
        add("# Stress test (Markdown)\n")

    chapter = 0
    while size < target_bytes:
        chapter += 1
        title = f"Chapter {chapter}"
        add({"adoc": f"== {title}\n", "rst": f"{title}\n{'=' * len(title)}\n", "md": f"## {title}\n"}[fmt])
        for sec in range(1, 4):
            st = f"Section {chapter}.{sec}"
            add({"adoc": f"=== {st}\n", "rst": f"{st}\n{'-' * len(st)}\n", "md": f"### {st}\n"}[fmt])
            for _ in range(3):
                add(para(rng, em, strong, code) + "\n")
            items = [sentence(rng) for _ in range(4)]
            add("\n".join(("* " if fmt != "rst" else "- ") + i for i in items) + "\n")
            rows = [(rng.choice(WORDS), rng.randint(1, 64), sentence(rng)) for _ in range(5)]
            if fmt == "adoc":
                add('[cols="1,1,4",options="header"]\n|===\n|Signal |Width |Notes\n'
                    + "".join(f"|{a} |{b} |{c}\n" for a, b, c in rows) + "|===\n")
            elif fmt == "rst":
                add(".. list-table::\n   :header-rows: 1\n\n   * - Signal\n     - Width\n     - Notes\n"
                    + "".join(f"   * - {a}\n     - {b}\n     - {c}\n" for a, b, c in rows))
            else:
                add("| Signal | Width | Notes |\n|---|---|---|\n" + "".join(f"| {a} | {b} | {c} |\n" for a, b, c in rows))
            code_body = "\n".join(f"  q{i} <= d{i}; // {rng.choice(WORDS)}" for i in range(8))
            body = f"always @(posedge clk) begin\n{code_body}\nend"
            if fmt == "adoc":
                add(f"[source,verilog]\n----\n{body}\n----\n")
            elif fmt == "rst":
                add(".. code-block:: verilog\n\n" + "\n".join("   " + l for l in body.splitlines()) + "\n")
            else:
                add(f"```verilog\n{body}\n```\n")
        if chapter % 25 == 1:
            wave = "{ signal: [ { name: 'clk', wave: 'p....' }, { name: 'en', wave: '01..0' } ] }"
            add({"adoc": f"[wavedrom]\n....\n{wave}\n....\n",
                 "rst": f".. wavedrom::\n\n   {wave}\n",
                 "md": f"```wavedrom\n{wave}\n```\n"}[fmt])
    return "\n".join(out)


def main():
    outdir = Path(sys.argv[1])
    mb = float(sys.argv[2]) if len(sys.argv) > 2 else 5
    outdir.mkdir(parents=True, exist_ok=True)
    for fmt, ext in (("adoc", "adoc"), ("rst", "rst"), ("md", "md")):
        text = build(fmt, int(mb * 1024 * 1024))
        (outdir / f"stress.{ext}").write_text(text)
        print(f"{outdir / f'stress.{ext}'}: {len(text) / 1048576:.1f} MiB")


if __name__ == "__main__":
    main()
