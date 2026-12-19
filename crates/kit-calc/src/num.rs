//! Parsing dan format angka. Masukan: desimal dengan `.` atau `,`, tanpa pemisah ribuan.
//! Keluaran statistik dan keuangan: format id-ID (titik ribuan, koma desimal).

use crate::CalcError;

pub fn input<T>(msg: impl Into<String>) -> Result<T, CalcError> {
    Err(CalcError::Input(msg.into()))
}

pub fn parse_f64(s: &str) -> Result<f64, CalcError> {
    let t = s.trim();
    let bad = || {
        CalcError::Input(format!(
            "bad number '{s}' (decimals with . or , ; no thousands separators)"
        ))
    };
    if t.is_empty() || t.matches(',').count() + t.matches('.').count() > 1 {
        return Err(bad());
    }
    if !t
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | ',' | 'e' | 'E'))
    {
        return Err(bad());
    }
    let v: f64 = t.replace(',', ".").parse().map_err(|_| bad())?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(bad())
    }
}

/// Angka biasa atau pecahan `a/b` (untuk matriks AHP).
pub fn parse_ratio(s: &str) -> Result<f64, CalcError> {
    match s.split_once('/') {
        Some((a, b)) => {
            let (a, b) = (parse_f64(a)?, parse_f64(b)?);
            if b == 0.0 {
                return input(format!("division by zero in '{s}'"));
            }
            Ok(a / b)
        }
        None => parse_f64(s),
    }
}

/// Bilangan bulat bertanda dengan batas 64 bit (|x| <= 2^64 - 1) agar hitungan i128 tidak meluap.
pub fn parse_int(s: &str) -> Result<i128, CalcError> {
    let t = s.trim();
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
        return input(format!("bad integer '{s}'"));
    }
    let v: i128 = t
        .parse()
        .map_err(|_| CalcError::Input(format!("integer '{s}' too large (max 18 digits)")))?;
    if v.unsigned_abs() > u128::from(u64::MAX) {
        return input(format!("integer '{s}' too large (max 64 bits)"));
    }
    Ok(v)
}

pub fn parse_u64(s: &str) -> Result<u64, CalcError> {
    let v = parse_int(s)?;
    u64::try_from(v).map_err(|_| CalcError::Input(format!("'{s}' must not be negative")))
}

fn group(int: &str) -> String {
    let n = int.len();
    let mut out = String::with_capacity(n + n / 3);
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (n - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// Format id-ID dengan paling banyak `dec` desimal (nol di ujung dibuang).
pub fn fmt_id(x: f64, dec: usize) -> String {
    let scale = 10f64.powi(i32::try_from(dec).unwrap_or(0));
    let neg = x < 0.0 && (x.abs() * scale).round() >= 1.0;
    let r = format!("{:.*}", dec, x.abs());
    let (int, frac) = r.split_once('.').unwrap_or((r.as_str(), ""));
    let frac = frac.trim_end_matches('0');
    let mut s = String::new();
    if neg {
        s.push('-');
    }
    s.push_str(&group(int));
    if !frac.is_empty() {
        s.push(',');
        s.push_str(frac);
    }
    s
}

/// `Rp6.217.500`; dua desimal hanya bila memang ada pecahan.
pub fn fmt_rp(x: f64) -> String {
    let dec = if (x - x.round()).abs() < 0.005 { 0 } else { 2 };
    let body = fmt_id(x.abs(), dec);
    if x < 0.0 && body != "0" {
        format!("-Rp{body}")
    } else {
        format!("Rp{body}")
    }
}

/// Rasio (0,168) menjadi `16,8%`.
pub fn fmt_pct(ratio: f64) -> String {
    format!("{}%", fmt_id(ratio * 100.0, 2))
}

/// Baris `label  nilai` dengan label rata kiri.
pub fn kv(label: &str, value: impl AsRef<str>) -> String {
    format!("{label:<30}{}", value.as_ref())
}

/// Angka dalam tanda kurung bila negatif, untuk persamaan.
pub fn paren(x: i128) -> String {
    if x < 0 {
        format!("({x})")
    } else {
        x.to_string()
    }
}
