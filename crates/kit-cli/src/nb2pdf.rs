//! `kit nb2pdf <file.ipynb>`: argumen CLI; logika ada di crate `kit-nb`.

use clap::Args as ClapArgs;
use kit_core::error::KitError;
use kit_nb::{convert, NbError, Opts};
use serde_json::Value;
use std::path::PathBuf;

#[derive(ClapArgs)]
pub struct Args {
    /// Notebook (.ipynb)
    pub src: PathBuf,
    /// Output: a .pdf (default <name>.pdf in the working dir) or a .html (HTML only, no browser)
    #[arg(short = 'o', long, value_name = "PATH")]
    pub out: Option<PathBuf>,
    /// Header title (default: <name>.ipynb - Colab)
    #[arg(long, value_name = "TEXT")]
    pub title: Option<String>,
    /// Footer URL text, e.g. the Colab link (default: none)
    #[arg(long, value_name = "TEXT")]
    pub url: Option<String>,
    /// Header date text, or `now` for the current time (default: none)
    #[arg(long, value_name = "TEXT|now")]
    pub stamp: Option<String>,
    /// Hours from UTC for --stamp now, e.g. 7 or -5
    #[arg(
        long,
        value_name = "HOURS",
        default_value = "0",
        allow_hyphen_values = true
    )]
    pub tz: String,
    /// Chrome, Chromium or Edge executable (default: KIT_CHROME, PATH, usual locations)
    #[arg(long, value_name = "PATH")]
    pub chrome: Option<PathBuf>,
    /// Seconds to wait for the browser
    #[arg(long, value_name = "SEC", default_value_t = 180)]
    pub timeout: u64,
    /// Overwrite an existing output file
    #[arg(long)]
    pub force: bool,
}

pub struct Report {
    pub lines: Vec<String>,
    pub json: Value,
}

fn parse_tz(s: &str) -> Result<i32, KitError> {
    s.trim_start_matches('+')
        .parse::<i32>()
        .ok()
        .filter(|h| (-12..=14).contains(h))
        .ok_or_else(|| KitError::usage(format!("bad --tz '{s}' (hours from UTC, -12 to 14)")))
}

pub fn run(a: &Args) -> Result<Report, KitError> {
    let opts = Opts {
        out: a.out.clone(),
        title: a.title.clone(),
        url: a.url.clone().unwrap_or_default(),
        stamp: a.stamp.clone().unwrap_or_default(),
        tz_hours: parse_tz(&a.tz)?,
        chrome: a.chrome.clone(),
        force: a.force,
        timeout_secs: a.timeout,
    };
    let r = convert(&a.src, &opts).map_err(|e| match e {
        NbError::Usage(m) => KitError::usage(m),
        NbError::Input(m) => KitError::input(m),
        NbError::Internal(m) => KitError::internal(m),
    })?;
    Ok(Report {
        lines: r.lines,
        json: r.json,
    })
}
