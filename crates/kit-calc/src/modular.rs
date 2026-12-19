//! `modular.*`: gcd/lcm, invers, pangkat modular, CRT, uji prima, faktorisasi, fungsi phi Euler.
//! Masukan dibatasi 64 bit supaya semua hitungan antara muat di i128/u128.

use crate::num::{input, kv, paren, parse_int, parse_u64};
use crate::{CalcError, CalcResult};
use serde_json::json;

/// (g, x, y) dengan a*x + b*y = g dan g >= 0.
fn ext_gcd(a: i128, b: i128) -> (i128, i128, i128) {
    let (mut or, mut r) = (a, b);
    let (mut os, mut s) = (1i128, 0i128);
    let (mut ot, mut t) = (0i128, 1i128);
    while r != 0 {
        let q = or / r;
        (or, r) = (r, or - q * r);
        (os, s) = (s, os - q * s);
        (ot, t) = (t, ot - q * t);
    }
    if or < 0 {
        (-or, -os, -ot)
    } else {
        (or, os, ot)
    }
}

fn gcd_u64(a: u64, b: u64) -> u64 {
    let (mut a, mut b) = (a, b);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn mulmod(a: u128, b: u128, m: u128) -> u128 {
    // a, b < m <= 2^64 sehingga a*b < 2^128.
    (a * b) % m
}

fn powmod(mut b: u128, mut e: u128, m: u128) -> u128 {
    let mut r = 1 % m;
    b %= m;
    while e > 0 {
        if e & 1 == 1 {
            r = mulmod(r, b, m);
        }
        b = mulmod(b, b, m);
        e >>= 1;
    }
    r
}

pub fn gcd(args: &[String]) -> Result<CalcResult, CalcError> {
    let v: Vec<i128> = args
        .iter()
        .map(|a| parse_int(a))
        .collect::<Result<_, _>>()?;
    if v.iter().all(|x| *x == 0) {
        return input("gcd(0, 0) is undefined");
    }
    let mut g = 0i128;
    let mut l = 1i128;
    let mut l_overflow = false;
    for x in &v {
        g = ext_gcd(g, *x).0;
        if *x == 0 {
            l = 0;
        } else if l != 0 {
            let gg = ext_gcd(l, *x).0;
            match (l / gg).checked_mul(x.abs()) {
                Some(n) => l = n,
                None => l_overflow = true,
            }
        }
    }
    let mut lines = vec![kv(&format!("gcd({})", args.join(", ")), g.to_string())];
    lines.push(kv(
        &format!("lcm({})", args.join(", ")),
        if l_overflow {
            "too large".to_string()
        } else {
            l.to_string()
        },
    ));
    let mut bez = json!(null);
    if v.len() == 2 {
        let (a, b) = (v[0], v[1]);
        let (mut x, mut y) = (a.abs().max(b.abs()), a.abs().min(b.abs()));
        lines.push("Langkah Euclid:".into());
        while y != 0 {
            let (q, r) = (x / y, x % y);
            lines.push(format!("  {x} = {q} * {y} + {r}"));
            (x, y) = (y, r);
        }
        let (_, s, t) = ext_gcd(a, b);
        lines.push(kv(
            "Bezout",
            format!("{a} * {} + {b} * {} = {g}", paren(s), paren(t)),
        ));
        bez = json!({"x": s.to_string(), "y": t.to_string()});
    }
    Ok(CalcResult {
        lines,
        json: json!({"gcd": g.to_string(), "lcm": if l_overflow { json!(null) } else { json!(l.to_string()) },
                     "bezout": bez}),
    })
}

pub fn inv(args: &[String]) -> Result<CalcResult, CalcError> {
    let (a, m) = (parse_int(&args[0])?, parse_int(&args[1])?);
    if m < 2 {
        return input("modulus must be at least 2");
    }
    let a0 = a.rem_euclid(m);
    let (g, x, _) = ext_gcd(a0, m);
    if g != 1 {
        return input(format!("no inverse: gcd({a}, {m}) = {g}, must be 1"));
    }
    let r = x.rem_euclid(m);
    let (a0u, ru, mu) = (a0.unsigned_abs(), r.unsigned_abs(), m.unsigned_abs());
    let prod = a0u * ru;
    let lines = vec![
        kv(&format!("{a}^-1 mod {m}"), r.to_string()),
        kv(
            "cek",
            format!("{a0} * {r} = {prod} = {} * {m} + 1", prod / mu),
        ),
    ];
    Ok(CalcResult {
        lines,
        json: json!({"a": a.to_string(), "m": m.to_string(), "inverse": r.to_string()}),
    })
}

pub fn pow(args: &[String]) -> Result<CalcResult, CalcError> {
    let (b, e, m) = (
        parse_int(&args[0])?,
        parse_int(&args[1])?,
        parse_int(&args[2])?,
    );
    if e < 0 {
        return input("exponent must not be negative (use modular.inv first)");
    }
    if m < 1 {
        return input("modulus must be at least 1");
    }
    let (bu, eu, mu) = (
        u128::try_from(b.rem_euclid(m)).unwrap_or(0),
        u128::try_from(e).unwrap_or(0),
        u128::try_from(m).unwrap_or(1),
    );
    let r = powmod(bu, eu, mu);
    let lines = vec![kv(&format!("{b}^{e} mod {m}"), r.to_string())];
    Ok(CalcResult {
        lines,
        json: json!({"result": r.to_string()}),
    })
}

pub fn crt(args: &[String]) -> Result<CalcResult, CalcError> {
    if !args.len().is_multiple_of(2) {
        return Err(CalcError::Usage(
            "pairs needed: <a1> <m1> <a2> <m2> ...".into(),
        ));
    }
    let big = || CalcError::Input("combined modulus is too large".into());
    let mut lines = Vec::new();
    let (mut x, mut m) = (0i128, 1i128);
    for (i, pair) in args.chunks(2).enumerate() {
        let (a, mi) = (parse_int(&pair[0])?, parse_int(&pair[1])?);
        if mi < 1 {
            return input(format!("modulus '{}' must be at least 1", pair[1]));
        }
        lines.push(format!("x = {a} (mod {mi})"));
        let a = a.rem_euclid(mi);
        let (g, p, _) = ext_gcd(m, mi);
        if (a - x) % g != 0 {
            return input(format!(
                "no solution: congruence {} conflicts with the earlier ones (gcd {g})",
                i + 1
            ));
        }
        let m2g = mi / g;
        let k = u128::try_from(((a - x) / g).rem_euclid(m2g)).unwrap_or(0);
        let pm = u128::try_from(p.rem_euclid(m2g)).unwrap_or(0);
        let t = i128::try_from(mulmod(k, pm, u128::try_from(m2g).unwrap_or(1))).unwrap_or(0);
        let lcm = (m / g).checked_mul(mi).ok_or_else(big)?;
        x = (x + m.checked_mul(t).ok_or_else(big)?).rem_euclid(lcm);
        m = lcm;
    }
    lines.push(kv("solusi x", format!("{x} (mod {m})")));
    lines.push(kv(
        "semua solusi",
        format!("x = {x} + {m}k, k bilangan bulat"),
    ));
    Ok(CalcResult {
        lines,
        json: json!({"x": x.to_string(), "modulus": m.to_string()}),
    })
}

/// Miller-Rabin deterministik untuk seluruh u64.
fn is_prime(n: u64) -> bool {
    if n < 2 {
        return false;
    }
    const BASES: [u64; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];
    for p in BASES {
        if n.is_multiple_of(p) {
            return n == p;
        }
    }
    let (mut d, mut s) = (n - 1, 0u32);
    while d % 2 == 0 {
        d /= 2;
        s += 1;
    }
    let nn = u128::from(n);
    'witness: for a in BASES {
        let mut x = powmod(u128::from(a), u128::from(d), nn);
        if x == 1 || x == nn - 1 {
            continue;
        }
        for _ in 1..s {
            x = mulmod(x, x, nn);
            if x == nn - 1 {
                continue 'witness;
            }
        }
        return false;
    }
    true
}

fn rho(n: u64) -> u64 {
    if n.is_multiple_of(2) {
        return 2;
    }
    let nn = u128::from(n);
    let mut c = 1u128;
    loop {
        let step = |x: u128| (mulmod(x, x, nn) + c) % nn;
        let (mut x, mut y, mut d) = (2u128, 2u128, 1u64);
        while d == 1 {
            x = step(x);
            y = step(step(y));
            d = gcd_u64(u64::try_from(x.abs_diff(y)).unwrap_or(0), n);
        }
        if d != n {
            return d;
        }
        c += 1;
    }
}

/// Faktor prima terurut, dengan pengulangan.
fn factorize(mut n: u64) -> Vec<u64> {
    let mut out = Vec::new();
    let mut p = 2u64;
    while p < 1000 && p * p <= n {
        while n.is_multiple_of(p) {
            out.push(p);
            n /= p;
        }
        p += 1;
    }
    let mut stack = vec![n];
    while let Some(m) = stack.pop() {
        if m == 1 {
            continue;
        }
        if is_prime(m) {
            out.push(m);
        } else {
            let d = rho(m);
            stack.push(d);
            stack.push(m / d);
        }
    }
    out.sort_unstable();
    out
}

fn grouped(f: &[u64]) -> Vec<(u64, u32)> {
    let mut v: Vec<(u64, u32)> = Vec::new();
    for p in f {
        match v.last_mut() {
            Some((q, e)) if q == p => *e += 1,
            _ => v.push((*p, 1)),
        }
    }
    v
}

fn power_text(g: &[(u64, u32)]) -> String {
    g.iter()
        .map(|(p, e)| {
            if *e > 1 {
                format!("{p}^{e}")
            } else {
                p.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" * ")
}

pub fn isprime(args: &[String]) -> Result<CalcResult, CalcError> {
    let n = parse_u64(&args[0])?;
    let p = is_prime(n);
    let mut lines = vec![kv(&n.to_string(), if p { "prima" } else { "bukan prima" })];
    if !p && n >= 2 {
        lines.push(kv("faktor", power_text(&grouped(&factorize(n)))));
    }
    Ok(CalcResult {
        lines,
        json: json!({"n": n, "prime": p}),
    })
}

pub fn factor(args: &[String]) -> Result<CalcResult, CalcError> {
    let n = parse_u64(&args[0])?;
    if n < 2 {
        return input("n must be at least 2");
    }
    let g = grouped(&factorize(n));
    let divisors: u64 = g.iter().map(|(_, e)| u64::from(*e) + 1).product();
    let lines = vec![
        kv(&format!("{n} ="), power_text(&g)),
        kv("jumlah pembagi", divisors.to_string()),
        kv(
            "prima?",
            if g.len() == 1 && g[0].1 == 1 {
                "ya"
            } else {
                "tidak"
            },
        ),
    ];
    let fac: Vec<_> = g
        .iter()
        .map(|(p, e)| json!({"prime": p, "exp": e}))
        .collect();
    Ok(CalcResult {
        lines,
        json: json!({"n": n, "factors": fac, "divisors": divisors}),
    })
}

pub fn totient(args: &[String]) -> Result<CalcResult, CalcError> {
    let n = parse_u64(&args[0])?;
    if n < 1 {
        return input("n must be at least 1");
    }
    let g = if n == 1 {
        Vec::new()
    } else {
        grouped(&factorize(n))
    };
    let mut phi = n;
    for (p, _) in &g {
        phi = phi / p * (p - 1);
    }
    let mut lines = vec![kv(&format!("phi({n})"), phi.to_string())];
    if !g.is_empty() {
        lines.push(kv("faktorisasi", power_text(&g)));
        let terms: Vec<String> = g.iter().map(|(p, _)| format!("(1 - 1/{p})")).collect();
        lines.push(kv("rumus", format!("{n} * {} = {phi}", terms.join(" * "))));
    }
    Ok(CalcResult {
        lines,
        json: json!({"n": n, "phi": phi}),
    })
}
