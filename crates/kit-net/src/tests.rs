use super::*;
use crate::capture::tests::{epb, idb, isb, shb};
use crate::decode::tests::{eth, ipv4_tcp, ipv4_udp};
use crate::decode::{ETH_ARP, TCP_ACK, TCP_SYN};
use std::path::PathBuf;

const L: [u8; 4] = [10, 0, 0, 1];
const S: [u8; 4] = [10, 0, 0, 2];
const D: [u8; 4] = [8, 8, 8, 8];
const T0: u64 = 1_795_168_687; // 2026-11-20 09:58:07 UTC

fn tmp(name: &str, bytes: &[u8]) -> PathBuf {
    let p = std::env::temp_dir().join(format!("kitnet-{}-{name}", std::process::id()));
    std::fs::write(&p, bytes).unwrap();
    p
}

/// Capture sintetis: 12 paket, 3 detik, dengan angka yang bisa dihitung tangan.
fn sample() -> (Vec<u8>, u64, u64) {
    let frames: Vec<(u64, Vec<u8>)> = vec![
        (0, ipv4_tcp(L, S, 5000, 443, TCP_SYN, 0)),
        (0, ipv4_tcp(S, L, 443, 5000, TCP_SYN | TCP_ACK, 0)),
        (0, ipv4_tcp(L, S, 5000, 443, TCP_ACK, 0)),
        (1, ipv4_tcp(S, L, 443, 5000, TCP_ACK, 1000)),
        (1, ipv4_tcp(S, L, 443, 5000, TCP_ACK, 1000)),
        (1, ipv4_tcp(L, S, 5000, 443, TCP_ACK, 0)),
        (1, ipv4_udp(L, D, 4000, 53, 30)),
        (1, ipv4_udp(D, L, 53, 4000, 60)),
        (2, ipv4_tcp(S, L, 443, 5000, TCP_ACK, 1000)),
        (2, ipv4_tcp(S, L, 443, 5000, TCP_ACK, 1000)),
        (2, ipv4_tcp(L, S, 5000, 443, TCP_ACK, 0)),
        (2, eth(ETH_ARP, &[0; 28])),
    ];
    let mut b = shb(false);
    b.extend(idb(false, 1, None));
    let mut total = 0u64;
    for (i, (sec, f)) in frames.iter().enumerate() {
        let ticks = (T0 + sec) * 1_000_000 + i as u64 * 1000;
        b.extend(epb(false, 0, ticks, f, f.len() as u32));
        total += f.len() as u64;
    }
    b.extend(isb(false, 0, 5));
    (b, frames.len() as u64, total)
}

fn opts() -> Opts {
    Opts {
        local: Some("10.0.0.1".into()),
        tz_min: 420,
        minutes: true,
        active_mbps: 0.0,
        ..Opts::default()
    }
}

#[test]
fn pcapng_end_to_end_counts() {
    let (bytes, n, total) = sample();
    let p = tmp("a.pcapng", &bytes);
    let s = analyze(&p, &opts()).unwrap();
    assert_eq!(s.kind, Kind::Pcap);
    assert_eq!(s.packets, n);
    assert_eq!(s.bytes, total);
    assert_eq!(s.dropped, Some(5));
    assert_eq!(s.bins.len(), 3);
    assert_eq!(
        s.bins.iter().map(|b| b.pkts).collect::<Vec<_>>(),
        vec![3, 5, 4]
    );
    // l3: 11 IPv4, 1 ARP
    assert_eq!(s.l3[0].1, 11);
    assert_eq!(s.l3[2].1, 1);
    // l4: 9 TCP, 2 UDP
    assert_eq!(s.l4[0].1, 9);
    assert_eq!(s.l4[1].1, 2);
    let conv: std::collections::HashMap<_, _> = s.conv.iter().cloned().collect();
    assert_eq!(conv["ipv4"], 2);
    assert_eq!(conv["tcp"], 1);
    assert_eq!(conv["udp"], 1);
    assert_eq!(conv["ethernet"], 1);
    let ep: std::collections::HashMap<_, _> = s.endpoints.iter().cloned().collect();
    assert_eq!(ep["ipv4"], 3);
    assert_eq!(ep["tcp"], 2);
    assert_eq!(ep["ethernet"], 2);
    let f = s.tcp_flags.unwrap();
    assert_eq!(f, [1, 1, 0, 0, 0]);
    // local 10.0.0.1: kirim = SYN, ACK, ACK, UDP, ACK = 5; terima = 11 - 5 = 6
    assert_eq!(s.tx.0, 5);
    assert_eq!(s.rx.0, 6);
    let (acks, _, to) = s.acks.clone().unwrap();
    assert_eq!(acks, 3);
    assert_eq!(to, "10.0.0.2");
    let _ = std::fs::remove_file(p);
}

#[test]
fn text_summary_has_expected_lines_and_time_zone() {
    let (bytes, _, _) = sample();
    let p = tmp("b.pcapng", &bytes);
    let s = analyze(&p, &opts()).unwrap();
    let l = s.lines();
    assert!(l[0].starts_with("net  "), "{}", l[0]);
    assert!(l[1].contains("2026-11-20 16:58:07"), "{}", l[1]);
    assert!(l[1].contains("+07:00"));
    assert!(l.iter().any(|x| x.starts_with("packets 12")));
    assert!(l.iter().any(|x| x.starts_with("dropped 5")));
    assert!(l.iter().any(|x| x.starts_with("tcp  SYN 1  SYN+ACK 1")));
    assert!(l.iter().any(|x| x.starts_with("out ACK-only  3 pkts")));
    assert!(l.iter().any(|x| x.starts_with("min   Mbps")));
    assert!(l.len() <= 40, "{} lines", l.len());
    let j = s.json();
    assert_eq!(j["packets"], 12);
    assert_eq!(j["dropped"], 5);
    assert_eq!(j["kind"], "pcap");
    let csv = s.series_csv();
    assert_eq!(csv.lines().count(), 4);
    assert!(csv.starts_with("sec,pkts,bytes,mbps"));
    let _ = std::fs::remove_file(p);
}

#[test]
fn without_local_it_guesses_but_skips_direction() {
    let (bytes, _, _) = sample();
    let p = tmp("c.pcapng", &bytes);
    let s = analyze(&p, &Opts::default()).unwrap();
    assert!(s.acks.is_none());
    assert!(
        s.notes.iter().any(|n| n.contains("10.0.0.1")),
        "{:?}",
        s.notes
    );
    assert_eq!(s.tx, (0, 0));
    let _ = std::fs::remove_file(p);
}

#[test]
fn truncated_capture_still_reports() {
    let (bytes, _, _) = sample();
    let p = tmp("d.pcapng", &bytes[..bytes.len() - 70]);
    let s = analyze(&p, &opts()).unwrap();
    assert!(s.packets >= 9 && s.packets < 12, "{}", s.packets);
    assert!(s.notes.iter().any(|n| n.contains("truncated")));
    let _ = std::fs::remove_file(p);
}

#[test]
fn csv_end_to_end_and_partial_note() {
    let csv = "\"No.\",\"Time\",\"Source\",\"Destination\",\"Protocol\",\"Length\",\"Info\"\n\
\"1\",\"0.000000\",\"10.0.0.1\",\"10.0.0.2\",\"TCP\",\"66\",\"x\"\n\
\"2\",\"0.400000\",\"10.0.0.2\",\"10.0.0.1\",\"TLSv1.3\",\"1514\",\"y\"\n\
\"9\",\"2.900000\",\"10.0.0.2\",\"10.0.0.1\",\"TLSv1.3\",\"1514\",\"z\"\n";
    let p = tmp("e.csv", csv.as_bytes());
    let s = analyze(&p, &opts()).unwrap();
    assert_eq!(s.kind, Kind::Csv);
    assert_eq!(s.packets, 3);
    assert_eq!(s.bytes, 66 + 1514 + 1514);
    assert!((s.dur_s - 2.9).abs() < 1e-9);
    assert_eq!(s.bins.len(), 3);
    assert!(
        s.notes.iter().any(|n| n.contains("partial")),
        "{:?}",
        s.notes
    );
    assert_eq!(s.top_labels[0].0, "TLSv1.3");
    assert_eq!(s.tx, (1, 66));
    let _ = std::fs::remove_file(p);
}

#[test]
fn bad_inputs_are_clean_errors() {
    let p = tmp("f.pcapng", b"not a capture at all");
    assert!(analyze(&p, &Opts::default()).is_err());
    let _ = std::fs::remove_file(p);
    assert!(analyze(
        &std::env::temp_dir().join("kitnet-none.pcapng"),
        &Opts::default()
    )
    .is_err());
    assert!(analyze(&std::env::temp_dir(), &Opts::default()).is_err());
    let (bytes, _, _) = sample();
    let p = tmp("g.pcapng", &bytes);
    let o = Opts {
        local: Some("not-an-ip".into()),
        ..Opts::default()
    };
    assert!(analyze(&p, &o).is_err());
    let _ = std::fs::remove_file(p);
}

#[test]
fn argument_parsers() {
    assert_eq!(parse_window("61-578").unwrap(), (61, 578));
    assert!(parse_window("578-61").is_err());
    assert!(parse_window("a-b").is_err());
    assert!(parse_window("5").is_err());
    assert_eq!(parse_tz("+7").unwrap(), 420);
    assert_eq!(parse_tz("-5").unwrap(), -300);
    assert_eq!(parse_tz("+5:30").unwrap(), 330);
    assert_eq!(parse_tz("0").unwrap(), 0);
    assert!(parse_tz("+25").is_err());
    assert!(parse_tz("x").is_err());
}
