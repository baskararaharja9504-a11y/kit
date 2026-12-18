//! `kit doctor`: inventaris tool dan lingkungan, maksimal 20 baris.

use kit_core::budget::Out;
use kit_core::error::KitError;
use serde::Serialize;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// label, kandidat nama di PATH, argumen untuk versi
type Spec = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);

const TOOLS: &[Spec] = &[
    ("git", &["git"], &["--version"]),
    ("rustc", &["rustc"], &["--version"]),
    ("cargo", &["cargo"], &["--version"]),
    ("gcc", &["gcc"], &["--version"]),
    ("g++", &["g++"], &["--version"]),
    ("javac", &["javac"], &["-version"]),
    ("java", &["java"], &["-version"]),
    ("python", &["python3", "python"], &["--version"]),
    ("node", &["node"], &["--version"]),
    ("go", &["go"], &["version"]),
    ("php", &["php"], &["--version"]),
    ("nasm", &["nasm"], &["-v"]),
    ("pandoc", &["pandoc"], &["--version"]),
    ("soffice", &["soffice", "libreoffice"], &["--version"]),
    ("rg", &["rg"], &["--version"]),
];

#[derive(Serialize)]
struct ToolInfo {
    name: &'static str,
    found: bool,
    version: Option<String>,
}

#[derive(Serialize)]
struct Report {
    kit: &'static str,
    os: &'static str,
    arch: &'static str,
    cwd_writable: bool,
    tools: Vec<ToolInfo>,
}

pub fn run(out: &mut Out, json: bool) -> Result<(), KitError> {
    let report = Report {
        kit: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        cwd_writable: cwd_writable(),
        tools: probe_all(),
    };
    if json {
        let s = serde_json::to_string(&report).map_err(|e| KitError::internal(e.to_string()))?;
        out.line(s);
        return Ok(());
    }
    out.line(format!("kit {} {}/{}", report.kit, report.os, report.arch));
    out.line(format!(
        "cwd-writable {}",
        if report.cwd_writable { "yes" } else { "no" }
    ));
    for t in &report.tools {
        if t.found {
            match &t.version {
                Some(v) => out.line(format!("{} {}", t.name, v)),
                None => out.line(format!("{} ok", t.name)),
            }
        } else {
            out.line(format!("{} -", t.name));
        }
    }
    Ok(())
}

fn probe_all() -> Vec<ToolInfo> {
    thread::scope(|s| {
        let handles: Vec<_> = TOOLS
            .iter()
            .map(|&(name, cands, args)| (name, s.spawn(move || probe(name, cands, args))))
            .collect();
        handles
            .into_iter()
            .map(|(name, h)| {
                h.join().unwrap_or(ToolInfo {
                    name,
                    found: false,
                    version: None,
                })
            })
            .collect()
    })
}

fn probe(name: &'static str, cands: &[&str], args: &[&str]) -> ToolInfo {
    for c in cands {
        if let Some(path) = find_on_path(c) {
            return ToolInfo {
                name,
                found: true,
                version: version_of(&path, args),
            };
        }
    }
    ToolInfo {
        name,
        found: false,
        version: None,
    }
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into())
            .split(';')
            .map(str::to_string)
            .collect()
    } else {
        vec![String::new()]
    };
    for dir in std::env::split_paths(&paths) {
        for ext in &exts {
            let p = dir.join(format!("{name}{ext}"));
            if is_executable(&p) {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(p)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    fs::metadata(p).map(|m| m.is_file()).unwrap_or(false)
}

fn version_of(path: &Path, args: &[&str]) -> Option<String> {
    let mut child = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut text = String::new();
    if let Some(mut o) = child.stdout.take() {
        let _ = o.read_to_string(&mut text);
    }
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut text);
    }
    parse_version(&text)
}

/// Ambil token pertama yang mirip nomor versi dari baris pertama yang relevan.
fn parse_version(text: &str) -> Option<String> {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("Picked up"))?;
    for tok in line.split_whitespace() {
        let t = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        let t = t
            .strip_prefix("go")
            .or_else(|| t.strip_prefix('v'))
            .unwrap_or(t);
        if t.starts_with(|c: char| c.is_ascii_digit()) && t.contains('.') {
            return Some(t.chars().take(24).collect());
        }
    }
    None
}

fn cwd_writable() -> bool {
    let name = format!(".kit-write-test-{}", std::process::id());
    let ok = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&name)
        .is_ok();
    if ok {
        let _ = fs::remove_file(&name);
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_version_lines() {
        assert_eq!(
            parse_version("cargo 1.97.0 (c980f4866 2026-06-30)").as_deref(),
            Some("1.97.0")
        );
        assert_eq!(
            parse_version("go version go1.22.1 linux/amd64").as_deref(),
            Some("1.22.1")
        );
        assert_eq!(parse_version("v22.1.0").as_deref(), Some("22.1.0"));
        assert_eq!(
            parse_version("NASM version 2.16.01 compiled on Jan  1 2024").as_deref(),
            Some("2.16.01")
        );
        assert_eq!(
            parse_version("git version 2.39.2").as_deref(),
            Some("2.39.2")
        );
    }

    #[test]
    fn skips_java_tool_options_banner() {
        let t = "Picked up JAVA_TOOL_OPTIONS: -Dx=1\nopenjdk version \"17.0.9\" 2023-10-17\n";
        assert_eq!(parse_version(t).as_deref(), Some("17.0.9"));
    }

    #[test]
    fn no_version_gives_none() {
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("no digits here"), None);
    }

    #[test]
    fn missing_tool_is_not_found() {
        assert!(find_on_path("definitely-not-a-real-tool-xyz").is_none());
    }
}
