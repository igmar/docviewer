//! Stable-Rust fuzzing: deterministic random documents built from RST
//! fragments plus mutations, and pathological inputs. Every input must
//! render without panicking and within a time budget.

use docview_rst::{Options, Resolver, render};
use std::time::{Duration, Instant};

/// xorshift64*: deterministic, no dependencies.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

const FRAGMENTS: &[&str] = &[
    "Title\n=====\n", "=====\nTitle\n=====\n", "Sub\n---\n", "Para *em* **strong** ``lit`` `ref`_ word_ anon__.\n",
    "- a\n- b\n\n  - nested\n", "1. one\n2. two\n#. auto\n", "(a) x\n(b) y\n", "Term\n   Def.\n", ":field: value\n   more\n",
    "-a  opt\n--long=X  desc\n", "| line\n|   indented\n", ">>> x = 1\n1\n", "Text::\n\n    literal\n\n", "::\n\n> quoted\n",
    "+---+---+\n| a | b |\n+===+===+\n| c | d |\n+---+---+\n", "===  ===\n a    b\n===  ===\n 1    2\n===  ===\n",
    ".. note:: Note *text*.\n", ".. code-block:: rust\n   :linenos:\n\n   fn x() {}\n", ".. image:: a.png\n   :width: 10\n",
    ".. figure:: b.png\n\n   Caption.\n\n   Legend.\n", ".. _target:\n", ".. _ext: https://example.com\n", "__ https://anon\n",
    ".. [1] Footnote.\n", ".. [#] Auto.\n", ".. [*] Sym.\n", ".. [CIT] Cite.\n", "Ref [1]_ [#]_ [*]_ [CIT]_ |sub|.\n",
    ".. |sub| replace:: *s*\n", ".. |u| unicode:: U+2122\n", ".. contents::\n", ".. sectnum::\n", ".. math::\n\n   x^2\n",
    ".. wavedrom::\n\n   { signal: [] }\n", ".. csv-table:: T\n   :header: a, b\n\n   1, \"2, 3\"\n",
    ".. list-table::\n   :header-rows: 1\n\n   * - a\n     - b\n   * - c\n     - d\n", ".. include:: other.rst\n",
    ".. include:: self.rst\n", ".. raw:: html\n\n   <b>x</b>\n", ".. role:: r\n", ":r:`x` :math:`a` :sub:`b` :bogus:`c`\n",
    ".. py:function:: f(x)\n\n   Doc.\n", ".. bogus::\n   stuff\n", ".. comment\n   more\n", "    quote\n\n    -- attr\n",
    "----\n", "\n\n", "`unterminated *also **too ``x", "\\*escaped\\* \\\n", ".. |img| image:: x.png\n", "|img|_\n",
];

const CHARS: &[char] = &['*', '`', '_', ':', '|', '[', ']', '<', '>', '\\', '-', '=', '+', '#', '.', ' ', '\n', '\t', 'a', 'é', '\u{feff}'];

/// Resolves `other.rst` and `self.rst` (an include cycle).
struct Files;

impl Resolver for Files {
    fn read(&self, _from: Option<&str>, path: &str) -> Result<(String, String), String> {
        match path {
            "other.rst" => Ok(("other.rst".into(), "Other\n-----\n\nFrom other. [#]_\n\n.. include:: other.rst\n".into())),
            "self.rst" => Ok(("self.rst".into(), ".. include:: self.rst\n".into())),
            _ => Err("not found".into()),
        }
    }
}

fn check(src: &str, budget: Duration) {
    let sanitize = |h: &str| h.to_string();
    let opts = Options { resolver: Some(&Files), sanitize_html: Some(&sanitize) };
    let t0 = Instant::now();
    let _ = render(src, &opts);
    let took = t0.elapsed();
    if took > Duration::from_millis(500) {
        eprintln!("slow: {took:?} for {} bytes starting {:?}", src.len(), &src[..src.len().min(40)]);
    }
    assert!(took < budget, "took {took:?} on input of {} bytes: {:?}", src.len(), &src[..src.len().min(200)]);
}

#[test]
fn random_documents() {
    let mut rng = Rng(0x5eed_1234_abcd_0042);
    for _ in 0..1500 {
        let mut doc = String::new();
        for _ in 0..rng.below(12) + 1 {
            doc.push_str(FRAGMENTS[rng.below(FRAGMENTS.len())]);
            if rng.below(3) == 0 {
                doc.push('\n');
            }
        }
        let mut chars: Vec<char> = doc.chars().collect();
        for _ in 0..rng.below(8) {
            if chars.is_empty() {
                break;
            }
            let at = rng.below(chars.len());
            match rng.below(4) {
                0 => {
                    chars.remove(at);
                }
                1 => chars.insert(at, CHARS[rng.below(CHARS.len())]),
                2 => chars.splice(at..at, "   ".chars()).for_each(drop),
                _ => chars.truncate(at),
            }
        }
        let doc: String = chars.into_iter().collect();
        check(&doc, Duration::from_secs(2));
    }
}

#[test]
fn pathological_inputs() {
    // Deep nesting (capped by the parser).
    let deep: String = (0..400).map(|i| format!("{}- item\n\n", "  ".repeat(i))).collect();
    check(&deep, Duration::from_secs(5));
    let quotes: String = (0..300).map(|i| format!("{}quote\n\n", " ".repeat(i + 1))).collect();
    check(&quotes, Duration::from_secs(5));
    // Long lines with many unterminated start-strings.
    check(&"`a *b **c ``d |e [f ".repeat(2000), Duration::from_secs(5));
    check(&"*".repeat(20_000), Duration::from_secs(5));
    check(&"a_ ".repeat(10_000), Duration::from_secs(5));
    // A large grid table.
    let mut grid = String::from("+---+---+\n");
    for _ in 0..2000 {
        grid.push_str("| a | b |\n+---+---+\n");
    }
    check(&grid, Duration::from_secs(5));
    // Many footnotes and references.
    let mut notes = String::new();
    for i in 0..2000 {
        notes.push_str(&format!("Ref [#]_ and [{i}]_.\n\n.. [#] auto\n.. [{i}] manual\n\n"));
    }
    check(&notes, Duration::from_secs(5));
}
