//! Shared helpers for the zetch integration tests.
//!
//! Each test file drives the real `zetch` binary (via the `CARGO_BIN_EXE_zetch`
//! path cargo provides to integration tests) and asserts on its output / the
//! files it writes, mirroring the behaviour the old python suite checked.
#![allow(dead_code)]

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::SystemTime,
};

use zetch::{Document, FileType};

/// A `Command` for the built `zetch` binary.
pub fn zetch() -> Command {
    Command::new(env!("CARGO_BIN_EXE_zetch"))
}

pub struct RunResult {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

impl RunResult {
    /// stdout + stderr combined and trimmed, as the old `cli.run` helper returned.
    pub fn combined(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
            .trim()
            .to_string()
    }
}

/// Run `zetch` with the given args and capture the result.
pub fn run(args: &[&str]) -> RunResult {
    let out = zetch()
        .args(args)
        .output()
        .expect("failed to spawn the zetch binary");
    RunResult {
        success: out.status.success(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// Run expecting success, returning trimmed stdout. Panics with the combined
/// output (and the args) on a non-zero exit.
pub fn run_ok(args: &[&str]) -> String {
    let r = run(args);
    assert!(
        r.success,
        "expected `zetch {}` to succeed, but it failed:\n{}",
        args.join(" "),
        r.combined()
    );
    r.stdout.trim().to_string()
}

/// Which frontend a parametrized test exercises.
#[derive(Clone, Copy, Debug)]
pub enum Backend {
    /// Shell out to the built `zetch` binary.
    Cli,
    /// Call the `zetch` library functions directly.
    Library,
}

/// Like [`run`] but dispatches to the chosen [`Backend`].
///
/// `args` is always the CLI-style argv (e.g. `["read", path, "a.b", "--output=json"]`); the
/// library backend interprets it and calls the equivalent public library function, so both
/// frontends run the exact same case against the same fixtures.
pub fn run_be(backend: Backend, args: &[&str]) -> RunResult {
    match backend {
        Backend::Cli => run(args),
        Backend::Library => run_library(args),
    }
}

/// [`run_be`] expecting success, returning trimmed stdout.
pub fn run_ok_be(backend: Backend, args: &[&str]) -> String {
    let r = run_be(backend, args);
    assert!(
        r.success,
        "expected `zetch {}` to succeed on the {:?} backend, but it failed:\n{}",
        args.join(" "),
        backend,
        r.combined()
    );
    r.stdout.trim().to_string()
}

fn run_library(args: &[&str]) -> RunResult {
    match library_dispatch(args) {
        Ok(stdout) => RunResult {
            success: true,
            stdout,
            stderr: String::new(),
        },
        Err(e) => RunResult {
            success: false,
            stdout: String::new(),
            stderr: format!("{e:?}"),
        },
    }
}

/// Interpret CLI-style argv and run it through the public library API.
fn library_dispatch(args: &[&str]) -> zetch::Result<String> {
    let sub = args[0];
    let file = Path::new(args[1]);

    let mut positionals: Vec<&str> = vec![];
    let mut forced_ft: Option<FileType> = None;
    let mut output_json = false;
    let mut coerce: Option<&str> = None;

    let mut i = 2;
    while i < args.len() {
        let arg = args[i];
        match arg {
            "--json" => forced_ft = Some(FileType::Json),
            "--yaml" | "--yml" => forced_ft = Some(FileType::Yaml),
            "--toml" => forced_ft = Some(FileType::Toml),
            "--output=raw" => output_json = false,
            "--output=json" => output_json = true,
            "--output" | "-o" => {
                i += 1;
                output_json = args[i] == "json";
            }
            "--coerce" => {
                i += 1;
                coerce = Some(args[i]);
            }
            _ if arg.starts_with("--coerce=") => coerce = Some(&arg["--coerce=".len()..]),
            _ => positionals.push(arg),
        }
        i += 1;
    }

    let segments: Vec<&str> = positionals[0].split('.').collect();

    let mut doc = match forced_ft {
        Some(ft) => Document::open_as(file, ft)?,
        None => Document::open(file)?,
    };

    match sub {
        "read" => {
            let value = doc.read(segments)?;
            Ok(format_read(&value, output_json))
        }
        "put" => {
            let value = coerce_value(positionals[1], coerce);
            // The typed API rejects the CLI's `-1` append shorthand, so translate a trailing
            // `-1` into the library's `push`, mirroring what the CLI does with the same path.
            if segments.last() == Some(&"-1") {
                let parent = segments.len() - 1;
                doc.push(segments[..parent].iter().copied(), value)?;
            } else {
                doc.put(segments, value)?;
            }
            doc.save()?; // dirty-aware: only writes if the put actually changed the document
            Ok(String::new())
        }
        "del" | "delete" => {
            doc.delete(segments)?;
            doc.save()?; // dirty-aware: only writes if the delete actually changed the document
            Ok(String::new())
        }
        other => panic!("library backend: unsupported subcommand '{other}'"),
    }
}

/// Mirror the CLI's `read` output formatting (raw prints strings unquoted, else json).
fn format_read(value: &serde_json::Value, output_json: bool) -> String {
    if output_json {
        serde_json::to_string(value).expect("serialize read value")
    } else {
        match value {
            serde_json::Value::String(s) => s.clone(),
            other => serde_json::to_string(other).expect("serialize read value"),
        }
    }
}

/// Mirror the CLI's `--coerce` handling for the values used in the tests (the library API takes
/// an already-typed value, so the test performs the coercion the CLI layer would).
fn coerce_value(raw: &str, coerce: Option<&str>) -> serde_json::Value {
    let trimmed = raw.trim();
    match coerce {
        None | Some("str") => serde_json::Value::String(trimmed.to_string()),
        Some("json") => serde_json::from_str(trimmed).expect("valid json put value"),
        Some("int") => {
            serde_json::json!(trimmed.parse::<f64>().expect("int put value").round() as i64)
        }
        Some("float") => serde_json::json!(trimmed.parse::<f64>().expect("float put value")),
        Some("bool") => {
            serde_json::json!(matches!(
                trimmed.to_lowercase().as_str(),
                "1" | "true" | "y"
            ))
        }
        Some(other) => panic!("library backend: unsupported coerce '{other}'"),
    }
}

/// Apply the repo's `trailing-whitespace` pre-commit (prek) hook to a string: strip per-line
/// trailing whitespace and the surrounding blank space it normalises.
///
/// zetch is format-preserving, so a delete of an inline key legitimately leaves a trailing
/// space (a `nondestructive` artifact). prek strips such spaces from the committed fixtures, so
/// the golden files on disk are already in this form — run the *actual* output through the same
/// hook before comparing it to them.
pub fn as_committed(s: &str) -> String {
    s.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// Read a fixture from `tests/data/`.
pub fn data(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("data")
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed reading {}: {e}", path.display()))
}

/// A self-cleaning temp dir with helpers to create files inside it.
pub struct TmpDir(tempfile::TempDir);

impl TmpDir {
    pub fn new() -> Self {
        TmpDir(tempfile::tempdir().expect("failed to create temp dir"))
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }

    /// Write `contents` to `name` inside the temp dir, returning the path.
    pub fn file(&self, name: &str, contents: &str) -> PathBuf {
        let p = self.0.path().join(name);
        std::fs::write(&p, contents).expect("failed to write temp file");
        p
    }
}

pub fn mtime(path: &Path) -> SystemTime {
    std::fs::metadata(path)
        .expect("failed to stat file")
        .modified()
        .expect("mtime unsupported on this platform")
}
