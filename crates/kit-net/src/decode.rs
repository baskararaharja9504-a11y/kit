//! Dekode minimal Ethernet/VLAN, IPv4, IPv6, TCP, UDP. Tidak pernah panik pada data pendek.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub const ETH_IPV4: u16 = 0x0800;
pub const ETH_ARP: u16 = 0x0806;
pub const ETH_IPV6: u16 = 0x86dd;

pub const TCP_FIN: u8 = 0x01;
pub const TCP_SYN: u8 = 0x02;
pub const TCP_RST: u8 = 0x04;
pub const TCP_ACK: u8 = 0x10;

#[derive(Debug, Default, Clone)]
pub struct Parsed {
    pub macs: Option<([u8; 6], [u8; 6])>,
    /// 0 bila tidak dikenal.
    pub ethertype: u16,
    pub ip: Option<(IpAddr, IpAddr)>,
    /// Protokol lapisan 4 (6 TCP, 17 UDP, 1 ICMP, 58 ICMPv6); 0 bila bukan IP.
    pub proto: u8,
    pub sport: u16,
    pub dport: u16,
    pub flags: u8,
    pub window: u16,
    /// Panjang payload TCP bila bisa dihitung.
    pub tcp_payload: Option<u32>,
}

fn be16(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(o)?, *d.get(o + 1)?]))
}

pub fn parse(link: u16, d: &[u8], orig_len: u32) -> Parsed {
    let mut p = Parsed::default();
    let (et, off) = match link {
        1 => {
            if d.len() < 14 {
                return p;
            }
            let mut dst = [0u8; 6];
            let mut src = [0u8; 6];
            dst.copy_from_slice(&d[0..6]);
            src.copy_from_slice(&d[6..12]);
            p.macs = Some((src, dst));
            let mut et = u16::from_be_bytes([d[12], d[13]]);
            let mut off = 14;
            let mut n = 0;
            while (et == 0x8100 || et == 0x88a8) && n < 4 {
                match be16(d, off + 2) {
                    Some(e) => et = e,
                    None => return p,
                }
                off += 4;
                n += 1;
            }
            (et, off)
        }
        113 => match be16(d, 14) {
            Some(e) => (e, 16),
            None => return p,
        },
        276 => match be16(d, 0) {
            Some(e) => (e, 20),
            None => return p,
        },
        101 => match d.first().map(|b| b >> 4) {
            Some(4) => (ETH_IPV4, 0),
            Some(6) => (ETH_IPV6, 0),
            _ => return p,
        },
        _ => return p,
    };
    p.ethertype = et;
    let l3_len = (orig_len as usize).saturating_sub(off);
    match et {
        ETH_IPV4 => ipv4(&mut p, d, off, l3_len),
        ETH_IPV6 => ipv6(&mut p, d, off, l3_len),
        _ => {}
    }
    p
}

fn ipv4(p: &mut Parsed, d: &[u8], o: usize, l3_len: usize) {
    if d.len() < o + 20 || d[o] >> 4 != 4 {
        return;
    }
    let ihl = usize::from(d[o] & 0x0f) * 4;
    if ihl < 20 {
        return;
    }
    let total = usize::from(be16(d, o + 2).unwrap_or(0));
    // Offload (TSO/LSO) sering mengosongkan panjang total; pakai panjang frame.
    let total = if total == 0 { l3_len } else { total };
    let frag = be16(d, o + 6).unwrap_or(0) & 0x1fff;
    let src = Ipv4Addr::new(d[o + 12], d[o + 13], d[o + 14], d[o + 15]);
    let dst = Ipv4Addr::new(d[o + 16], d[o + 17], d[o + 18], d[o + 19]);
    p.ip = Some((IpAddr::V4(src), IpAddr::V4(dst)));
    p.proto = d[o + 9];
    if frag == 0 {
        l4(p, d, o + ihl, total.saturating_sub(ihl));
    }
}

fn ipv6(p: &mut Parsed, d: &[u8], o: usize, l3_len: usize) {
    if d.len() < o + 40 || d[o] >> 4 != 6 {
        return;
    }
    let mut s = [0u8; 16];
    let mut t = [0u8; 16];
    s.copy_from_slice(&d[o + 8..o + 24]);
    t.copy_from_slice(&d[o + 24..o + 40]);
    p.ip = Some((IpAddr::V6(Ipv6Addr::from(s)), IpAddr::V6(Ipv6Addr::from(t))));
    let plen = usize::from(be16(d, o + 4).unwrap_or(0));
    let mut payload = if plen == 0 {
        l3_len.saturating_sub(40)
    } else {
        plen
    };
    let mut nh = d[o + 6];
    let mut pos = o + 40;
    for _ in 0..8 {
        match nh {
            0 | 43 | 60 => {
                let (Some(&n), Some(&l)) = (d.get(pos), d.get(pos + 1)) else {
                    p.proto = nh;
                    return;
                };
                let len = (usize::from(l) + 1) * 8;
                nh = n;
                pos += len;
                payload = payload.saturating_sub(len);
            }
            44 => {
                let Some(&n) = d.get(pos) else {
                    p.proto = nh;
                    return;
                };
                let off = be16(d, pos + 2).unwrap_or(0) >> 3;
                p.proto = n;
                if off != 0 {
                    return;
                }
                nh = n;
                pos += 8;
                payload = payload.saturating_sub(8);
            }
            _ => break,
        }
    }
    p.proto = nh;
    l4(p, d, pos, payload);
}

fn l4(p: &mut Parsed, d: &[u8], o: usize, payload_len: usize) {
    match p.proto {
        6 => {
            let (Some(s), Some(t)) = (be16(d, o), be16(d, o + 2)) else {
                return;
            };
            p.sport = s;
            p.dport = t;
            if let (Some(&off), Some(&fl)) = (d.get(o + 12), d.get(o + 13)) {
                p.flags = fl;
                p.window = be16(d, o + 14).unwrap_or(0);
                let hl = usize::from(off >> 4) * 4;
                if hl >= 20 {
                    p.tcp_payload = Some(payload_len.saturating_sub(hl) as u32);
                }
            }
        }
        17 => {
            if let (Some(s), Some(t)) = (be16(d, o), be16(d, o + 2)) {
                p.sport = s;
                p.dport = t;
            }
        }
        _ => {}
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn eth(et: u16, payload: &[u8]) -> Vec<u8> {
        let mut v = vec![2, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 1];
        v.extend_from_slice(&et.to_be_bytes());
        v.extend_from_slice(payload);
        v
    }

    pub fn ipv4_tcp(
        src: [u8; 4],
        dst: [u8; 4],
        sp: u16,
        dp: u16,
        flags: u8,
        pay: usize,
    ) -> Vec<u8> {
        let total = (20 + 20 + pay) as u16;
        let mut v = vec![0x45, 0];
        v.extend_from_slice(&total.to_be_bytes());
        v.extend_from_slice(&[0, 0, 0x40, 0, 64, 6, 0, 0]);
        v.extend_from_slice(&src);
        v.extend_from_slice(&dst);
        v.extend_from_slice(&sp.to_be_bytes());
        v.extend_from_slice(&dp.to_be_bytes());
        v.extend_from_slice(&[0; 8]);
        v.push(0x50);
        v.push(flags);
        v.extend_from_slice(&1000u16.to_be_bytes());
        v.extend_from_slice(&[0; 4]);
        v.extend(std::iter::repeat_n(0u8, pay));
        eth(ETH_IPV4, &v)
    }

    pub fn ipv4_udp(src: [u8; 4], dst: [u8; 4], sp: u16, dp: u16, pay: usize) -> Vec<u8> {
        let total = (20 + 8 + pay) as u16;
        let mut v = vec![0x45, 0];
        v.extend_from_slice(&total.to_be_bytes());
        v.extend_from_slice(&[0, 0, 0, 0, 64, 17, 0, 0]);
        v.extend_from_slice(&src);
        v.extend_from_slice(&dst);
        v.extend_from_slice(&sp.to_be_bytes());
        v.extend_from_slice(&dp.to_be_bytes());
        v.extend_from_slice(&((8 + pay) as u16).to_be_bytes());
        v.extend_from_slice(&[0, 0]);
        v.extend(std::iter::repeat_n(0u8, pay));
        eth(ETH_IPV4, &v)
    }

    #[test]
    fn tcp_over_ipv4() {
        let f = ipv4_tcp([10, 0, 0, 1], [10, 0, 0, 2], 5000, 443, TCP_ACK, 100);
        let p = parse(1, &f, f.len() as u32);
        assert_eq!(p.ethertype, ETH_IPV4);
        assert_eq!(p.proto, 6);
        assert_eq!((p.sport, p.dport), (5000, 443));
        assert_eq!(p.flags, TCP_ACK);
        assert_eq!(p.window, 1000);
        assert_eq!(p.tcp_payload, Some(100));
        let (a, b) = p.ip.unwrap();
        assert_eq!(a.to_string(), "10.0.0.1");
        assert_eq!(b.to_string(), "10.0.0.2");
    }

    #[test]
    fn zero_total_length_uses_frame_length() {
        let mut f = ipv4_tcp([1, 1, 1, 1], [2, 2, 2, 2], 1, 2, TCP_ACK, 0);
        f[16] = 0;
        f[17] = 0; // panjang total IP = 0 (offload)
        let p = parse(1, &f, 14 + 20 + 20 + 3000);
        assert_eq!(p.tcp_payload, Some(3000));
    }

    #[test]
    fn vlan_tag_is_skipped() {
        let inner = ipv4_udp([1, 2, 3, 4], [5, 6, 7, 8], 53, 9999, 10);
        let mut f = inner[..12].to_vec();
        f.extend_from_slice(&[0x81, 0x00, 0x00, 0x07]);
        f.extend_from_slice(&inner[12..]);
        let p = parse(1, &f, f.len() as u32);
        assert_eq!(p.proto, 17);
        assert_eq!((p.sport, p.dport), (53, 9999));
    }

    #[test]
    fn ipv6_with_extension_header() {
        let mut v6 = vec![0x60, 0, 0, 0, 0, 28, 0, 64];
        v6.extend_from_slice(&[0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
        v6.extend_from_slice(&[0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2]);
        v6.extend_from_slice(&[17, 0, 0, 0, 0, 0, 0, 0]); // hop-by-hop -> UDP
        v6.extend_from_slice(&[0x13, 0x88, 0x13, 0x89, 0, 8, 0, 0]);
        let f = eth(ETH_IPV6, &v6);
        let p = parse(1, &f, f.len() as u32);
        assert_eq!(p.proto, 17);
        assert_eq!((p.sport, p.dport), (5000, 5001));
        assert!(p.ip.unwrap().0.is_ipv6());
    }

    #[test]
    fn fragments_have_no_ports() {
        let mut f = ipv4_udp([1, 1, 1, 1], [2, 2, 2, 2], 1, 2, 0);
        f[14 + 6] = 0x00;
        f[14 + 7] = 0x10; // offset != 0
        let p = parse(1, &f, f.len() as u32);
        assert_eq!(p.proto, 17);
        assert_eq!((p.sport, p.dport), (0, 0));
    }

    #[test]
    fn short_and_hostile_inputs_are_safe() {
        for link in [1u16, 101, 113, 276, 999] {
            for n in 0..80 {
                let d: Vec<u8> = (0..n).map(|i| (i * 37 % 251) as u8).collect();
                let _ = parse(link, &d, 100);
                let d = vec![0xffu8; n];
                let _ = parse(link, &d, u32::MAX);
            }
        }
    }

    #[test]
    fn arp_is_recognised_without_ip() {
        let f = eth(ETH_ARP, &[0; 28]);
        let p = parse(1, &f, f.len() as u32);
        assert_eq!(p.ethertype, ETH_ARP);
        assert!(p.ip.is_none());
    }
}
