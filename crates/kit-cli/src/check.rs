//! `kit check <file>`: argumen CLI; logika ada di crate `kit-check`.

use clap::Args as ClapArgs;
use kit_check::{Options, Report};
use kit_core::error::KitError;
use std::path::PathBuf;

#[derive(ClapArgs)]
pub struct Args {
    /// File to check: .docx or Markdown source (.md)
    pub path: PathBuf,
    /// Profile to compare formatting against (docx; enables rule R5)
    #[arg(long, value_name = "NAME|FILE")]
    pub profile: Option<String>,
    /// References file for a Markdown source (default: sumber.toml next to it)
    #[arg(long, value_name = "FILE")]
    pub sumber: Option<PathBuf>,
    /// Facts file for rule R9 (same number written differently)
    #[arg(long, value_name = "FILE")]
    pub facts: Option<PathBuf>,
}

pub fn run(a: &Args) -> Result<Report, KitError> {
    kit_check::check(
        &a.path,
        &Options {
            profile: a.profile.clone(),
            sumber: a.sumber.clone(),
            facts: a.facts.clone(),
        },
    )
}
