//! Mencetak HTML ke PDF dengan Chrome/Chromium/Edge yang sudah ada di komputer, lewat command
//! line (`--print-to-pdf`). Tidak ada kode jaringan di sini: browser hanya dijalankan sebagai
//! program luar pada berkas lokal.

use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

const NAMES: &[&str] = &[
    "google-chrome",
    "google-chrome-stable",
    "chromium",
    "chromium-browser",
    "chrome",
    "msedge",
    "microsoft-edge",
];

/// Lokasi umum di Windows dan macOS (bila tidak ada di PATH).
const KNOWN: &[&str] = &[
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
];

/// Cari browser: `explicit` (`--chrome`), lalu env `KIT_CHROME`, lalu PATH, lalu lokasi umum.
pub fn find_chrome(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        return if p.is_file() {
            Ok(p.to_path_buf())
        } else {
            Err(format!("--chrome {} is not a file", p.display()))
        };
    }
    if let Some(p) = env::var_os("KIT_CHROME") {
        let p = PathBuf::from(p);
        return if p.is_file() {
            Ok(p)
        } else {
            Err(format!("KIT_CHROME={} is not a file", p.display()))
        };
    }
    if let Some(path) = env::var_os("PATH") {
        for dir in env::split_paths(&path) {
            for n in NAMES {
                for ext in ["", ".exe"] {
                    let c = dir.join(format!("{n}{ext}"));
                    if c.is_file() {
                        return Ok(c);
                    }
                }
            }
        }
    }
    for k in KNOWN {
        let c = PathBuf::from(k);
        if c.is_file() {
            return Ok(c);
        }
    }
    Err("no Chrome, Chromium or Edge found (install one or pass --chrome PATH)".into())
}

/// `file://` URL dengan percent-encoding; menangani path Windows (`C:\a b` dan `\\?\C:\`).
pub(crate) fn file_url(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s);
    let mut out = String::from("file://");
    if !s.starts_with('/') {
        out.push('/');
    }
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Berjalan sebagai root (Linux)? Chrome menolak berjalan tanpa `--no-sandbox` sebagai root.
fn is_root() -> bool {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(1).map(|u| u == "0"))
        })
        .unwrap_or(false)
}

/// Satu baris galat paling informatif dari log stderr Chrome (tanpa derau dbus).
fn last_error(log: &Path) -> Option<String> {
    let text = fs::read_to_string(log).ok()?;
    text.lines()
        .rev()
        .find(|l| l.contains("ERROR") && !l.contains("dbus"))
        .map(|l| l.trim().chars().take(160).collect())
}

/// Cetak `html` ke `pdf`. Profil sementara dan log ditulis di `work` lalu dibersihkan.
pub fn print_pdf(
    chrome: &Path,
    html: &Path,
    pdf: &Path,
    work: &Path,
    timeout: Duration,
) -> Result<(), String> {
    let abs_html = fs::canonicalize(html).map_err(|e| format!("cannot resolve html: {e}"))?;
    let abs_pdf = {
        let dir = pdf.parent().filter(|d| !d.as_os_str().is_empty());
        let dir = fs::canonicalize(dir.unwrap_or(Path::new(".")))
            .map_err(|e| format!("cannot resolve output dir: {e}"))?;
        dir.join(pdf.file_name().ok_or("output has no file name")?)
    };
    let profile = work.join(format!("chrome-{}", std::process::id()));
    let log = work.join(format!("chrome-{}.log", std::process::id()));
    let logf = File::create(&log).map_err(|e| format!("cannot write {}: {e}", log.display()))?;

    let mut print_to = OsString::from("--print-to-pdf=");
    print_to.push(&abs_pdf);
    let mut user_dir = OsString::from("--user-data-dir=");
    user_dir.push(&profile);

    let mut cmd = Command::new(chrome);
    cmd.args([
        "--headless=new",
        "--disable-gpu",
        "--disable-dev-shm-usage",
        "--hide-scrollbars",
        "--no-pdf-header-footer",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-background-networking",
        "--disable-component-update",
        "--disable-sync",
    ]);
    if is_root() {
        cmd.arg("--no-sandbox");
    }
    cmd.arg(user_dir)
        .arg(print_to)
        .arg(file_url(&abs_html))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(logf));

    let result = run_with_timeout(&mut cmd, timeout, &log);
    let _ = fs::remove_dir_all(&profile);
    let _ = fs::remove_file(&log);
    result
}

fn run_with_timeout(cmd: &mut Command, timeout: Duration, log: &Path) -> Result<(), String> {
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot start the browser: {e}"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    let why = last_error(log).unwrap_or_else(|| format!("exit {status}"));
                    Err(format!("browser failed: {why}"))
                };
            }
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("browser timed out after {}s", timeout.as_secs()));
                }
                sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(format!("cannot wait for the browser: {e}")),
        }
    }
}

/// Jumlah halaman PDF buatan Chrome (Skia): satu objek `<</Type /Page` per halaman.
pub fn count_pages(pdf: &[u8]) -> usize {
    pdf.split(|&b| b == b'\n')
        .filter(|l| l.trim_ascii().ends_with(b"/Type /Page"))
        .count()
}
