//! Opt-in local renderers for diagram kinds that need an external program
//! (PlantUML, D2, exact ditaa, blockdiag, …). Off by default: documents are
//! untrusted, and enabling a tool runs it on diagram source from any
//! document you open. The safeguards:
//!
//! * no shell: the program is started directly with fixed arguments;
//! * a fresh empty working directory per diagram, removed afterwards;
//! * a minimal environment (PATH, HOME, locale, JAVA_HOME), plus
//!   PlantUML's sandbox security profile (no file or network access);
//! * a time limit (the process is killed) and an output size limit;
//! * the result must be SVG; it is shown as an image, so scripts in it never run.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_OUTPUT: usize = 32 * 1024 * 1024;

/// A diagram kind and the command that usually renders it. In arguments,
/// `{in}` is a file holding the source (otherwise it goes to stdin) and
/// `{out}` the file the SVG is written to (otherwise read from stdout).
pub struct ToolDef {
    pub kind: &'static str,
    pub label: &'static str,
    pub command: &'static str,
    /// Extension for the `{in}` file.
    pub ext: &'static str,
    /// Text put before the source (gnuplot needs its terminal set).
    pub prelude: &'static str,
}

pub const TOOLS: &[ToolDef] = &[
    ToolDef { kind: "plantuml", label: "PlantUML", command: "plantuml -tsvg -pipe -charset UTF-8", ext: "puml", prelude: "" },
    ToolDef { kind: "d2", label: "D2", command: "d2 - -", ext: "d2", prelude: "" },
    ToolDef { kind: "ditaa", label: "ditaa (exact, instead of the svgbob approximation)", command: "ditaa --svg - -", ext: "txt", prelude: "" },
    ToolDef { kind: "gnuplot", label: "gnuplot", command: "gnuplot", ext: "gp", prelude: "set terminal svg\n" },
    ToolDef { kind: "blockdiag", label: "blockdiag", command: "blockdiag -T svg -o {out} {in}", ext: "diag", prelude: "" },
    ToolDef { kind: "seqdiag", label: "seqdiag", command: "seqdiag -T svg -o {out} {in}", ext: "diag", prelude: "" },
    ToolDef { kind: "actdiag", label: "actdiag", command: "actdiag -T svg -o {out} {in}", ext: "diag", prelude: "" },
    ToolDef { kind: "nwdiag", label: "nwdiag", command: "nwdiag -T svg -o {out} {in}", ext: "diag", prelude: "" },
    ToolDef { kind: "packetdiag", label: "packetdiag", command: "packetdiag -T svg -o {out} {in}", ext: "diag", prelude: "" },
    ToolDef { kind: "rackdiag", label: "rackdiag", command: "rackdiag -T svg -o {out} {in}", ext: "diag", prelude: "" },
    ToolDef { kind: "erd", label: "erd", command: "erd -f svg", ext: "er", prelude: "" },
    ToolDef { kind: "smcat", label: "state-machine-cat", command: "smcat -T svg -o {out} {in}", ext: "smcat", prelude: "" },
    ToolDef { kind: "dbml", label: "DBML (dbml-renderer)", command: "dbml-renderer -i {in} -o {out}", ext: "dbml", prelude: "" },
    ToolDef { kind: "tikz", label: "TikZ (a wrapper that turns TikZ into SVG)", command: "", ext: "tex", prelude: "" },
    ToolDef { kind: "lilypond", label: "LilyPond", command: "", ext: "ly", prelude: "" },
    ToolDef { kind: "structurizr", label: "Structurizr", command: "", ext: "dsl", prelude: "" },
    ToolDef { kind: "wireviz", label: "WireViz", command: "", ext: "yml", prelude: "" },
    ToolDef { kind: "bpmn", label: "BPMN", command: "", ext: "bpmn", prelude: "" },
    ToolDef { kind: "umlet", label: "UMLet", command: "", ext: "uxf", prelude: "" },
    ToolDef { kind: "symbolator", label: "Symbolator", command: "", ext: "vhd", prelude: "" },
    ToolDef { kind: "a2s", label: "ASCIIToSVG", command: "", ext: "txt", prelude: "" },
    ToolDef { kind: "msc", label: "Message sequence charts (mscgen)", command: "mscgen -T svg -o {out} -i {in}", ext: "msc", prelude: "" },
    ToolDef { kind: "syntrax", label: "Syntrax", command: "", ext: "spec", prelude: "" },
];

/// A tool's saved setting.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolSetting {
    pub enabled: bool,
    /// Empty: the built-in command.
    pub command: String,
}

pub type ToolSettings = BTreeMap<String, ToolSetting>;

/// What the settings dialog shows for one kind.
#[derive(Debug, Serialize)]
pub struct ToolInfo {
    pub kind: &'static str,
    pub label: &'static str,
    pub enabled: bool,
    pub command: String,
    pub default_command: &'static str,
    /// Where the program was found on PATH, if it was.
    pub found: Option<String>,
}

pub fn def(kind: &str) -> Option<&'static ToolDef> {
    TOOLS.iter().find(|t| t.kind == kind)
}

/// The command in effect for `kind` (saved, or the built-in default).
pub fn command_for(settings: &ToolSettings, kind: &str) -> String {
    let saved = settings.get(kind).map(|s| s.command.trim()).unwrap_or("");
    if saved.is_empty() { def(kind).map(|d| d.command.to_string()).unwrap_or_default() } else { saved.to_string() }
}

pub fn enabled_kinds(settings: &ToolSettings) -> Vec<String> {
    TOOLS
        .iter()
        .filter(|t| settings.get(t.kind).is_some_and(|s| s.enabled) && !command_for(settings, t.kind).is_empty())
        .map(|t| t.kind.to_string())
        .collect()
}

pub fn infos(settings: &ToolSettings) -> Vec<ToolInfo> {
    TOOLS
        .iter()
        .map(|t| {
            let command = command_for(settings, t.kind);
            let found = split_command(&command).ok().and_then(|a| a.first().cloned()).and_then(|p| which(&p)).map(|p| p.display().to_string());
            ToolInfo {
                kind: t.kind,
                label: t.label,
                enabled: settings.get(t.kind).is_some_and(|s| s.enabled),
                command: settings.get(t.kind).map(|s| s.command.clone()).unwrap_or_default(),
                default_command: t.command,
                found,
            }
        })
        .collect()
}

/// Words separated by whitespace; "double" or 'single' quotes group words.
/// No variables, globs or other shell syntax.
pub fn split_command(s: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut in_word = false;
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                in_word = true;
            }
            (None, c) if c.is_whitespace() => {
                if in_word {
                    out.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            (None, c) => {
                cur.push(c);
                in_word = true;
            }
        }
    }
    if quote.is_some() {
        return Err("unbalanced quotes in the command".into());
    }
    if in_word {
        out.push(cur);
    }
    Ok(out)
}

/// The program's path: as given when it contains a path separator, else
/// from PATH (on Windows also with the PATHEXT extensions: `plantuml` finds
/// `plantuml.exe` or `plantuml.bat`).
pub fn which(program: &str) -> Option<PathBuf> {
    if program.contains('/') || (cfg!(windows) && program.contains('\\')) {
        let p = PathBuf::from(program);
        return p.is_file().then_some(p);
    }
    let exts = executable_extensions();
    std::env::split_paths(&std::env::var_os("PATH")?)
        .flat_map(|d| exts.iter().map(move |e| d.join(format!("{program}{e}"))))
        .find(|p| is_executable(p))
}

#[cfg(windows)]
fn executable_extensions() -> Vec<String> {
    let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    std::iter::once(String::new()).chain(pathext.split(';').filter(|e| !e.is_empty()).map(str::to_lowercase)).collect()
}

#[cfg(not(windows))]
fn executable_extensions() -> Vec<String> {
    vec![String::new()]
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    p.is_file()
}

/// Render `source` with the enabled tool for `kind`; returns SVG.
pub fn render(settings: &ToolSettings, kind: &str, source: &str) -> Result<String, String> {
    let d = def(kind).ok_or_else(|| format!("no external renderer for \"{kind}\""))?;
    if !settings.get(kind).is_some_and(|s| s.enabled) {
        return Err(format!("{} is not enabled (Edit → External renderers…)", d.label));
    }
    let argv = split_command(&command_for(settings, kind))?;
    if argv.is_empty() {
        return Err(format!("no command set for {}", d.label));
    }
    run(&argv, &format!("{}{source}", d.prelude), d.ext, TIMEOUT)
}

/// Run one diagram through `argv` in a scratch directory.
pub fn run(argv: &[String], source: &str, ext: &str, timeout: Duration) -> Result<String, String> {
    let dir = tempfile::Builder::new().prefix("docview-render-").tempdir().map_err(|e| e.to_string())?;
    let input = dir.path().join(format!("diagram.{ext}"));
    let output = dir.path().join("diagram.svg");
    let uses_in = argv.iter().any(|a| a.contains("{in}"));
    let uses_out = argv.iter().any(|a| a.contains("{out}"));
    let fill = |a: &String| a.replace("{in}", &input.to_string_lossy()).replace("{out}", &output.to_string_lossy());
    if uses_in {
        std::fs::write(&input, source).map_err(|e| e.to_string())?;
    }
    let program = which(&argv[0]).ok_or_else(|| format!("{} not found (install it, or set its full path)", argv[0]))?;

    let mut cmd = Command::new(&program);
    cmd.args(argv[1..].iter().map(fill))
        .current_dir(dir.path())
        .env_clear()
        .env("TMPDIR", dir.path())
        .env("PLANTUML_SECURITY_PROFILE", "SANDBOX")
        .stdin(if uses_in { Stdio::null() } else { Stdio::piped() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for var in ["PATH", "HOME", "LANG", "LC_ALL", "LC_CTYPE", "JAVA_HOME"] {
        if let Some(v) = std::env::var_os(var) {
            cmd.env(var, v);
        }
    }
    // "Text file busy" (ETXTBSY): a program that was just written can still
    // be open for writing in a process another thread is starting; retry.
    let mut tries = 0;
    let mut child = loop {
        match cmd.spawn() {
            Err(e) if e.raw_os_error() == Some(26) && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(25));
            }
            r => break r.map_err(|e| format!("cannot start {}: {e}", program.display()))?,
        }
    };

    let stdin = child.stdin.take().map(|mut s| {
        let text = source.to_string();
        std::thread::spawn(move || {
            let _ = s.write_all(text.as_bytes());
        })
    });
    let read = |r: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(r) = r {
                let _ = r.take(MAX_OUTPUT as u64 + 1).read_to_end(&mut buf);
            }
            buf
        })
    };
    let out = read(child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>));
    let err = read(child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>));

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{} took longer than {} s and was stopped", argv[0], timeout.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(e.to_string()),
        }
    };
    if let Some(t) = stdin {
        let _ = t.join();
    }
    let stdout = out.join().unwrap_or_default();
    let stderr = String::from_utf8_lossy(&err.join().unwrap_or_default()).into_owned();
    let svg = if uses_out { std::fs::read(&output).unwrap_or_default() } else { stdout };
    let message = || stderr.lines().filter(|l| !l.trim().is_empty()).take(6).collect::<Vec<_>>().join("\n");
    if !status.success() {
        let m = message();
        return Err(if m.is_empty() { format!("{} failed ({status})", argv[0]) } else { m });
    }
    if svg.len() > MAX_OUTPUT {
        return Err(format!("{} produced more than {} MiB", argv[0], MAX_OUTPUT >> 20));
    }
    let svg = String::from_utf8_lossy(&svg).into_owned();
    match svg.find("<svg") {
        Some(i) => Ok(svg[i..].to_string()),
        None => {
            let m = message();
            Err(if m.is_empty() { format!("{} did not produce SVG", argv[0]) } else { m })
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn script(dir: &Path, name: &str, body: &str) -> String {
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn splits_commands_without_a_shell() {
        assert_eq!(split_command("plantuml -tsvg  -pipe").unwrap(), ["plantuml", "-tsvg", "-pipe"]);
        assert_eq!(split_command("\"/opt/my tools/d2\" '-' -").unwrap(), ["/opt/my tools/d2", "-", "-"]);
        assert_eq!(split_command("a '' b").unwrap(), ["a", "", "b"]);
        assert!(split_command("a \"b").is_err());
        assert_eq!(split_command("echo $HOME; rm -rf /").unwrap(), ["echo", "$HOME;", "rm", "-rf", "/"]);
    }

    #[test]
    fn stdin_stdout_tools() {
        let d = tempfile::tempdir().unwrap();
        let tool = script(d.path(), "fake", "printf '<?xml version=\"1.0\"?>\\n<svg>'; cat; printf '</svg>'");
        assert_eq!(run(&[tool], "hello", "txt", TIMEOUT).unwrap(), "<svg>hello</svg>");
    }

    #[test]
    fn file_tools_and_a_clean_environment() {
        let d = tempfile::tempdir().unwrap();
        // Writes the input file's text and two variables into the output file.
        let tool = script(d.path(), "fake", "printf '<svg>%s|%s|%s</svg>' \"$(cat \"$2\")\" \"$PLANTUML_SECURITY_PROFILE\" \"${SECRET-unset}\" > \"$1\"");
        // SAFETY: tests in this module don't read SECRET concurrently.
        unsafe { std::env::set_var("SECRET", "leak") };
        let svg = run(&[tool, "{out}".into(), "{in}".into()], "src", "x", TIMEOUT).unwrap();
        assert_eq!(svg, "<svg>src|SANDBOX|unset</svg>");
    }

    #[test]
    fn failures_and_timeouts() {
        let d = tempfile::tempdir().unwrap();
        let bad = script(d.path(), "bad", "echo 'syntax error on line 2' >&2; exit 3");
        assert_eq!(run(&[bad], "x", "txt", TIMEOUT).unwrap_err(), "syntax error on line 2");
        let slow = script(d.path(), "slow", "sleep 5");
        let t0 = Instant::now();
        assert!(run(&[slow], "x", "txt", Duration::from_millis(300)).unwrap_err().contains("was stopped"));
        assert!(t0.elapsed() < Duration::from_secs(3));
        let text = script(d.path(), "text", "echo not svg");
        assert!(run(&[text], "x", "txt", TIMEOUT).unwrap_err().contains("did not produce SVG"));
        assert!(run(&["no-such-program-docview".into()], "x", "txt", TIMEOUT).unwrap_err().contains("not found"));
    }

    #[test]
    fn disabled_by_default() {
        let s = ToolSettings::new();
        assert!(render(&s, "plantuml", "@startuml\n@enduml").unwrap_err().contains("not enabled"));
        assert!(enabled_kinds(&s).is_empty());
        let mut s = ToolSettings::new();
        s.insert("plantuml".into(), ToolSetting { enabled: true, command: String::new() });
        s.insert("tikz".into(), ToolSetting { enabled: true, command: String::new() }); // no command: not usable
        assert_eq!(enabled_kinds(&s), ["plantuml"]);
    }
}
