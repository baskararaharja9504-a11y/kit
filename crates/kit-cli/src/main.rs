mod calc;
mod check;
mod doctor;
mod guide;
mod make;
mod nb2pdf;
mod net;
mod peek;

use clap::error::ErrorKind;
use clap::{Parser, Subcommand};
use kit_core::budget::Out;
use kit_core::error::KitError;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU8, Ordering};

/// Exit code untuk hasil sukses yang tetap bermakna gagal (mis. `check` menemukan sesuatu).
static EXIT_CODE: AtomicU8 = AtomicU8::new(0);

#[derive(Parser)]
#[command(
    name = "kit",
    version,
    about = "Student toolkit with budgeted output",
    disable_help_subcommand = true
)]
struct Cli {
    /// Print everything (disable the output budget)
    #[arg(long, global = true)]
    full: bool,
    /// JSON output where supported
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Tool and environment inventory
    Doctor,
    /// Short usage guide
    Guide {
        /// Command to explain
        topic: Option<String>,
    },
    /// Automatic summary of a pdf, docx, xlsx, csv, pptx, ipynb, zip or folder
    Peek(peek::Args),
    /// Build a docx from Markdown + a format profile
    Make(make::Args),
    /// Check a docx or Markdown source for structure and consistency problems
    Check(check::Args),
    /// Streaming statistics for a pcap/pcapng capture or a Wireshark CSV export
    Net(net::Args),
    /// Notebook (.ipynb) to a Colab-style print PDF, with nothing cut off
    Nb2pdf(nb2pdf::Args),
    /// Small calculators: stats, subnet, base, modular, fin, score
    Calc(calc::Args),
}

fn main() -> ExitCode {
    // Panic parser pihak ketiga ditangkap dan diubah jadi galat satu baris; tanpa stack trace.
    std::panic::set_hook(Box::new(|_| {}));
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => {
            if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) {
                let _ = e.print();
                return ExitCode::SUCCESS;
            }
            eprintln!("{}", usage_message(&e.to_string()));
            return ExitCode::from(1);
        }
    };
    let result = match catch_unwind(AssertUnwindSafe(|| run(&cli))) {
        Ok(r) => r,
        Err(p) => {
            let why = p
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| p.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown".into());
            Err(KitError::internal(format!("internal panic: {why}")))
        }
    };
    match result {
        Ok(text) => {
            println!("{text}");
            ExitCode::from(EXIT_CODE.load(Ordering::Relaxed))
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(u8::try_from(e.code).unwrap_or(3))
        }
    }
}

fn run(cli: &Cli) -> Result<String, KitError> {
    let mut out = Out::new();
    let name = match &cli.cmd {
        Some(Cmd::Doctor) => {
            doctor::run(&mut out, cli.json)?;
            "doctor"
        }
        Some(Cmd::Guide { topic }) => {
            guide::run(&mut out, topic.as_deref())?;
            "guide"
        }
        Some(Cmd::Peek(args)) => {
            let report = peek::run(args)?;
            if cli.json {
                let s = serde_json::to_string(&report.json)
                    .map_err(|e| KitError::internal(e.to_string()))?;
                return kit_core::budget::render_json("peek", &s, cli.full, Path::new("."))
                    .map_err(|e| KitError::internal(format!("cannot write .kit-out: {e}")));
            }
            for l in report.lines {
                out.line(l);
            }
            "peek"
        }
        Some(Cmd::Make(args)) => {
            let report = make::run(args)?;
            if cli.json {
                let s = serde_json::to_string(&report.json)
                    .map_err(|e| KitError::internal(e.to_string()))?;
                return kit_core::budget::render_json("make", &s, cli.full, Path::new("."))
                    .map_err(|e| KitError::internal(format!("cannot write .kit-out: {e}")));
            }
            for l in report.lines {
                out.line(l);
            }
            "make"
        }
        Some(Cmd::Net(args)) => {
            let report = net::run(args)?;
            if cli.json {
                let s = serde_json::to_string(&report.json)
                    .map_err(|e| KitError::internal(e.to_string()))?;
                return kit_core::budget::render_json("net", &s, cli.full, Path::new("."))
                    .map_err(|e| KitError::internal(format!("cannot write .kit-out: {e}")));
            }
            for l in report.lines {
                out.line(l);
            }
            "net"
        }
        Some(Cmd::Nb2pdf(args)) => {
            let report = nb2pdf::run(args)?;
            if cli.json {
                let s = serde_json::to_string(&report.json)
                    .map_err(|e| KitError::internal(e.to_string()))?;
                return kit_core::budget::render_json("nb2pdf", &s, cli.full, Path::new("."))
                    .map_err(|e| KitError::internal(format!("cannot write .kit-out: {e}")));
            }
            for l in report.lines {
                out.line(l);
            }
            "nb2pdf"
        }
        Some(Cmd::Calc(args)) => {
            let report = calc::run(args)?;
            if cli.json {
                let s = serde_json::to_string(&report.json)
                    .map_err(|e| KitError::internal(e.to_string()))?;
                return kit_core::budget::render_json("calc", &s, cli.full, Path::new("."))
                    .map_err(|e| KitError::internal(format!("cannot write .kit-out: {e}")));
            }
            for l in report.lines {
                out.line(l);
            }
            "calc"
        }
        Some(Cmd::Check(args)) => {
            let report = check::run(args)?;
            if !report.findings.is_empty() {
                EXIT_CODE.store(2, Ordering::Relaxed);
            }
            if cli.json {
                let s = serde_json::to_string(&report.json())
                    .map_err(|e| KitError::internal(e.to_string()))?;
                return kit_core::budget::render_json("check", &s, cli.full, Path::new("."))
                    .map_err(|e| KitError::internal(format!("cannot write .kit-out: {e}")));
            }
            for l in report.lines() {
                out.line(l);
            }
            "check"
        }
        None => {
            guide::run(&mut out, None)?;
            "guide"
        }
    };
    out.render(name, cli.full, Path::new("."))
        .map_err(|e| KitError::internal(format!("cannot write .kit-out: {e}")))
}

/// Satu baris pesan; bila baris pertama berakhir `:` (daftar argumen), sertakan baris berikutnya.
fn usage_message(raw: &str) -> String {
    let mut lines = raw.lines().filter(|l| !l.trim().is_empty());
    let first = lines.next().unwrap_or("usage error").trim().to_string();
    if first.ends_with(':') {
        if let Some(next) = lines.next() {
            return format!("{first} {}", next.trim());
        }
    }
    first
}
