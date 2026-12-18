//! Pembaca capture streaming: pcap klasik dan pcapng (kedua urutan byte).
//!
//! Tidak memuat berkas ke memori; satu buffer dipakai ulang untuk setiap blok.

use std::io::{self, Read};

/// Batas wajar satu blok/rekaman; di atas ini berkas dianggap rusak.
const MAX_BLOCK: u32 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
enum Res {
    Dec(u8),
    Bin(u8),
}

impl Res {
    fn from_opt(v: u8) -> Self {
        let e = v & 0x7f;
        if v & 0x80 == 0 {
            Res::Dec(e)
        } else {
            Res::Bin(e)
        }
    }

    fn to_ns(self, t: u64) -> u64 {
        match self {
            Res::Dec(e) if e <= 9 => t.saturating_mul(10u64.pow(9 - u32::from(e))),
            Res::Dec(e) => t / 10u64.checked_pow(u32::from(e) - 9).unwrap_or(u64::MAX),
            Res::Bin(e) => ((u128::from(t) * 1_000_000_000) >> e.min(100)) as u64,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Iface {
    pub linktype: u16,
    pub snaplen: u32,
    res: Res,
}

/// Satu paket yang dibaca. `data` hanya valid selama callback.
pub struct Frame<'a> {
    pub ts_ns: u64,
    pub orig_len: u32,
    pub linktype: u16,
    pub data: &'a [u8],
}

#[derive(Debug, Default)]
pub struct Meta {
    pub format: &'static str,
    pub big_endian: bool,
    pub ifaces: Vec<Iface>,
    /// Jumlah paket yang dibuang saat capture (isb_ifdrop, dijumlah semua antarmuka).
    pub dropped: Option<u64>,
    pub truncated: bool,
    pub warning: Option<String>,
    pub sections: u32,
}

fn fill<R: Read>(r: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

#[derive(Clone, Copy)]
pub(crate) struct En(bool); // true = big endian

impl En {
    fn u16(self, b: &[u8]) -> u16 {
        let a = [b[0], b[1]];
        if self.0 {
            u16::from_be_bytes(a)
        } else {
            u16::from_le_bytes(a)
        }
    }
    fn u32(self, b: &[u8]) -> u32 {
        let a = [b[0], b[1], b[2], b[3]];
        if self.0 {
            u32::from_be_bytes(a)
        } else {
            u32::from_le_bytes(a)
        }
    }
    fn u64(self, b: &[u8]) -> u64 {
        let mut a = [0u8; 8];
        a.copy_from_slice(&b[..8]);
        if self.0 {
            u64::from_be_bytes(a)
        } else {
            u64::from_le_bytes(a)
        }
    }
}

/// Baca seluruh capture; panggil `f` untuk tiap paket.
pub fn read<R: Read>(mut r: R, mut f: impl FnMut(&Frame<'_>)) -> Result<Meta, String> {
    let mut magic = [0u8; 4];
    let n = fill(&mut r, &mut magic).map_err(|e| format!("read error: {e}"))?;
    if n < 4 {
        return Err("not a capture file (too short)".into());
    }
    let r = io::Cursor::new(magic).chain(r);
    match u32::from_le_bytes(magic) {
        0x0A0D_0D0A => read_ng(r, &mut f),
        0xa1b2_c3d4 | 0xd4c3_b2a1 | 0xa1b2_3c4d | 0x4d3c_b2a1 => read_pcap(r, &mut f),
        _ => Err("not a pcap or pcapng file (unknown magic)".into()),
    }
}

fn read_pcap<R: Read>(mut r: R, f: &mut impl FnMut(&Frame<'_>)) -> Result<Meta, String> {
    let mut h = [0u8; 24];
    if fill(&mut r, &mut h).map_err(|e| e.to_string())? < 24 {
        return Err("pcap header truncated".into());
    }
    let (big, nano) = match u32::from_le_bytes([h[0], h[1], h[2], h[3]]) {
        0xa1b2_c3d4 => (false, false),
        0xd4c3_b2a1 => (true, false),
        0xa1b2_3c4d => (false, true),
        _ => (true, true),
    };
    let en = En(big);
    let snaplen = en.u32(&h[16..]);
    let linktype = (en.u32(&h[20..]) & 0xffff) as u16;
    let mut meta = Meta {
        format: "pcap",
        big_endian: big,
        sections: 1,
        ifaces: vec![Iface {
            linktype,
            snaplen,
            res: Res::Dec(if nano { 9 } else { 6 }),
        }],
        ..Meta::default()
    };
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let mut rh = [0u8; 16];
        match fill(&mut r, &mut rh).map_err(|e| e.to_string())? {
            0 => break,
            16 => {}
            _ => {
                meta.truncated = true;
                break;
            }
        }
        let incl = en.u32(&rh[8..]);
        let orig = en.u32(&rh[12..]);
        if incl > MAX_BLOCK {
            meta.warning = Some(format!("record length {incl} implausible; stopped"));
            break;
        }
        buf.resize(incl as usize, 0);
        if fill(&mut r, &mut buf).map_err(|e| e.to_string())? < incl as usize {
            meta.truncated = true;
            break;
        }
        let ts = u64::from(en.u32(&rh[0..])) * 1_000_000_000
            + if nano {
                u64::from(en.u32(&rh[4..]))
            } else {
                u64::from(en.u32(&rh[4..])) * 1000
            };
        f(&Frame {
            ts_ns: ts,
            orig_len: orig,
            linktype,
            data: &buf,
        });
    }
    Ok(meta)
}

fn pad4(n: usize) -> usize {
    (n + 3) & !3
}

/// Iterasi opsi pcapng: (kode, nilai).
fn options(en: En, mut b: &[u8]) -> Vec<(u16, &[u8])> {
    let mut v = Vec::new();
    while b.len() >= 4 {
        let code = en.u16(b);
        let len = en.u16(&b[2..]) as usize;
        if code == 0 {
            break;
        }
        let end = 4 + len;
        if end > b.len() {
            break;
        }
        v.push((code, &b[4..end]));
        b = &b[pad4(end).min(b.len())..];
    }
    v
}

fn read_ng<R: Read>(mut r: R, f: &mut impl FnMut(&Frame<'_>)) -> Result<Meta, String> {
    let mut meta = Meta {
        format: "pcapng",
        ..Meta::default()
    };
    let mut en = En(false);
    let mut buf: Vec<u8> = Vec::new();
    let mut section_drops: Vec<Option<u64>> = Vec::new();
    let mut carried: u64 = 0;
    let mut any_drop = false;
    let mut last_ts = 0u64;
    loop {
        let mut hdr = [0u8; 8];
        match fill(&mut r, &mut hdr).map_err(|e| e.to_string())? {
            0 => break,
            8 => {}
            _ => {
                meta.truncated = true;
                break;
            }
        }
        if hdr[..4] == [0x0A, 0x0D, 0x0D, 0x0A] {
            // Section Header Block: urutan byte ditentukan oleh byte-order magic.
            let mut bom = [0u8; 4];
            if fill(&mut r, &mut bom).map_err(|e| e.to_string())? < 4 {
                if meta.sections == 0 {
                    return Err("pcapng header truncated".into());
                }
                meta.truncated = true;
                break;
            }
            en = match bom {
                [0x4D, 0x3C, 0x2B, 0x1A] => En(false),
                [0x1A, 0x2B, 0x3C, 0x4D] => En(true),
                _ => {
                    if meta.sections == 0 {
                        return Err("pcapng byte-order magic invalid".into());
                    }
                    meta.warning = Some("bad section header; stopped".into());
                    break;
                }
            };
            let total = en.u32(&hdr[4..]);
            if !(28..=MAX_BLOCK).contains(&total) {
                if meta.sections == 0 {
                    return Err("pcapng section header length invalid".into());
                }
                meta.warning = Some("bad section header length; stopped".into());
                break;
            }
            buf.resize(total as usize - 12, 0);
            if fill(&mut r, &mut buf).map_err(|e| e.to_string())? < buf.len() {
                meta.truncated = true;
                break;
            }
            carried += section_drops.iter().flatten().sum::<u64>();
            any_drop |= section_drops.iter().any(Option::is_some);
            section_drops.clear();
            meta.ifaces.clear();
            meta.sections += 1;
            meta.big_endian = en.0;
            continue;
        }
        if meta.sections == 0 {
            return Err("pcapng must start with a section header".into());
        }
        let btype = en.u32(&hdr[..4]);
        let total = en.u32(&hdr[4..]);
        if !(12..=MAX_BLOCK).contains(&total) {
            meta.warning = Some(format!("block length {total} implausible; stopped"));
            break;
        }
        buf.resize(total as usize - 8, 0);
        if fill(&mut r, &mut buf).map_err(|e| e.to_string())? < buf.len() {
            meta.truncated = true;
            break;
        }
        let body = &buf[..buf.len() - 4];
        match btype {
            1 if body.len() >= 8 => {
                let mut res = Res::Dec(6);
                for (code, v) in options(en, &body[8..]) {
                    if code == 9 && !v.is_empty() {
                        res = Res::from_opt(v[0]);
                    }
                }
                meta.ifaces.push(Iface {
                    linktype: en.u16(body),
                    snaplen: en.u32(&body[4..]),
                    res,
                });
                section_drops.push(None);
            }
            6 if body.len() >= 20 => {
                let id = en.u32(body) as usize;
                let ticks = (u64::from(en.u32(&body[4..])) << 32) | u64::from(en.u32(&body[8..]));
                let cap = en.u32(&body[12..]) as usize;
                let orig = en.u32(&body[16..]);
                if 20 + cap > body.len() {
                    meta.warning = Some("packet longer than its block; stopped".into());
                    break;
                }
                let (link, res) = meta
                    .ifaces
                    .get(id)
                    .map_or((1, Res::Dec(6)), |i| (i.linktype, i.res));
                last_ts = res.to_ns(ticks);
                f(&Frame {
                    ts_ns: last_ts,
                    orig_len: orig,
                    linktype: link,
                    data: &body[20..20 + cap],
                });
            }
            3 if body.len() >= 4 => {
                let orig = en.u32(body);
                let (link, snap) = meta
                    .ifaces
                    .first()
                    .map_or((1, u32::MAX), |i| (i.linktype, i.snaplen));
                let cap = (body.len() - 4).min(orig.min(snap) as usize);
                f(&Frame {
                    ts_ns: last_ts,
                    orig_len: orig,
                    linktype: link,
                    data: &body[4..4 + cap],
                });
            }
            5 if body.len() >= 12 => {
                let id = en.u32(body) as usize;
                for (code, v) in options(en, &body[12..]) {
                    if code == 5 && v.len() >= 8 {
                        if let Some(slot) = section_drops.get_mut(id) {
                            *slot = Some(en.u64(v));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let total: u64 = carried + section_drops.iter().flatten().sum::<u64>();
    if any_drop || section_drops.iter().any(Option::is_some) {
        meta.dropped = Some(total);
    }
    Ok(meta)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn ng_block(en: En, btype: u32, body: &[u8]) -> Vec<u8> {
        let mut b = body.to_vec();
        while !b.len().is_multiple_of(4) {
            b.push(0);
        }
        let total = (b.len() + 12) as u32;
        let w = |v: u32| {
            if en.0 {
                v.to_be_bytes()
            } else {
                v.to_le_bytes()
            }
        };
        let mut out = Vec::new();
        out.extend_from_slice(&w(btype));
        out.extend_from_slice(&w(total));
        out.extend_from_slice(&b);
        out.extend_from_slice(&w(total));
        out
    }

    fn w32(en: En, v: u32) -> [u8; 4] {
        if en.0 {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }
    fn w16(en: En, v: u16) -> [u8; 2] {
        if en.0 {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }

    pub fn shb(big: bool) -> Vec<u8> {
        let en = En(big);
        let mut body = Vec::new();
        body.extend_from_slice(&w32(en, 0x1A2B_3C4D));
        body.extend_from_slice(&w16(en, 1));
        body.extend_from_slice(&w16(en, 0));
        body.extend_from_slice(&[0xff; 8]);
        ng_block(en, 0x0A0D_0D0A, &body)
    }

    pub fn idb(big: bool, link: u16, tsresol: Option<u8>) -> Vec<u8> {
        let en = En(big);
        let mut body = Vec::new();
        body.extend_from_slice(&w16(en, link));
        body.extend_from_slice(&w16(en, 0));
        body.extend_from_slice(&w32(en, 65535));
        if let Some(t) = tsresol {
            body.extend_from_slice(&w16(en, 9));
            body.extend_from_slice(&w16(en, 1));
            body.extend_from_slice(&[t, 0, 0, 0]);
            body.extend_from_slice(&[0, 0, 0, 0]);
        }
        ng_block(en, 1, &body)
    }

    pub fn epb(big: bool, iface: u32, ticks: u64, data: &[u8], orig: u32) -> Vec<u8> {
        let en = En(big);
        let mut body = Vec::new();
        body.extend_from_slice(&w32(en, iface));
        body.extend_from_slice(&w32(en, (ticks >> 32) as u32));
        body.extend_from_slice(&w32(en, ticks as u32));
        body.extend_from_slice(&w32(en, data.len() as u32));
        body.extend_from_slice(&w32(en, orig));
        body.extend_from_slice(data);
        ng_block(en, 6, &body)
    }

    pub fn isb(big: bool, iface: u32, drop: u64) -> Vec<u8> {
        let en = En(big);
        let mut body = Vec::new();
        body.extend_from_slice(&w32(en, iface));
        body.extend_from_slice(&[0; 8]);
        body.extend_from_slice(&w16(en, 5));
        body.extend_from_slice(&w16(en, 8));
        body.extend_from_slice(&if en.0 {
            drop.to_be_bytes()
        } else {
            drop.to_le_bytes()
        });
        body.extend_from_slice(&[0, 0, 0, 0]);
        ng_block(en, 5, &body)
    }

    fn collect(bytes: &[u8]) -> (Meta, Vec<(u64, u32, usize)>) {
        let mut v = Vec::new();
        let m = read(bytes, |f| v.push((f.ts_ns, f.orig_len, f.data.len()))).unwrap();
        (m, v)
    }

    #[test]
    fn ng_little_endian_microseconds_and_drops() {
        let mut b = shb(false);
        b.extend(idb(false, 1, None));
        b.extend(epb(false, 0, 1_500_000, &[1; 60], 60));
        b.extend(epb(false, 0, 2_000_000, &[2; 61], 1500));
        b.extend(isb(false, 0, 7));
        let (m, v) = collect(&b);
        assert_eq!(m.format, "pcapng");
        assert!(!m.big_endian && !m.truncated && m.warning.is_none());
        assert_eq!(v, vec![(1_500_000_000, 60, 60), (2_000_000_000, 1500, 61)]);
        assert_eq!(m.dropped, Some(7));
        assert_eq!(m.ifaces.len(), 1);
    }

    #[test]
    fn ng_big_endian_nanoseconds() {
        let mut b = shb(true);
        b.extend(idb(true, 1, Some(9)));
        b.extend(epb(true, 0, 1_234_567_891, &[0; 20], 20));
        let (m, v) = collect(&b);
        assert!(m.big_endian);
        assert_eq!(v, vec![(1_234_567_891, 20, 20)]);
        assert_eq!(m.dropped, None);
    }

    #[test]
    fn ng_binary_resolution() {
        // 2^-10 s per tick: 1024 ticks = 1 s
        let mut b = shb(false);
        b.extend(idb(false, 1, Some(0x80 | 10)));
        b.extend(epb(false, 0, 1024, &[0; 4], 4));
        let (_, v) = collect(&b);
        assert_eq!(v[0].0, 1_000_000_000);
    }

    #[test]
    fn ng_truncated_and_garbage_do_not_panic() {
        let mut b = shb(false);
        b.extend(idb(false, 1, None));
        b.extend(epb(false, 0, 1, &[0; 40], 40));
        let cut = b.len() - 10;
        let (m, v) = collect(&b[..cut]);
        assert!(m.truncated);
        assert!(v.is_empty());
        assert!(read(&b"hello world"[..], |_| {}).is_err());
        assert!(read(&b""[..], |_| {}).is_err());
        let mut bad = shb(false);
        bad.extend_from_slice(&[6, 0, 0, 0, 0xff, 0xff, 0xff, 0x7f, 0, 0, 0, 0]);
        let (m, _) = collect(&bad);
        assert!(m.warning.is_some());
    }

    #[test]
    fn ng_multiple_sections_sum_drops() {
        let mut b = shb(false);
        b.extend(idb(false, 1, None));
        b.extend(isb(false, 0, 3));
        b.extend(shb(false));
        b.extend(idb(false, 1, None));
        b.extend(epb(false, 0, 5, &[0; 8], 8));
        b.extend(isb(false, 0, 4));
        let (m, v) = collect(&b);
        assert_eq!(m.sections, 2);
        assert_eq!(v.len(), 1);
        assert_eq!(m.dropped, Some(7));
    }

    #[test]
    fn classic_pcap_both_endians_and_nanos() {
        let mk = |big: bool, nano: bool| {
            let w32 = |v: u32| {
                if big {
                    v.to_be_bytes()
                } else {
                    v.to_le_bytes()
                }
            };
            let w16 = |v: u16| {
                if big {
                    v.to_be_bytes()
                } else {
                    v.to_le_bytes()
                }
            };
            let mut b = Vec::new();
            b.extend_from_slice(&w32(if nano { 0xa1b2_3c4d } else { 0xa1b2_c3d4 }));
            b.extend_from_slice(&w16(2));
            b.extend_from_slice(&w16(4));
            b.extend_from_slice(&[0; 8]);
            b.extend_from_slice(&w32(65535));
            b.extend_from_slice(&w32(1));
            b.extend_from_slice(&w32(10));
            b.extend_from_slice(&w32(500));
            b.extend_from_slice(&w32(3));
            b.extend_from_slice(&w32(900));
            b.extend_from_slice(&[9, 9, 9]);
            b
        };
        let (m, v) = collect(&mk(false, false));
        assert_eq!(m.format, "pcap");
        assert_eq!(v, vec![(10_000_500_000, 900, 3)]);
        let (_, v) = collect(&mk(true, true));
        assert_eq!(v, vec![(10_000_000_500, 900, 3)]);
    }
}
