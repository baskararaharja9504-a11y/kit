//! `kit net <capture>`: argumen CLI; logika ada di crate `kit-net`.

use clap::Args as ClapArgs;
use kit_core::error::KitError;
use kit_net::{analyze, parse_tz, parse_window, Opts};
use serde_json::Value;
use std::path::PathBuf;

#[derive(ClapArgs)]
pub struct Args {
    /// Capture (.pcap, .pcapng) or Wireshark CSV export (.csv)
    pub path: PathBuf,
    /// Capturing host's IP: enables inbound/outbound split and outgoing ACK-only counts
    #[arg(long, value_name = "IP")]
    pub local: Option<String>,
    /// Seconds A-B (0-based, inclusive) for the mean / sd / mu-2sd anomaly check;
    /// default: the active phase (first to last second at or above --active)
    #[arg(long, value_name = "A-B")]
    pub window: Option<String>,
    /// Display time zone, e.g. +7 or -5:30 (default UTC)
    #[arg(
        long,
        value_name = "HOURS",
        default_value = "0",
        allow_hyphen_values = true
    )]
    pub tz: String,
    /// Rows in the top-talker and top-port lists
    #[arg(long, default_value_t = 3)]
    pub top: usize,
    /// Mbps threshold that defines the active phase
    #[arg(long, value_name = "MBPS", default_value_t = 10.0)]
    pub active: f64,
    /// Add a per-minute table (Mbps, packets/s, MB)
    #[arg(long)]
    pub minutes: bool,
    /// Write the per-second series to this CSV file
    #[arg(long, value_name = "FILE")]
    pub series: Option<PathBuf>,
    /// Overwrite an existing --series file
    #[arg(long)]
    pub force: bool,
}

pub struct Report {
    pub lines: Vec<String>,
    pub json: Value,
}

pub fn run(a: &Args) -> Result<Report, KitError> {
    if let Some(p) = &a.series {
        if p.exists() && !a.force {
            return Err(KitError::usage(format!(
                "{} exists (use --force to overwrite)",
                p.display()
            )));
        }
    }
    let opts = Opts {
        local: a.local.clone(),
        window: match &a.window {
            Some(w) => Some(parse_window(w).map_err(KitError::usage)?),
            None => None,
        },
        tz_min: parse_tz(&a.tz).map_err(KitError::usage)?,
        top: a.top.clamp(1, 20),
        active_mbps: a.active.max(0.0),
        minutes: a.minutes,
    };
    let s = analyze(&a.path, &opts).map_err(KitError::input)?;
    let mut lines = s.lines();
    if let Some(p) = &a.series {
        std::fs::write(p, s.series_csv())
            .map_err(|e| KitError::internal(format!("cannot write {}: {e}", p.display())))?;
        lines.push(format!("series  {} ({} rows)", p.display(), s.bins.len()));
    }
    Ok(Report {
        lines,
        json: s.json(),
    })
}
