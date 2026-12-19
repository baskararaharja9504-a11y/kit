//! `base.*`: konversi basis 2..36 (dengan pecahan) dan komplemen dua.

use crate::num::{input, kv};
use crate::{CalcError, CalcResult};
use serde_json::json;

const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

fn parse_base(s: &str) -> Result<u32, CalcError> {
    s.parse::<u32>()
        .ok()
        .filter(|b| (2..=36).contains(b))
        .ok_or_else(|| CalcError::Input(format!("bad base '{s}' (2 to 36)")))
}

struct Parsed {
    neg: bool,
    int: u128,
    frac: Vec<u32>,
}

fn parse_based(s: &str, base: u32) -> Result<Parsed, CalcError> {
    let t = s.trim();
    let (neg, body) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let (ip, fp) = body.split_once('.').unwrap_or((body, ""));
    if ip.is_empty() && fp.is_empty() {
        return input(format!("bad value '{s}'"));
    }
    let digit = |c: char| {
        c.to_digit(36)
            .filter(|d| *d < base)
            .ok_or_else(|| CalcError::Input(format!("'{c}' is not a digit in base {base}")))
    };
    for c in ip.chars().chain(fp.chars()) {
        digit(c)?;
    }
    let mut int = 0u128;
    for c in ip.chars() {
        let d = c.to_digit(36).unwrap_or(0);
        int = int
            .checked_mul(u128::from(base))
            .and_then(|v| v.checked_add(u128::from(d)))
            .ok_or_else(|| CalcError::Input(format!("'{s}' is too large (max 128 bits)")))?;
    }
    let frac = fp.chars().map(|c| c.to_digit(36).unwrap_or(0)).collect();
    Ok(Parsed { neg, int, frac })
}

fn int_to_base(mut n: u128, base: u32) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(DIGITS[usize::try_from(n % u128::from(base)).unwrap_or(0)]);
        n /= u128::from(base);
    }
    out.reverse();
    String::from_utf8_lossy(&out).into_owned()
}

/// Ubah nilai dari basis `from` ke `to`; pecahan dipotong 24 digit (diberi `...`).
fn convert(p: &Parsed, from: u32, to: u32) -> Result<String, CalcError> {
    let mut s = String::new();
    if p.neg && (p.int != 0 || p.frac.iter().any(|d| *d != 0)) {
        s.push('-');
    }
    s.push_str(&int_to_base(p.int, to));
    if p.frac.iter().all(|d| *d == 0) {
        return Ok(s);
    }
    let too_long = || CalcError::Input("fractional part is too long (max about 100 bits)".into());
    let (mut num, mut den) = (0u128, 1u128);
    for d in &p.frac {
        num = num
            .checked_mul(u128::from(from))
            .and_then(|v| v.checked_add(u128::from(*d)))
            .ok_or_else(too_long)?;
        den = den.checked_mul(u128::from(from)).ok_or_else(too_long)?;
    }
    s.push('.');
    let mut done = false;
    for _ in 0..24 {
        num = num.checked_mul(u128::from(to)).ok_or_else(too_long)?;
        let d = num / den;
        num %= den;
        s.push(char::from(DIGITS[usize::try_from(d).unwrap_or(0)]));
        if num == 0 {
            done = true;
            break;
        }
    }
    if !done {
        s.push_str("...");
    }
    Ok(s)
}

pub fn conv(args: &[String]) -> Result<CalcResult, CalcError> {
    let (from, to) = (parse_base(&args[1])?, parse_base(&args[2])?);
    let p = parse_based(&args[0], from)?;
    let out = convert(&p, from, to)?;
    let mut lines = vec![format!("{} (basis {from}) = {out} (basis {to})", args[0])];
    if from != 10 && to != 10 {
        lines.push(kv("desimal", convert(&p, from, 10)?));
    }
    Ok(CalcResult {
        lines,
        json: json!({"input": args[0], "from": from, "to": to, "result": out}),
    })
}

pub fn table(args: &[String]) -> Result<CalcResult, CalcError> {
    let from = parse_base(&args[1])?;
    let p = parse_based(&args[0], from)?;
    let mut lines = Vec::new();
    let mut rows = serde_json::Map::new();
    for (b, name) in [
        (2, "biner"),
        (8, "oktal"),
        (10, "desimal"),
        (16, "heksadesimal"),
    ] {
        let v = convert(&p, from, b)?;
        lines.push(kv(&format!("{name} (basis {b})"), &v));
        rows.insert(b.to_string(), json!(v));
    }
    Ok(CalcResult {
        lines,
        json: json!(rows),
    })
}

fn parse_bits(s: &str) -> Result<u32, CalcError> {
    s.parse::<u32>()
        .ok()
        .filter(|b| (2..=64).contains(b))
        .ok_or_else(|| CalcError::Input(format!("bad bit width '{s}' (2 to 64)")))
}

fn grouped(bin: &str) -> String {
    let n = bin.len();
    let mut out = String::new();
    for (i, c) in bin.chars().enumerate() {
        if i > 0 && (n - i).is_multiple_of(4) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

fn padded(n: u128, bits: u32) -> String {
    let b = int_to_base(n, 2);
    format!("{b:0>width$}", width = usize::try_from(bits).unwrap_or(0))
}

pub fn twos(args: &[String]) -> Result<CalcResult, CalcError> {
    let bits = parse_bits(&args[0])?;
    let v: i128 = args[1]
        .trim()
        .parse()
        .map_err(|_| CalcError::Input(format!("bad integer '{}'", args[1])))?;
    let (lo, hi) = (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1);
    if v < lo || v > hi {
        return input(format!(
            "{v} does not fit in {bits} bits (range {lo} to {hi})"
        ));
    }
    let enc = u128::try_from(v.rem_euclid(1i128 << bits)).unwrap_or(0);
    let hex_width = usize::try_from(bits.div_ceil(4)).unwrap_or(1);
    let mut lines = vec![format!("{v} dalam {bits} bit (rentang {lo} sampai {hi})")];
    if v < 0 {
        let mag = v.unsigned_abs();
        let inv = !mag & ((1u128 << bits) - 1);
        lines.push(kv("1. nilai mutlak", grouped(&padded(mag, bits))));
        lines.push(kv("2. balik semua bit", grouped(&padded(inv, bits))));
        lines.push(kv("3. tambah 1", grouped(&padded(enc, bits))));
    }
    lines.push(kv("biner", grouped(&padded(enc, bits))));
    lines.push(kv("heksadesimal", format!("{enc:0hex_width$X}")));
    lines.push(kv("tanpa tanda (unsigned)", enc.to_string()));
    Ok(CalcResult {
        lines,
        json: json!({"bits": bits, "value": v, "binary": padded(enc, bits),
                     "hex": format!("{enc:0hex_width$X}"), "unsigned": enc.to_string()}),
    })
}

pub fn untwos(args: &[String]) -> Result<CalcResult, CalcError> {
    let bits = parse_bits(&args[0])?;
    let clean: String = args[1]
        .chars()
        .filter(|c| !matches!(c, ' ' | '_'))
        .collect();
    if clean.is_empty() || !clean.chars().all(|c| c == '0' || c == '1') {
        return input(format!("'{}' is not a bit string", args[1]));
    }
    if clean.len() != usize::try_from(bits).unwrap_or(0) {
        return input(format!(
            "expected exactly {bits} bits, got {} (pad with leading zeros)",
            clean.len()
        ));
    }
    let un = u128::from_str_radix(&clean, 2).unwrap_or(0);
    let signed = if clean.starts_with('1') {
        i128::try_from(un).unwrap_or(0) - (1i128 << bits)
    } else {
        i128::try_from(un).unwrap_or(0)
    };
    let mut lines = vec![kv("biner", grouped(&clean))];
    if clean.starts_with('1') {
        lines.push(kv("bit tanda = 1", format!("{un} - 2^{bits} = {signed}")));
    }
    lines.push(kv("bertanda (signed)", signed.to_string()));
    lines.push(kv("tanpa tanda (unsigned)", un.to_string()));
    Ok(CalcResult {
        lines,
        json: json!({"bits": bits, "signed": signed, "unsigned": un.to_string()}),
    })
}
