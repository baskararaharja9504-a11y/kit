//! Akumulator satu-lintasan untuk capture pcap/pcapng.

use crate::capture::{self, Frame};
use crate::decode::{self, ETH_ARP, ETH_IPV4, ETH_IPV6, TCP_ACK, TCP_FIN, TCP_RST, TCP_SYN};
use crate::series::Bins;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::net::IpAddr;

const SET_CAP: usize = 4_000_000;
const MAP_CAP: usize = 1_000_000;

type Ep = (u8, u128, u16);

fn ipk(a: IpAddr) -> (u8, u128) {
    match a {
        IpAddr::V4(x) => (4, u128::from(u32::from(x))),
        IpAddr::V6(x) => (6, u128::from(x)),
    }
}

fn pair<T: Ord>(a: T, b: T) -> (T, T) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn mac(m: [u8; 6]) -> u64 {
    m.iter().fold(0u64, |a, b| (a << 8) | u64::from(*b))
}

#[derive(Default)]
pub struct Capped<T: Hash + Eq> {
    pub set: HashSet<T>,
    pub capped: bool,
}

impl<T: Hash + Eq> Capped<T> {
    fn add(&mut self, v: T) {
        if self.set.len() >= SET_CAP && !self.set.contains(&v) {
            self.capped = true;
        } else {
            self.set.insert(v);
        }
    }
}

#[derive(Default)]
pub struct Acc {
    pub packets: u64,
    pub bytes: u64,
    pub first_rec_ns: Option<u64>,
    pub min_ns: u64,
    pub max_ns: u64,
    pub backwards: u64,
    pub bins: Bins,
    /// IPv4, IPv6, ARP, lain: (paket, byte).
    pub l3: [(u64, u64); 4],
    /// TCP, UDP, ICMP, ICMPv6, lain.
    pub l4: [(u64, u64); 5],
    pub ports: HashMap<(u8, u16), (u64, u64)>,
    pub eth_conv: Capped<(u64, u64)>,
    pub v4_conv: Capped<(u32, u32)>,
    pub v6_conv: Capped<(u128, u128)>,
    pub tcp_conv: Capped<(Ep, Ep)>,
    pub udp_conv: Capped<(Ep, Ep)>,
    pub eth_ep: Capped<u64>,
    pub v4_ep: Capped<u32>,
    pub v6_ep: Capped<u128>,
    pub tcp_ep: Capped<Ep>,
    pub udp_ep: Capped<Ep>,
    /// Per alamat: [paket kirim, byte kirim, paket terima, byte terima].
    pub talkers: HashMap<IpAddr, [u64; 4]>,
    pub talkers_capped: bool,
    pub syn: u64,
    pub synack: u64,
    pub rst: u64,
    pub fin: u64,
    pub zero_window: u64,
    pub local: Option<IpAddr>,
    pub tx: (u64, u64),
    pub rx: (u64, u64),
    /// ACK murni keluar dari `local`, per tujuan: (paket, byte).
    pub acks: HashMap<IpAddr, (u64, u64)>,
}

impl Acc {
    pub fn new(local: Option<IpAddr>) -> Self {
        Self {
            local,
            min_ns: u64::MAX,
            ..Self::default()
        }
    }

    pub fn add(&mut self, f: &Frame<'_>) {
        let len = u64::from(f.orig_len);
        let first = *self.first_rec_ns.get_or_insert(f.ts_ns);
        self.packets += 1;
        self.bytes += len;
        self.min_ns = self.min_ns.min(f.ts_ns);
        self.max_ns = self.max_ns.max(f.ts_ns);
        if f.ts_ns < first {
            self.backwards += 1;
        }
        let p = decode::parse(f.linktype, f.data, f.orig_len);

        let l3 = match p.ethertype {
            ETH_IPV4 => 0,
            ETH_IPV6 => 1,
            ETH_ARP => 2,
            _ => 3,
        };
        self.l3[l3].0 += 1;
        self.l3[l3].1 += len;

        let mut dir_tx = false;
        let mut dir_rx = false;
        if let Some((s, d)) = p.ip {
            if let Some(l) = self.local {
                dir_tx = s == l;
                dir_rx = d == l;
                if dir_tx {
                    self.tx.0 += 1;
                    self.tx.1 += len;
                }
                if dir_rx {
                    self.rx.0 += 1;
                    self.rx.1 += len;
                }
            }
            self.add_talkers(s, d, len);
            let l4 = match p.proto {
                6 => 0,
                17 => 1,
                1 => 2,
                58 => 3,
                _ => 4,
            };
            self.l4[l4].0 += 1;
            self.l4[l4].1 += len;
            match (s, d) {
                (IpAddr::V4(a), IpAddr::V4(b)) => {
                    let (a, b) = (u32::from(a), u32::from(b));
                    self.v4_conv.add(pair(a, b));
                    self.v4_ep.add(a);
                    self.v4_ep.add(b);
                }
                (IpAddr::V6(a), IpAddr::V6(b)) => {
                    let (a, b) = (u128::from(a), u128::from(b));
                    self.v6_conv.add(pair(a, b));
                    self.v6_ep.add(a);
                    self.v6_ep.add(b);
                }
                _ => {}
            }
            if l4 <= 1 {
                self.add_transport(&p, s, d, len, l4 == 0);
            }
            if l4 == 0 {
                self.tcp_flags(&p, d, len, dir_tx);
            }
        }
        if let Some((s, d)) = p.macs {
            let (s, d) = (mac(s), mac(d));
            self.eth_conv.add(pair(s, d));
            self.eth_ep.add(s);
            self.eth_ep.add(d);
        }
        let sec = f.ts_ns.saturating_sub(first) / 1_000_000_000;
        if let Some(b) = self.bins.at(sec) {
            b.pkts += 1;
            b.bytes += len;
            if dir_tx {
                b.tx += len;
            }
            if dir_rx {
                b.rx += len;
            }
        }
    }

    fn add_talkers(&mut self, s: IpAddr, d: IpAddr, len: u64) {
        for (ip, i) in [(s, 0usize), (d, 2usize)] {
            if self.talkers.len() >= MAP_CAP && !self.talkers.contains_key(&ip) {
                self.talkers_capped = true;
                continue;
            }
            let e = self.talkers.entry(ip).or_default();
            e[i] += 1;
            e[i + 1] += len;
        }
    }

    fn add_transport(&mut self, p: &decode::Parsed, s: IpAddr, d: IpAddr, len: u64, tcp: bool) {
        let a = (ipk(s).0, ipk(s).1, p.sport);
        let b = (ipk(d).0, ipk(d).1, p.dport);
        let key = (u8::from(!tcp), p.sport.min(p.dport));
        if self.ports.len() < MAP_CAP || self.ports.contains_key(&key) {
            let e = self.ports.entry(key).or_default();
            e.0 += 1;
            e.1 += len;
        }
        let (conv, ep) = if tcp {
            (&mut self.tcp_conv, &mut self.tcp_ep)
        } else {
            (&mut self.udp_conv, &mut self.udp_ep)
        };
        conv.add(pair(a, b));
        ep.add(a);
        ep.add(b);
    }

    fn tcp_flags(&mut self, p: &decode::Parsed, d: IpAddr, len: u64, dir_tx: bool) {
        let fl = p.flags;
        if fl & (TCP_SYN | TCP_ACK) == TCP_SYN {
            self.syn += 1;
        }
        if fl & (TCP_SYN | TCP_ACK) == (TCP_SYN | TCP_ACK) {
            self.synack += 1;
        }
        if fl & TCP_RST != 0 {
            self.rst += 1;
        }
        if fl & TCP_FIN != 0 {
            self.fin += 1;
        }
        if p.window == 0 && fl & (TCP_SYN | TCP_RST | TCP_FIN) == 0 {
            self.zero_window += 1;
        }
        if dir_tx
            && fl & (TCP_SYN | TCP_FIN | TCP_RST | TCP_ACK) == TCP_ACK
            && p.tcp_payload == Some(0)
            && (self.acks.len() < MAP_CAP || self.acks.contains_key(&d))
        {
            let e = self.acks.entry(d).or_default();
            e.0 += 1;
            e.1 += len;
        }
    }
}

/// Baca capture dari berkas dan akumulasikan.
pub fn run(path: &std::path::Path, local: Option<IpAddr>) -> Result<(Acc, capture::Meta), String> {
    let file =
        std::fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let rd = std::io::BufReader::with_capacity(1 << 20, file);
    let mut acc = Acc::new(local);
    let meta = capture::read(rd, |f| acc.add(f))?;
    Ok((acc, meta))
}
