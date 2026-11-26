#!/usr/bin/env python3
"""Compare docview's RST renderer with docutils on a list of files.

    cargo build --release -p docview-rst --example rst2html
    python3 -I crates/rst/scripts/compare_docutils.py FILELIST [--show N]

For every file: our HTML (target/release/examples/rst2html) vs docutils'
html5 writer. Reports panics/timeouts, how similar the visible text is
(word-level), and differences in structural element counts. docutils' own
error output (system messages) is excluded from its side.
"""
import difflib
import subprocess
import sys
from collections import Counter
from html.parser import HTMLParser
from pathlib import Path

import docutils.core

BIN = Path(__file__).resolve().parents[3] / "target/release/examples/rst2html"
COUNTED = {"h1", "h2", "h3", "h4", "h5", "h6", "li", "table", "pre", "img", "dt"}


class Extract(HTMLParser):
    """Visible words and element counts, skipping docutils system messages
    and our 'unsupported' badges."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.text, self.counts, self.skip = [], Counter(), 0
        self.stack = []

    def handle_starttag(self, tag, attrs):
        cls = dict(attrs).get("class") or ""
        skipping = self.skip or "system-message" in cls or "vw-badge" in cls
        if tag in ("br", "img", "hr", "col", "meta", "input"):
            if tag == "img" and not skipping:
                self.counts["img"] += 1
            return
        self.stack.append(skipping and not self.skip)
        if skipping and not self.skip:
            self.skip = len(self.stack)
        if not self.skip:
            if tag in COUNTED:
                self.counts[tag] += 1
            if tag == "a" and dict(attrs).get("href"):
                self.counts["a[href]"] += 1

    def handle_endtag(self, tag):
        if tag in ("br", "img", "hr", "col", "meta", "input") or not self.stack:
            return
        if tag in ("p", "li", "td", "th", "dt", "dd", "pre", "div", "h1", "h2", "h3", "h4", "h5", "h6") and not self.skip:
            self.text.append(" ")
        self.stack.pop()
        if self.skip and len(self.stack) < self.skip:
            self.skip = 0

    def handle_data(self, data):
        # Adjacent text (e.g. syntax-highlighting spans) joins into words.
        if not self.skip:
            self.text.append(data)

    @property
    def words(self):
        return "".join(self.text).split()


def extract(html):
    e = Extract()
    e.feed(html)
    return e.words, e.counts


def docutils_html(path):
    src = Path(path).read_text(encoding="utf-8", errors="replace")
    parts = docutils.core.publish_parts(
        src,
        source_path=str(path),
        writer_name="html5",
        settings_overrides={
            "report_level": 5,
            "halt_level": 5,
            "_disable_config": True,
            "file_insertion_enabled": True,
            "raw_enabled": True,
            "warning_stream": False,
            "traceback": True,
        },
    )
    return parts["html_body"]


def main():
    files = [l.strip() for l in open(sys.argv[1]) if l.strip()]
    show = int(sys.argv[sys.argv.index("--show") + 1]) if "--show" in sys.argv else 8
    results, crashes, timeouts, ref_errors = [], [], [], 0
    count_diffs = Counter()
    for f in files:
        try:
            ours = subprocess.run([BIN, f], capture_output=True, timeout=10, text=True, errors="replace")
        except subprocess.TimeoutExpired:
            timeouts.append(f)
            continue
        if ours.returncode != 0:
            crashes.append((f, ours.stderr.strip().splitlines()[-1:] or ["?"]))
            continue
        try:
            ref = docutils_html(f)
        except Exception:
            ref_errors += 1
            continue
        ow, oc = extract(ours.stdout)
        rw, rc = extract(ref)
        ratio = difflib.SequenceMatcher(None, rw, ow, autojunk=False).ratio() if (rw or ow) else 1.0
        for k in set(oc) | set(rc):
            if oc[k] != rc[k]:
                count_diffs[k] += 1
        results.append((ratio, f, oc, rc))

    n = len(results)
    print(f"files {len(files)}: compared {n}, crashes {len(crashes)}, timeouts {len(timeouts)}, docutils failed {ref_errors}")
    for f, msg in crashes[:10]:
        print(f"  CRASH {f}: {msg[0]}")
    for f in timeouts[:10]:
        print(f"  TIMEOUT {f}")
    if not n:
        return
    ratios = sorted(r[0] for r in results)
    print(f"text similarity: mean {sum(ratios) / n:.3f}, median {ratios[n // 2]:.3f}, "
          f">=0.99: {sum(r >= 0.99 for r in ratios)}, >=0.95: {sum(r >= 0.95 for r in ratios)}, <0.90: {sum(r < 0.90 for r in ratios)}")
    print("files whose element counts differ, by element:", dict(count_diffs.most_common()))
    print("\nlowest similarity:")
    for ratio, f, oc, rc in sorted(results)[:show]:
        diff = {k: (rc[k], oc[k]) for k in sorted(set(oc) | set(rc)) if oc[k] != rc[k]}
        print(f"  {ratio:.3f} {f}  (docutils, ours): {diff}")


if __name__ == "__main__":
    main()
