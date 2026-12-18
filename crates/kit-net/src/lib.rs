//! kit-net: statistik capture jaringan secara streaming (pcap, pcapng, CSV Wireshark).
//!
//! Satu lintasan, memori tetap kecil, tanpa kode jaringan. Hasil berupa ringkasan teks
//! pendek (cocok dengan budget `kit`), JSON, dan deret per detik opsional.

mod acc;
mod capture;
mod csvin;
mod decode;
mod fmt;
mod series;

use serde_json::{json, Value};
use series::{Bin, Window};
use std::fmt::Write as _;
use std::net::IpAddr;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Opts {
    /// Alamat host perekam (untuk arah masuk/keluar dan ACK murni keluar).
    pub local: Option<String>,
    /// Jendela detik (inklusif, 0-based) untuk statistik μ − 2σ.
    pub window: Option<(usize, usize)>,
    /// Zona waktu tampilan dalam menit dari UTC.
    pub tz_min: i32,
    /// Jumlah baris teratas untuk daftar.
    pub top: usize,
    /// Ambang Mbps untuk menentukan fase aktif.
    pub active_mbps: f64,
    /// Tampilkan tabel per menit.
    pub minutes: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Self {
            local: None,
            window: None,
            tz_min: 0,
            top: 3,
            active_mbps: 10.0,
            minutes: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pcap,
    Csv,
}

pub struct Summary {
    pub kind: Kind,
    pub name: String,
    pub file_bytes: u64,
    pub format: String,
    pub packets: u64,
    pub bytes: u64,
    /// Waktu epoch (ns) untuk pcap; None untuk CSV (waktu relatif).
    pub first_ns: Option<u64>,
    pub last_ns: Option<u64>,
    pub dur_s: f64,
    pub dropped: Option<u64>,
    pub l3: Vec<(&'static str, u64, u64)>,
    pub l4: Vec<(&'static str, u64, u64)>,
    /// Protokol (kolom Protocol) untuk CSV, atau port teratas untuk pcap.
    pub top_labels: Vec<(String, u64, u64)>,
    pub conv: Vec<(&'static str, usize)>,
    pub endpoints: Vec<(&'static str, usize)>,
    pub talkers: Vec<(String, [u64; 4])>,
    pub local: Option<String>,
    pub tx: (u64, u64),
    pub rx: (u64, u64),
    pub tcp_flags: Option<[u64; 5]>,
    pub acks: Option<(u64, u64, String)>,
    pub bins: Vec<Bin>,
    pub notes: Vec<String>,
    pub opts: Opts,
}

pub fn analyze(path: &Path, opts: &Opts) -> Result<Summary, String> {
    let md = std::fs::metadata(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    if md.is_dir() {
        return Err(format!(
            "{} is a folder, expected a capture or CSV file",
            path.display()
        ));
    }
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let is_csv = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("csv"));
    if is_csv {
        analyze_csv(path, &name, md.len(), opts)
    } else {
        analyze_pcap(path, &name, md.len(), opts)
    }
}

fn top_n<K: Clone, V: Clone>(
    v: Vec<(K, V)>,
    n: usize,
    key: impl Fn(&V) -> (u64, u64),
) -> Vec<(K, V)> {
    let mut v = v;
    v.sort_by_key(|e| std::cmp::Reverse(key(&e.1)));
    v.truncate(n);
    v
}

fn analyze_pcap(path: &Path, name: &str, size: u64, opts: &Opts) -> Result<Summary, String> {
    let local = match &opts.local {
        Some(s) => Some(
            s.parse::<IpAddr>()
                .map_err(|_| format!("--local '{s}' is not an IP address"))?,
        ),
        None => None,
    };
    let (a, meta) = acc::run(path, local)?;
    let mut notes = Vec::new();
    if meta.truncated {
        notes.push("file ends in the middle of a block (truncated); partial result".into());
    }
    if let Some(w) = &meta.warning {
        notes.push(format!("stopped early: {w}"));
    }
    if a.backwards > 0 {
        notes.push(format!(
            "{} packets have a timestamp before the first packet",
            a.backwards
        ));
    }
    if a.bins.overflow > 0 {
        notes.push(format!(
            "{} packets beyond the per-second series limit",
            a.bins.overflow
        ));
    }
    for (label, c) in [
        ("ethernet", a.eth_conv.capped),
        ("ipv4", a.v4_conv.capped),
        ("ipv6", a.v6_conv.capped),
        ("tcp", a.tcp_conv.capped),
        ("udp", a.udp_conv.capped),
    ] {
        if c {
            notes.push(format!(
                "{label} conversation set hit its cap; counts are lower bounds"
            ));
        }
    }
    if a.talkers_capped {
        notes.push("talker table hit its cap".into());
    }
    let ifs = meta.ifaces.len();
    let link = meta.ifaces.first().map_or(0, |i| i.linktype);
    let link_name = match link {
        1 => "Ethernet".to_string(),
        101 => "raw IP".to_string(),
        113 => "Linux cooked".to_string(),
        n => format!("linktype {n}"),
    };
    let mut talkers: Vec<(String, [u64; 4])> =
        a.talkers.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    // Tanpa --local: perkirakan host perekam dari alamat dengan paket terbanyak.
    let guess = talkers
        .iter()
        .max_by_key(|(_, v)| (v[0] + v[2], v[1] + v[3]))
        .map(|(k, _)| k.clone());
    talkers = top_n(talkers, opts.top, |v| (v[0] + v[2], v[1] + v[3]));
    let acks = local.and_then(|_| {
        let tot = a
            .acks
            .values()
            .fold((0u64, 0u64), |s, v| (s.0 + v.0, s.1 + v.1));
        let best = a
            .acks
            .iter()
            .max_by_key(|(_, v)| v.0)
            .map(|(k, _)| k.to_string());
        best.map(|b| (tot.0, tot.1, b))
    });
    let mut top_ports: Vec<(String, (u64, u64))> = a
        .ports
        .iter()
        .map(|((p, port), v)| {
            (
                format!("{}/{port}", if *p == 0 { "tcp" } else { "udp" }),
                *v,
            )
        })
        .collect();
    top_ports = top_n(top_ports, opts.top, |v| (v.1, v.0));
    let (first, last) = if a.packets == 0 {
        (None, None)
    } else {
        (Some(a.min_ns), Some(a.max_ns))
    };
    let dur_s = match (first, last) {
        (Some(f), Some(l)) => (l - f) as f64 / 1e9,
        _ => 0.0,
    };
    let mut conv = vec![
        ("ethernet", a.eth_conv.set.len()),
        ("ipv4", a.v4_conv.set.len()),
        ("ipv6", a.v6_conv.set.len()),
        ("tcp", a.tcp_conv.set.len()),
        ("udp", a.udp_conv.set.len()),
    ];
    let mut endpoints = vec![
        ("ethernet", a.eth_ep.set.len()),
        ("ipv4", a.v4_ep.set.len()),
        ("ipv6", a.v6_ep.set.len()),
        ("tcp", a.tcp_ep.set.len()),
        ("udp", a.udp_ep.set.len()),
    ];
    conv.retain(|(_, n)| *n > 0);
    endpoints.retain(|(_, n)| *n > 0);
    let mut s = Summary {
        kind: Kind::Pcap,
        name: name.to_string(),
        file_bytes: size,
        format: format!(
            "{} {}, {link_name}, {ifs} iface, {} section(s)",
            meta.format,
            if meta.big_endian { "BE" } else { "LE" },
            meta.sections
        ),
        packets: a.packets,
        bytes: a.bytes,
        first_ns: first,
        last_ns: last,
        dur_s,
        dropped: meta.dropped,
        l3: ["ipv4", "ipv6", "arp", "other"]
            .iter()
            .zip(a.l3)
            .map(|(n, (p, b))| (*n, p, b))
            .collect(),
        l4: ["tcp", "udp", "icmp", "icmpv6", "other-ip"]
            .iter()
            .zip(a.l4)
            .map(|(n, (p, b))| (*n, p, b))
            .collect(),
        top_labels: top_ports.into_iter().map(|(k, v)| (k, v.0, v.1)).collect(),
        conv,
        endpoints,
        talkers,
        local: opts.local.clone(),
        tx: a.tx,
        rx: a.rx,
        tcp_flags: Some([a.syn, a.synack, a.rst, a.fin, a.zero_window]),
        acks,
        bins: a.bins.v,
        notes,
        opts: opts.clone(),
    };
    if s.local.is_none() {
        if let Some(g) = guess {
            s.notes.push(format!(
                "no --local: busiest address is {g}; pass it for direction and ACK stats"
            ));
        }
    }
    Ok(s)
}

fn analyze_csv(path: &Path, name: &str, size: u64, opts: &Opts) -> Result<Summary, String> {
    let file =
        std::fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let rd = std::io::BufReader::with_capacity(1 << 20, file);
    let a = csvin::run(rd, opts.local.clone())?;
    let mut notes = vec![
        "CSV export: no MACs, ports or TCP flags; it holds only the exported packets".to_string(),
    ];
    if a.bad_rows > 0 {
        notes.push(format!("{} rows skipped (not parseable)", a.bad_rows));
    }
    if a.rows != a.last_no {
        notes.push(format!(
            "{} rows but last packet No. is {}; the export is filtered or partial",
            fmt::int(a.rows),
            fmt::int(a.last_no)
        ));
    }
    if a.capped {
        notes.push("a table hit its cap; counts are lower bounds".into());
    }
    let talkers: Vec<(String, [u64; 4])> = top_n(
        a.talkers.iter().map(|(k, v)| (k.clone(), *v)).collect(),
        opts.top,
        |v| (v[0] + v[2], v[1] + v[3]),
    );
    let labels: Vec<(String, u64, u64)> = top_n(
        a.protos.iter().map(|(k, v)| (k.clone(), *v)).collect(),
        6,
        |v| (v.1, v.0),
    )
    .into_iter()
    .map(|(k, v)| (k, v.0, v.1))
    .collect();
    let first = a.first_s.unwrap_or(0.0);
    Ok(Summary {
        kind: Kind::Csv,
        name: name.to_string(),
        file_bytes: size,
        format: "Wireshark CSV".into(),
        packets: a.rows,
        bytes: a.bytes,
        first_ns: None,
        last_ns: None,
        dur_s: (a.last_s - first).max(0.0),
        dropped: None,
        l3: Vec::new(),
        l4: Vec::new(),
        top_labels: labels,
        conv: vec![("address pairs", a.conv.len())],
        endpoints: vec![("addresses", a.talkers.len())],
        talkers,
        local: opts.local.clone(),
        tx: a.tx,
        rx: a.rx,
        tcp_flags: None,
        acks: None,
        bins: a.bins.v,
        notes,
        opts: opts.clone(),
    })
}

fn pct(part: u64, whole: u64) -> String {
    if whole == 0 {
        "0.0%".into()
    } else {
        format!("{:.1}%", part as f64 * 100.0 / whole as f64)
    }
}

impl Summary {
    pub fn window(&self) -> Option<Window> {
        let (a, b) = match self.opts.window {
            Some(w) => w,
            None => series::active_span(&self.bins, self.opts.active_mbps)?,
        };
        series::window(&self.bins, a, b)
    }

    /// Ringkasan teks. Baris-baris penting di depan; tabel per menit di belakang.
    pub fn lines(&self) -> Vec<String> {
        let mut l = Vec::new();
        l.push(format!(
            "net  {}  {}  {}",
            self.name,
            fmt::size(self.file_bytes),
            self.format
        ));
        if let (Some(f), Some(e)) = (self.first_ns, self.last_ns) {
            let tz = self.opts.tz_min;
            l.push(format!(
                "time  {} .. {} ({})  {:.3} s",
                fmt::stamp(f, tz),
                &fmt::stamp(e, tz)[11..],
                fmt::tz_label(tz),
                self.dur_s
            ));
        } else {
            l.push(format!("time  relative, 0 .. {:.3} s", self.dur_s));
        }
        let d = self.dur_s.max(1e-9);
        let avg = if self.packets > 0 {
            self.bytes as f64 / self.packets as f64
        } else {
            0.0
        };
        l.push(format!(
            "packets {}  bytes {} ({})",
            fmt::int(self.packets),
            fmt::int(self.bytes),
            fmt::size(self.bytes)
        ));
        l.push(format!(
            "avg  {:.1} pkt/s  {:.1} B/pkt  {:.1} Mbps ({:.0} kB/s)",
            self.packets as f64 / d,
            avg,
            self.bytes as f64 * 8.0 / 1e6 / d,
            self.bytes as f64 / 1e3 / d
        ));
        if let Some(n) = self.dropped {
            l.push(format!(
                "dropped {} ({} of {} received+dropped)",
                fmt::int(n),
                pct(n, self.packets + n),
                fmt::int(self.packets + n)
            ));
        }
        if !self.l3.is_empty() {
            let s: Vec<String> = self
                .l3
                .iter()
                .filter(|x| x.1 > 0)
                .map(|(n, p, _)| format!("{n} {}", pct(*p, self.packets)))
                .collect();
            l.push(format!("l3  {}", s.join("  ")));
        }
        if !self.l4.is_empty() {
            let ip: u64 = self.l4.iter().map(|x| x.1).sum();
            let s: Vec<String> = self
                .l4
                .iter()
                .filter(|x| x.1 > 0)
                .map(|(n, p, b)| {
                    format!(
                        "{n} {} pkts {} bytes",
                        pct(*p, self.packets),
                        pct(*b, self.bytes)
                    )
                })
                .collect();
            l.push(format!("l4  {}  (ip pkts {})", s.join("  "), fmt::int(ip)));
        }
        if !self.top_labels.is_empty() {
            let what = if self.kind == Kind::Csv {
                "proto"
            } else {
                "port "
            };
            let s: Vec<String> = self
                .top_labels
                .iter()
                .map(|(n, p, b)| {
                    format!(
                        "{n} {} pkts {} bytes",
                        pct(*p, self.packets),
                        pct(*b, self.bytes)
                    )
                })
                .collect();
            l.push(format!("{what} {}", s.join("; ")));
        }
        if !self.conv.is_empty() {
            let s: Vec<String> = self
                .conv
                .iter()
                .map(|(n, c)| format!("{n} {}", fmt::int(*c as u64)))
                .collect();
            l.push(format!("conversations  {}", s.join("  ")));
        }
        if !self.endpoints.is_empty() {
            let s: Vec<String> = self
                .endpoints
                .iter()
                .map(|(n, c)| format!("{n} {}", fmt::int(*c as u64)))
                .collect();
            l.push(format!("endpoints      {}", s.join("  ")));
        }
        for (ip, v) in &self.talkers {
            l.push(format!(
                "talker {ip}  tx {} pkts {}  rx {} pkts {}",
                fmt::int(v[0]),
                fmt::size(v[1]),
                fmt::int(v[2]),
                fmt::size(v[3])
            ));
        }
        if let Some(loc) = &self.local {
            let inb = pct(self.rx.1, self.rx.1 + self.tx.1);
            l.push(format!(
                "local {loc}  tx {} pkts {}  rx {} pkts {}  inbound {inb} of directional bytes",
                fmt::int(self.tx.0),
                fmt::size(self.tx.1),
                fmt::int(self.rx.0),
                fmt::size(self.rx.1)
            ));
        }
        if let Some(f) = self.tcp_flags {
            l.push(format!(
                "tcp  SYN {}  SYN+ACK {}  RST {}  FIN {}  zero-window {}",
                fmt::int(f[0]),
                fmt::int(f[1]),
                fmt::int(f[2]),
                fmt::int(f[3]),
                fmt::int(f[4])
            ));
        }
        if let Some((n, b, to)) = &self.acks {
            l.push(format!(
                "out ACK-only  {} pkts {}  ({:.0} B/pkt)  top dst {to}",
                fmt::int(*n),
                fmt::size(*b),
                if *n > 0 { *b as f64 / *n as f64 } else { 0.0 }
            ));
        }
        if let Some(w) = series::window(&self.bins, 0, usize::MAX) {
            l.push(format!(
                "rate/s (all {} s)  mean {:.1}  max {:.1} Mbps @s{}  min {:.1} @s{}",
                w.n, w.mean, w.max.1, w.max.0, w.min.1, w.min.0
            ));
        }
        if let Some((a, b)) = series::active_span(&self.bins, self.opts.active_mbps) {
            l.push(format!(
                "active >= {} Mbps  s{a}..s{b} ({} s)  (seconds are 0-based)",
                self.opts.active_mbps,
                b - a + 1
            ));
        }
        if let Some(w) = self.window() {
            let who = if self.opts.window.is_some() {
                "window"
            } else {
                "active"
            };
            let fl: Vec<String> = w.flagged.iter().take(16).map(|s| s.to_string()).collect();
            l.push(format!(
                "{who} s{}..s{}  mean {:.1} Mbps  sd {:.1}  cv {:.1}%  mu-2sd {:.1}  below {}: {}{}",
                w.a,
                w.b,
                w.mean,
                w.sd,
                w.cv,
                w.thr,
                w.flagged.len(),
                fl.join(","),
                if w.flagged.len() > 16 { ",..." } else { "" }
            ));
        }
        for n in &self.notes {
            l.push(format!("note  {n}"));
        }
        if self.opts.minutes {
            l.push("min   Mbps   pkt/s       MB".to_string());
            for (m, r, p, b) in series::minutes(&self.bins, self.dur_s) {
                l.push(format!("{m:>3} {r:>6.1} {p:>7.0} {:>8.1}", b as f64 / 1e6));
            }
        }
        l
    }

    pub fn json(&self) -> Value {
        let w = self.window().map(|w| {
            json!({"from": w.a, "to": w.b, "mean_mbps": w.mean, "sd": w.sd, "cv_pct": w.cv,
                   "threshold": w.thr, "below": w.flagged})
        });
        json!({
            "kind": match self.kind { Kind::Pcap => "pcap", Kind::Csv => "csv" },
            "name": self.name, "format": self.format, "file_bytes": self.file_bytes,
            "packets": self.packets, "bytes": self.bytes,
            "first_ns": self.first_ns, "last_ns": self.last_ns, "duration_s": self.dur_s,
            "dropped": self.dropped,
            "l3": self.l3.iter().map(|(n,p,b)| json!({"name":n,"packets":p,"bytes":b})).collect::<Vec<_>>(),
            "l4": self.l4.iter().map(|(n,p,b)| json!({"name":n,"packets":p,"bytes":b})).collect::<Vec<_>>(),
            "conversations": self.conv.iter().map(|(n,c)| json!({"name":n,"count":c})).collect::<Vec<_>>(),
            "endpoints": self.endpoints.iter().map(|(n,c)| json!({"name":n,"count":c})).collect::<Vec<_>>(),
            "local": self.local, "tx": [self.tx.0, self.tx.1], "rx": [self.rx.0, self.rx.1],
            "tcp_flags": self.tcp_flags.map(|f| json!({"syn":f[0],"synack":f[1],"rst":f[2],"fin":f[3],"zero_window":f[4]})),
            "out_ack_only": self.acks.as_ref().map(|(n,b,t)| json!({"packets":n,"bytes":b,"top_dst":t})),
            "window": w, "seconds": self.bins.len(), "notes": self.notes,
        })
    }

    /// Deret per detik: sec,pkts,bytes,mbps,rx_bytes,tx_bytes.
    pub fn series_csv(&self) -> String {
        let mut s = String::from("sec,pkts,bytes,mbps,rx_bytes,tx_bytes\n");
        for (i, b) in self.bins.iter().enumerate() {
            let _ = writeln!(
                s,
                "{i},{},{},{:.3},{},{}",
                b.pkts,
                b.bytes,
                series::mbps(b),
                b.rx,
                b.tx
            );
        }
        s
    }
}

/// Urai "A-B" menjadi pasangan detik.
pub fn parse_window(s: &str) -> Result<(usize, usize), String> {
    let bad = || format!("window '{s}' must look like 61-578");
    let (a, b) = s.split_once('-').ok_or_else(bad)?;
    let a: usize = a.trim().parse().map_err(|_| bad())?;
    let b: usize = b.trim().parse().map_err(|_| bad())?;
    if a > b {
        return Err(bad());
    }
    Ok((a, b))
}

/// Urai zona waktu "+7", "-5", "+5:30" menjadi menit.
pub fn parse_tz(s: &str) -> Result<i32, String> {
    let bad = || format!("timezone '{s}' must look like +7, -5 or +5:30");
    let (sign, rest) = match s.as_bytes().first() {
        Some(b'-') => (-1, &s[1..]),
        Some(b'+') => (1, &s[1..]),
        _ => (1, s),
    };
    let (h, m) = rest.split_once(':').unwrap_or((rest, "0"));
    let h: i32 = h.parse().map_err(|_| bad())?;
    let m: i32 = m.parse().map_err(|_| bad())?;
    if !(0..=14).contains(&h) || !(0..60).contains(&m) {
        return Err(bad());
    }
    Ok(sign * (h * 60 + m))
}

#[cfg(test)]
mod tests;
