//! `kit make <src.md>`: argumen CLI; logika ada di crate `kit-make`.

use clap::Args as ClapArgs;
use kit_core::error::KitError;
use kit_make::{MakeOpts, MakeReport, Options};
use std::path::PathBuf;

#[derive(ClapArgs)]
pub struct Args {
    /// Markdown source (TOML front matter between +++ lines)
    pub src: PathBuf,
    /// Output file (default: <name>.docx in the working dir)
    #[arg(short = 'o', long, value_name = "PATH")]
    pub out: Option<PathBuf>,
    /// Profile: built-in name (umum) or a .toml file; overrides front matter
    #[arg(long, value_name = "NAME|FILE")]
    pub profile: Option<String>,
    /// References file (default: sumber.toml next to the source)
    #[arg(long, value_name = "FILE")]
    pub sumber: Option<PathBuf>,
    /// Overwrite an existing output file
    #[arg(long)]
    pub force: bool,
}

pub fn run(a: &Args) -> Result<MakeReport, KitError> {
    kit_make::make(
        &a.src,
        &MakeOpts {
            base: Options {
                profile: a.profile.clone(),
                sumber: a.sumber.clone(),
            },
            out: a.out.clone(),
            force: a.force,
        },
    )
}
