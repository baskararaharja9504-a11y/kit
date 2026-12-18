mod doctor;
mod guide;
mod peek;

use clap::error::ErrorKind;
use clap::{Parser, Subcommand};
use kit_core::budget::Out;
use kit_core::error::KitError;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::process::ExitCode;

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
            ExitCode::SUCCESS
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
