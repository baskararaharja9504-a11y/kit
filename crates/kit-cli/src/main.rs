mod doctor;
mod guide;

use clap::error::ErrorKind;
use clap::{Parser, Subcommand};
use kit_core::budget::Out;
use kit_core::error::KitError;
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
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => {
            if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) {
                let _ = e.print();
                return ExitCode::SUCCESS;
            }
            let msg = e.to_string();
            eprintln!("{}", msg.lines().next().unwrap_or("usage error"));
            return ExitCode::from(1);
        }
    };
    match run(&cli) {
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
        None => {
            guide::run(&mut out, None)?;
            "guide"
        }
    };
    out.render(name, cli.full, Path::new("."))
        .map_err(|e| KitError::internal(format!("cannot write .kit-out: {e}")))
}
