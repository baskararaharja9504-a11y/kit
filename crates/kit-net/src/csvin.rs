//! Ekspor CSV Wireshark ("No.","Time","Source","Destination","Protocol","Length","Info").
//!
//! CSV hanya memuat paket yang ditampilkan/diekspor; tanpa MAC, port, atau flag TCP.

use crate::series::Bins;
use std::collections::{HashMap, HashSet};
use std::io::BufRead;

const MAP_CAP: usize = 1_000_000;

#[derive(Default)]
pub struct CsvAcc {
    pub rows: u64,
    pub bad_rows: u64,
    pub bytes: u64,
    pub first_s: Option<f64>,
    pub last_s: f64,
    pub last_no: u64,
    pub bins: Bins,
    pub protos: HashMap<String, (u64, u64)>,
    /// Per alamat: [paket kirim, byte kirim, paket terima, byte terima].
    pub talkers: HashMap<String, [u64; 4]>,
    pub conv: HashSet<(String, String)>,
    pub capped: bool,
    pub local: Option<String>,
    pub tx: (u64, u64),
    pub rx: (u64, u64),
}

/// Pecah satu baris CSV bergaya RFC 4180 (kutip ganda, "" sebagai kutip).
pub fn split(line: &str, out: &mut Vec<String>) {
    out.clear();
    let mut cur = String::new();
    let mut q = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, q) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            ('"', _) => q = !q,
            (',', false) => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
}

struct Cols {
    no: usize,
    time: usize,
    src: usize,
    dst: usize,
    proto: usize,
    len: usize,
}

fn find(h: &[String], name: &str) -> Option<usize> {
    h.iter().position(|c| c.trim().eq_ignore_ascii_case(name))
}

fn cols(h: &[String]) -> Option<Cols> {
    Some(Cols {
        no: find(h, "No.")?,
        time: find(h, "Time")?,
        src: find(h, "Source")?,
        dst: find(h, "Destination")?,
        proto: find(h, "Protocol")?,
        len: find(h, "Length")?,
    })
}

pub fn run<R: BufRead>(mut r: R, local: Option<String>) -> Result<CsvAcc, String> {
    let mut acc = CsvAcc {
        local,
        ..CsvAcc::default()
    };
    let mut raw = Vec::new();
    let mut f: Vec<String> = Vec::new();
    let mut c: Option<Cols> = None;
    loop {
        raw.clear();
        let n = r
            .read_until(b'\n', &mut raw)
            .map_err(|e| format!("read error: {e}"))?;
        if n == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&raw);
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            continue;
        }
        split(line, &mut f);
        let Some(cc) = &c else {
            c = cols(&f);
            if c.is_none() {
                return Err("not a Wireshark CSV export (header needs No., Time, Source, Destination, Protocol, Length)".into());
            }
            continue;
        };
        let max = [cc.no, cc.time, cc.src, cc.dst, cc.proto, cc.len]
            .into_iter()
            .max()
            .unwrap_or(0);
        let (Some(t), Some(len)) = (
            f.get(cc.time).and_then(|s| s.trim().parse::<f64>().ok()),
            f.get(cc.len).and_then(|s| s.trim().parse::<u64>().ok()),
        ) else {
            acc.bad_rows += 1;
            continue;
        };
        if f.len() <= max || !t.is_finite() || t < 0.0 {
            acc.bad_rows += 1;
            continue;
        }
        acc.rows += 1;
        acc.bytes += len;
        acc.first_s = Some(acc.first_s.map_or(t, |x| x.min(t)));
        acc.last_s = acc.last_s.max(t);
        acc.last_no = f[cc.no].trim().parse().unwrap_or(acc.last_no);
        let (s, d) = (f[cc.src].as_str(), f[cc.dst].as_str());
        let dir_tx = acc.local.as_deref() == Some(s);
        let dir_rx = acc.local.as_deref() == Some(d);
        if dir_tx {
            acc.tx.0 += 1;
            acc.tx.1 += len;
        }
        if dir_rx {
            acc.rx.0 += 1;
            acc.rx.1 += len;
        }
        if let Some(b) = acc.bins.at(t as u64) {
            b.pkts += 1;
            b.bytes += len;
            if dir_tx {
                b.tx += len;
            }
            if dir_rx {
                b.rx += len;
            }
        }
        if acc.protos.len() < 4096 || acc.protos.contains_key(f[cc.proto].as_str()) {
            let e = acc.protos.entry(f[cc.proto].clone()).or_default();
            e.0 += 1;
            e.1 += len;
        }
        for (name, i) in [(s, 0usize), (d, 2usize)] {
            if name.is_empty() {
                continue;
            }
            if acc.talkers.len() >= MAP_CAP && !acc.talkers.contains_key(name) {
                acc.capped = true;
                continue;
            }
            let e = acc.talkers.entry(name.to_string()).or_default();
            e[i] += 1;
            e[i + 1] += len;
        }
        if !s.is_empty() && !d.is_empty() {
            let k = if s <= d {
                (s.to_string(), d.to_string())
            } else {
                (d.to_string(), s.to_string())
            };
            if acc.conv.len() < MAP_CAP || acc.conv.contains(&k) {
                acc.conv.insert(k);
            } else {
                acc.capped = true;
            }
        }
    }
    if c.is_none() {
        return Err("empty file".into());
    }
    Ok(acc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_handles_quotes_and_commas() {
        let mut v = Vec::new();
        split(r#""1","0.5","a","b","TCP","60","x, ""y"", z""#, &mut v);
        assert_eq!(v.len(), 7);
        assert_eq!(v[6], r#"x, "y", z"#);
        split("", &mut v);
        assert_eq!(v, vec![""]);
        split(r#""unterminated,a"#, &mut v);
        assert_eq!(v.len(), 1);
    }

    const CSV: &str =
        "\"No.\",\"Time\",\"Source\",\"Destination\",\"Protocol\",\"Length\",\"Info\"\n\
\"1\",\"0.000000\",\"192.168.1.15\",\"1.1.1.1\",\"TCP\",\"66\",\"a, b\"\n\
\"2\",\"0.500000\",\"1.1.1.1\",\"192.168.1.15\",\"TLSv1.3\",\"1514\",\"c\"\n\
\"3\",\"1.250000\",\"1.1.1.1\",\"192.168.1.15\",\"TLSv1.3\",\"1514\",\"d\"\n\
garbage\n\
\"4\",\"x\",\"a\",\"b\",\"TCP\",\"10\",\"\"\n";

    #[test]
    fn accumulates_rows_bins_and_direction() {
        let a = run(CSV.as_bytes(), Some("192.168.1.15".into())).unwrap();
        assert_eq!(a.rows, 3);
        assert_eq!(a.bad_rows, 2);
        assert_eq!(a.bytes, 66 + 1514 * 2);
        assert_eq!(a.last_no, 3);
        assert_eq!(a.bins.v.len(), 2);
        assert_eq!(a.bins.v[0].pkts, 2);
        assert_eq!(a.bins.v[1].bytes, 1514);
        assert_eq!(a.tx, (1, 66));
        assert_eq!(a.rx, (2, 3028));
        assert_eq!(a.protos["TLSv1.3"], (2, 3028));
        assert_eq!(a.conv.len(), 1);
    }

    #[test]
    fn rejects_non_wireshark_csv() {
        assert!(run("a,b,c\n1,2,3\n".as_bytes(), None).is_err());
        assert!(run("".as_bytes(), None).is_err());
    }
}
