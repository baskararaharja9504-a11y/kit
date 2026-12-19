//! `subnet.*`: IPv4 CIDR, VLSM dan pemecahan blok.

use crate::num::{input, kv, parse_u64};
use crate::{CalcError, CalcResult};
use serde_json::json;

fn bad_ip(s: &str) -> CalcError {
    CalcError::Input(format!("bad IPv4 address '{s}'"))
}

fn parse_ip(s: &str) -> Result<u32, CalcError> {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 4 {
        return Err(bad_ip(s));
    }
    let mut v = 0u32;
    for p in parts {
        if p.is_empty() || p.len() > 3 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad_ip(s));
        }
        let o: u32 = p.parse().map_err(|_| bad_ip(s))?;
        if o > 255 {
            return Err(bad_ip(s));
        }
        v = (v << 8) | o;
    }
    Ok(v)
}

fn parse_prefix(s: &str) -> Result<u8, CalcError> {
    s.parse::<u8>()
        .ok()
        .filter(|p| *p <= 32)
        .ok_or_else(|| CalcError::Input(format!("bad prefix '{s}' (0 to 32)")))
}

fn parse_cidr(s: &str) -> Result<(u32, u8), CalcError> {
    let Some((ip, p)) = s.split_once('/') else {
        return input(format!("'{s}' is not CIDR (expected a.b.c.d/prefix)"));
    };
    Ok((parse_ip(ip)?, parse_prefix(p)?))
}

fn ip_str(v: u32) -> String {
    format!(
        "{}.{}.{}.{}",
        v >> 24,
        (v >> 16) & 255,
        (v >> 8) & 255,
        v & 255
    )
}

fn mask(p: u8) -> u32 {
    if p == 0 {
        0
    } else {
        u32::MAX << (32 - u32::from(p))
    }
}

/// Alamat host pertama dan terakhir; /31 dan /32 memakai seluruh blok (RFC 3021).
fn host_range(net: u32, bcast: u32, p: u8) -> (u32, u32) {
    match p {
        31 | 32 => (net, bcast),
        _ => (net + 1, bcast - 1),
    }
}

fn host_count(p: u8) -> u64 {
    match p {
        32 => 1,
        31 => 2,
        _ => (1u64 << (32 - u32::from(p))) - 2,
    }
}

pub fn info(args: &[String]) -> Result<CalcResult, CalcError> {
    let (ip, p) = parse_cidr(&args[0])?;
    let m = mask(p);
    let (net, bcast) = (ip & m, (ip & m) | !m);
    let (first, last) = host_range(net, bcast, p);
    let o1 = ip >> 24;
    let class = match o1 {
        0..=127 => "A",
        128..=191 => "B",
        192..=223 => "C",
        224..=239 => "D (multicast)",
        _ => "E",
    };
    let kind = if o1 == 127 {
        "loopback"
    } else if o1 == 10 || (ip >> 20) == 0xAC1 || (ip >> 16) == 0xC0A8 {
        "privat (RFC 1918)"
    } else if (ip >> 16) == 0xA9FE {
        "link-local"
    } else {
        "publik"
    };
    let hosts = host_count(p);
    let lines = vec![
        kv("alamat / prefix", format!("{}/{p}", ip_str(ip))),
        kv("netmask", ip_str(m)),
        kv("wildcard", ip_str(!m)),
        kv("network", ip_str(net)),
        kv("broadcast", ip_str(bcast)),
        kv(
            "host pertama - terakhir",
            format!("{} - {}", ip_str(first), ip_str(last)),
        ),
        kv("jumlah host", hosts.to_string()),
        kv("kelas / jenis", format!("{class} / {kind}")),
    ];
    let json = json!({
        "address": ip_str(ip), "prefix": p, "netmask": ip_str(m), "wildcard": ip_str(!m),
        "network": ip_str(net), "broadcast": ip_str(bcast),
        "first": ip_str(first), "last": ip_str(last), "hosts": hosts,
    });
    Ok(CalcResult { lines, json })
}

pub fn vlsm(args: &[String]) -> Result<CalcResult, CalcError> {
    let (ip, p) = parse_cidr(&args[0])?;
    let net = ip & mask(p);
    let total = 1u64 << (32 - u32::from(p));
    let mut reqs: Vec<(usize, u64)> = Vec::new();
    for (i, a) in args[1..].iter().enumerate() {
        let h = parse_u64(a)?;
        if h == 0 || h > total {
            return input(format!("host count '{a}' must be between 1 and {total}"));
        }
        reqs.push((i + 1, h));
    }
    reqs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let sizes: Vec<u64> = reqs.iter().map(|r| (r.1 + 2).next_power_of_two()).collect();
    let need: u64 = sizes.iter().sum();
    if need > total {
        return input(format!(
            "does not fit: {need} addresses needed, the block has {total}"
        ));
    }
    let mut lines = vec![format!(
        "blok {}/{p}: {total} alamat; urut dari permintaan terbesar",
        ip_str(net)
    )];
    let mut rows = Vec::new();
    let mut off = 0u64;
    for ((idx, h), size) in reqs.iter().zip(&sizes) {
        let start = net + u32::try_from(off).unwrap_or(0);
        let bits = size.trailing_zeros();
        let pre = u8::try_from(32 - bits).unwrap_or(32);
        let bcast = start + u32::try_from(size - 1).unwrap_or(0);
        let (first, last) = host_range(start, bcast, pre);
        lines.push(format!(
            "#{idx} butuh {h} -> {}/{pre} ({} host) {} - {} bc {}",
            ip_str(start),
            size - 2,
            ip_str(first),
            ip_str(last),
            ip_str(bcast)
        ));
        rows.push(json!({
            "request": idx, "hosts_needed": h, "network": ip_str(start), "prefix": pre,
            "usable": size - 2, "first": ip_str(first), "last": ip_str(last),
            "broadcast": ip_str(bcast),
        }));
        off += size;
    }
    lines.push(format!(
        "terpakai {off} dari {total} alamat; sisa {} (mulai {})",
        total - off,
        ip_str(net + u32::try_from(off.min(total - 1)).unwrap_or(0))
    ));
    Ok(CalcResult {
        lines,
        json: json!({"block": format!("{}/{p}", ip_str(net)), "allocations": rows,
                     "used": off, "total": total}),
    })
}

pub fn split(args: &[String]) -> Result<CalcResult, CalcError> {
    let (ip, p) = parse_cidr(&args[0])?;
    let np = parse_prefix(&args[1])?;
    if np <= p {
        return input(format!("new prefix /{np} must be longer than /{p}"));
    }
    let count = 1u64 << (np - p);
    if count > 65_536 {
        return input(format!("{count} subnets is too many (max 65536)"));
    }
    let net = ip & mask(p);
    let size = 1u64 << (32 - u32::from(np));
    let mut lines = vec![format!(
        "{}/{p} -> {count} subnet /{np} ({} host tiap subnet)",
        ip_str(net),
        host_count(np)
    )];
    let mut rows = Vec::new();
    for i in 0..count {
        let start = net + u32::try_from(i * size).unwrap_or(0);
        let bcast = start + u32::try_from(size - 1).unwrap_or(0);
        let (first, last) = host_range(start, bcast, np);
        lines.push(format!(
            "{:>3}. {}/{np}  {} - {}  bc {}",
            i + 1,
            ip_str(start),
            ip_str(first),
            ip_str(last),
            ip_str(bcast)
        ));
        rows.push(json!({"network": ip_str(start), "first": ip_str(first),
                         "last": ip_str(last), "broadcast": ip_str(bcast)}));
    }
    Ok(CalcResult {
        lines,
        json: json!({"count": count, "prefix": np, "subnets": rows}),
    })
}
