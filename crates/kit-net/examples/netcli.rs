//! Pembungkus kecil tanpa clap untuk menjalankan kit-net langsung (mis. di VM tanpa kit).
//! Pakai: netcli <berkas> [--local IP] [--window A-B] [--tz +7] [--minutes] [--series FILE]

use kit_net::{analyze, parse_tz, parse_window, Opts};
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let mut path: Option<PathBuf> = None;
    let mut o = Opts::default();
    let mut series: Option<PathBuf> = None;
    while let Some(a) = args.next() {
        let mut val = |n: &str| {
            args.next()
                .unwrap_or_else(|| die(&format!("{n} needs a value")))
        };
        match a.as_str() {
            "--local" => o.local = Some(val("--local")),
            "--window" => {
                o.window = Some(parse_window(&val("--window")).unwrap_or_else(|e| die(&e)))
            }
            "--tz" => o.tz_min = parse_tz(&val("--tz")).unwrap_or_else(|e| die(&e)),
            "--top" => {
                o.top = val("--top")
                    .parse()
                    .unwrap_or_else(|_| die("--top needs a number"))
            }
            "--minutes" => o.minutes = true,
            "--series" => series = Some(PathBuf::from(val("--series"))),
            _ if path.is_none() => path = Some(PathBuf::from(a)),
            _ => die("unexpected argument"),
        }
    }
    let path = path.unwrap_or_else(|| die("usage: netcli <file> [--local IP] [--window A-B] [--tz +7] [--minutes] [--series FILE]"));
    let s = analyze(&path, &o).unwrap_or_else(|e| die(&e));
    println!("{}", s.lines().join("\n"));
    if let Some(p) = series {
        std::fs::write(&p, s.series_csv()).unwrap_or_else(|e| die(&e.to_string()));
    }
}

fn die(m: &str) -> ! {
    eprintln!("error: {m}");
    std::process::exit(2);
}
