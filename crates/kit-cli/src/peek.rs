//! `kit peek <path>`: argumen CLI; logika ada di crate `kit-peek`.

use clap::Args as ClapArgs;
use kit_core::error::KitError;
use kit_peek::{Opts, Report};
use std::path::PathBuf;

#[derive(ClapArgs)]
pub struct Args {
    /// File (pdf, docx, xlsx, csv, pptx, ipynb, zip) or folder
    pub path: PathBuf,
    /// Case-insensitive search; at most 5 hits with location and snippet
    #[arg(long, value_name = "QUERY")]
    pub find: Option<String>,
    /// Treat --find as a regular expression
    #[arg(long, requires = "find")]
    pub re: bool,
    /// Pages (pdf) or slides (pptx): N or N-M
    #[arg(long, value_name = "N[-M]")]
    pub page: Option<String>,
    /// Section id: docx heading id, xlsx/csv sheet or rows, ipynb cell, zip/dir path
    #[arg(long, value_name = "ID")]
    pub section: Option<String>,
}

pub fn run(a: &Args) -> Result<Report, KitError> {
    let opts = Opts {
        find: a.find.clone(),
        regex: a.re,
        page: a.page.clone(),
        section: a.section.clone(),
    };
    kit_peek::peek(&a.path, &opts)
}
