//! `stats.*`: statistik deskriptif, korelasi dan regresi linier sederhana.

use crate::num::{fmt_id, input, kv, parse_f64};
use crate::{CalcError, CalcResult};
use serde_json::json;

fn numbers(args: &[String]) -> Result<Vec<f64>, CalcError> {
    args.iter().map(|a| parse_f64(a)).collect()
}

/// Kuantil linier (R-7), sama dengan QUARTILE.INC / PERCENTILE.INC di Excel. `v` terurut.
fn quantile(v: &[f64], p: f64) -> f64 {
    let h = (v.len() - 1) as f64 * p;
    let lo = h.floor() as usize;
    let hi = (lo + 1).min(v.len() - 1);
    v[lo] + (h - lo as f64) * (v[hi] - v[lo])
}

/// Modus (bisa lebih dari satu) dan frekuensinya; kosong bila semua nilai unik. `v` terurut.
fn modes(v: &[f64]) -> (Vec<f64>, usize) {
    let (mut best, mut out) = (1usize, Vec::new());
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j < v.len() && v[j] == v[i] {
            j += 1;
        }
        let c = j - i;
        if c > best {
            best = c;
            out = vec![v[i]];
        } else if c == best && c > 1 {
            out.push(v[i]);
        }
        i = j;
    }
    (out, best)
}

pub fn desc(args: &[String]) -> Result<CalcResult, CalcError> {
    let mut v = numbers(args)?;
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    let nf = n as f64;
    let sum: f64 = v.iter().sum();
    let mean = sum / nf;
    let ss: f64 = v.iter().map(|x| (x - mean).powi(2)).sum();
    let var_p = ss / nf;
    let var_s = (n > 1).then(|| ss / (nf - 1.0));
    let (median, q1, q3) = (quantile(&v, 0.5), quantile(&v, 0.25), quantile(&v, 0.75));
    let (mode, mode_n) = modes(&v);
    let f = |x: f64| fmt_id(x, 4);
    let opt = |x: Option<f64>| x.map_or("-".to_string(), f);
    let mode_txt = if mode.is_empty() {
        "tidak ada".to_string()
    } else {
        let m: Vec<String> = mode.iter().map(|x| f(*x)).collect();
        format!("{} ({mode_n}x)", m.join(", "))
    };
    let (min, max) = (v[0], v[n - 1]);
    let lines = vec![
        kv("n", n.to_string()),
        kv("jumlah", f(sum)),
        kv("rata-rata", f(mean)),
        kv("median", f(median)),
        kv("modus", mode_txt),
        kv("min / maks", format!("{} / {}", f(min), f(max))),
        kv("rentang", f(max - min)),
        kv(
            "Q1 / Q3 / IQR",
            format!("{} / {} / {}", f(q1), f(q3), f(q3 - q1)),
        ),
        kv(
            "varians populasi / sampel",
            format!("{} / {}", f(var_p), opt(var_s)),
        ),
        kv(
            "simpangan baku pop. / sampel",
            format!("{} / {}", f(var_p.sqrt()), opt(var_s.map(f64::sqrt))),
        ),
    ];
    let json = json!({
        "n": n, "sum": sum, "mean": mean, "median": median, "mode": mode,
        "min": min, "max": max, "q1": q1, "q3": q3,
        "var_pop": var_p, "var_sample": var_s,
        "sd_pop": var_p.sqrt(), "sd_sample": var_s.map(f64::sqrt),
    });
    Ok(CalcResult { lines, json })
}

fn two_lists(args: &[String]) -> Result<(Vec<f64>, Vec<f64>), CalcError> {
    let Some(pos) = args.iter().position(|a| a == "/") else {
        return Err(CalcError::Usage(
            "two lists are needed, separated by a lone '/' argument".into(),
        ));
    };
    let (x, y) = (numbers(&args[..pos])?, numbers(&args[pos + 1..])?);
    if x.len() != y.len() {
        return input(format!(
            "lists differ in length ({} vs {})",
            x.len(),
            y.len()
        ));
    }
    if x.len() < 2 {
        return input("need at least 2 pairs");
    }
    Ok((x, y))
}

struct Sums {
    n: usize,
    mx: f64,
    my: f64,
    sxx: f64,
    syy: f64,
    sxy: f64,
}

fn sums(x: &[f64], y: &[f64]) -> Sums {
    let n = x.len();
    let nf = n as f64;
    let (mx, my) = (x.iter().sum::<f64>() / nf, y.iter().sum::<f64>() / nf);
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for (a, b) in x.iter().zip(y) {
        sxx += (a - mx).powi(2);
        syy += (b - my).powi(2);
        sxy += (a - mx) * (b - my);
    }
    Sums {
        n,
        mx,
        my,
        sxx,
        syy,
        sxy,
    }
}

pub fn corr(args: &[String]) -> Result<CalcResult, CalcError> {
    let (x, y) = two_lists(args)?;
    let s = sums(&x, &y);
    if s.sxx == 0.0 || s.syy == 0.0 {
        return input("a list has no variance; correlation is undefined");
    }
    let r = s.sxy / (s.sxx * s.syy).sqrt();
    let strength = match r.abs() {
        a if a >= 0.8 => "sangat kuat",
        a if a >= 0.6 => "kuat",
        a if a >= 0.4 => "sedang",
        a if a >= 0.2 => "lemah",
        _ => "sangat lemah",
    };
    let dir = if r < 0.0 { "negatif" } else { "positif" };
    let lines = vec![
        kv("n pasangan", s.n.to_string()),
        kv("r (Pearson)", fmt_id(r, 4)),
        kv("r kuadrat", fmt_id(r * r, 4)),
        kv("arah / kekuatan", format!("{dir} / {strength}")),
    ];
    Ok(CalcResult {
        lines,
        json: json!({"n": s.n, "r": r, "r2": r * r}),
    })
}

pub fn reg(args: &[String]) -> Result<CalcResult, CalcError> {
    let (x, y) = two_lists(args)?;
    let s = sums(&x, &y);
    if s.sxx == 0.0 {
        return input("x has no variance; the slope is undefined");
    }
    let b = s.sxy / s.sxx;
    let a = s.my - b * s.mx;
    let r = if s.syy == 0.0 {
        0.0
    } else {
        s.sxy / (s.sxx * s.syy).sqrt()
    };
    let sign = if b < 0.0 { '-' } else { '+' };
    let lines = vec![
        kv("n pasangan", s.n.to_string()),
        kv("intersep a", fmt_id(a, 4)),
        kv("kemiringan b", fmt_id(b, 4)),
        kv(
            "persamaan",
            format!("y = {} {sign} {}x", fmt_id(a, 4), fmt_id(b.abs(), 4)),
        ),
        kv(
            "r / r kuadrat",
            format!("{} / {}", fmt_id(r, 4), fmt_id(r * r, 4)),
        ),
    ];
    Ok(CalcResult {
        lines,
        json: json!({"n": s.n, "intercept": a, "slope": b, "r": r, "r2": r * r}),
    })
}
