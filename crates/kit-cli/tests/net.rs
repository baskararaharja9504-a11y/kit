//! Tes end-to-end `kit net`. Capture dibangun sintetis di dalam tes (tanpa berkas nyata).

mod common;
use common::*;
use std::fs;

fn blk(btype: u32, body: &[u8]) -> Vec<u8> {
    let mut b = body.to_vec();
    while !b.len().is_multiple_of(4) {
        b.push(0);
    }
    let total = (b.len() + 12) as u32;
    let mut o = Vec::new();
    o.extend_from_slice(&btype.to_le_bytes());
    o.extend_from_slice(&total.to_le_bytes());
    o.extend_from_slice(&b);
    o.extend_from_slice(&total.to_le_bytes());
    o
}

fn tcp_frame(src: [u8; 4], dst: [u8; 4], ports: (u16, u16), flags: u8, pay: usize) -> Vec<u8> {
    let total = (40 + pay) as u16;
    let mut v = vec![2, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 1, 8, 0, 0x45, 0];
    v.extend_from_slice(&total.to_be_bytes());
    v.extend_from_slice(&[0, 0, 0x40, 0, 64, 6, 0, 0]);
    v.extend_from_slice(&src);
    v.extend_from_slice(&dst);
    v.extend_from_slice(&ports.0.to_be_bytes());
    v.extend_from_slice(&ports.1.to_be_bytes());
    v.extend_from_slice(&[0; 8]);
    v.extend_from_slice(&[0x50, flags, 0x03, 0xe8, 0, 0, 0, 0]);
    v.extend(std::iter::repeat_n(0u8, pay));
    v
}

/// 3 detik; 6 paket per detik: 2 paket data masuk (1054 B) dan 1 ACK keluar (54 B), dst.
fn capture() -> Vec<u8> {
    let mut shb = Vec::new();
    shb.extend_from_slice(&0x1A2B_3C4Du32.to_le_bytes());
    shb.extend_from_slice(&[1, 0, 0, 0]);
    shb.extend_from_slice(&[0xff; 8]);
    let mut c = blk(0x0A0D_0D0A, &shb);
    let mut idb = vec![1, 0, 0, 0];
    idb.extend_from_slice(&65535u32.to_le_bytes());
    c.extend(blk(1, &idb));
    let (l, s) = ([10, 0, 0, 1], [10, 0, 0, 2]);
    let mut n = 0u64;
    for sec in 0..3u64 {
        for k in 0..3 {
            let f = if k == 2 {
                tcp_frame(l, s, (5000, 443), 0x10, 0)
            } else {
                tcp_frame(s, l, (443, 5000), 0x10, 1000)
            };
            let ticks = (1_795_168_687 + sec) * 1_000_000 + n * 100;
            n += 1;
            let mut body = Vec::new();
            body.extend_from_slice(&0u32.to_le_bytes());
            body.extend_from_slice(&((ticks >> 32) as u32).to_le_bytes());
            body.extend_from_slice(&(ticks as u32).to_le_bytes());
            body.extend_from_slice(&(f.len() as u32).to_le_bytes());
            body.extend_from_slice(&(f.len() as u32).to_le_bytes());
            body.extend_from_slice(&f);
            c.extend(blk(6, &body));
        }
    }
    c
}

#[test]
fn summary_numbers_are_exact() {
    let w = Work::new("net1");
    fs::write(w.path("a.pcapng"), capture()).unwrap();
    let o = w
        .kit(&[
            "net",
            "a.pcapng",
            "--local",
            "10.0.0.1",
            "--tz",
            "+7",
            "--minutes",
        ])
        .ok();
    // 9 paket: 6 x 1054 B masuk + 3 x 54 B keluar
    assert!(o.contains("packets 9  bytes 6,486 (6.5 kB)"), "{o}");
    assert!(o.contains("2026-11-20 16:58:07"), "{o}");
    assert!(
        o.contains("local 10.0.0.1  tx 3 pkts 162 B  rx 6 pkts 6.3 kB"),
        "{o}"
    );
    assert!(
        o.contains("out ACK-only  3 pkts 162 B  (54 B/pkt)  top dst 10.0.0.2"),
        "{o}"
    );
    assert!(
        o.contains("conversations  ethernet 1  ipv4 1  tcp 1"),
        "{o}"
    );
    assert!(o.lines().count() <= 40);
}

#[test]
fn json_series_and_overwrite_rules() {
    let w = Work::new("net2");
    fs::write(w.path("a.pcapng"), capture()).unwrap();
    let j = w
        .kit(&["net", "a.pcapng", "--json", "--series", "s.csv"])
        .ok();
    let v: serde_json::Value = serde_json::from_str(&j).unwrap();
    assert_eq!(v["packets"], 9);
    assert_eq!(v["bytes"], 6486);
    let s = fs::read_to_string(w.path("s.csv")).unwrap();
    assert_eq!(s.lines().count(), 4);
    assert!(s.lines().nth(1).unwrap().starts_with("0,3,2162,"));
    let again = w.kit(&["net", "a.pcapng", "--series", "s.csv"]);
    assert_eq!(again.code(), 1);
    assert!(again.err().contains("--force"));
    w.kit(&["net", "a.pcapng", "--series", "s.csv", "--force"])
        .ok();
}

#[test]
fn bad_input_and_bad_flags() {
    let w = Work::new("net3");
    fs::write(w.path("junk.pcapng"), b"this is not a capture").unwrap();
    let r = w.kit(&["net", "junk.pcapng"]);
    assert_eq!(r.code(), 2);
    assert!(r.err().starts_with("error:"), "{}", r.err());
    assert_eq!(w.kit(&["net", "missing.pcap"]).code(), 2);
    fs::write(w.path("a.pcapng"), capture()).unwrap();
    assert_eq!(w.kit(&["net", "a.pcapng", "--window", "9-1"]).code(), 1);
    assert_eq!(w.kit(&["net", "a.pcapng", "--tz", "+99"]).code(), 1);
    assert_eq!(w.kit(&["net", "a.pcapng", "--local", "nope"]).code(), 2);
    assert_eq!(w.kit(&["net"]).code(), 1);
}

#[test]
fn csv_export_is_summarised_and_flagged_as_partial() {
    let w = Work::new("net4");
    let csv = "\"No.\",\"Time\",\"Source\",\"Destination\",\"Protocol\",\"Length\",\"Info\"\n\
\"1\",\"0.000000\",\"10.0.0.1\",\"10.0.0.2\",\"TCP\",\"66\",\"a, b\"\n\
\"5\",\"1.500000\",\"10.0.0.2\",\"10.0.0.1\",\"TLSv1.3\",\"1514\",\"c\"\n";
    fs::write(w.path("e.csv"), csv).unwrap();
    let o = w.kit(&["net", "e.csv"]).ok();
    assert!(o.contains("packets 2  bytes 1,580"), "{o}");
    assert!(o.contains("partial"), "{o}");
}

#[test]
fn guide_lists_net() {
    let w = Work::new("net5");
    assert!(w.kit(&["guide"]).ok().contains("net <capture>"));
    let g = w.kit(&["guide", "net"]).ok();
    assert!(g.contains("kit net") && g.lines().count() <= 40);
}
