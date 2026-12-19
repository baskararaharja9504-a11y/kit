//! kit-calc: hitungan kecil untuk tugas (statistik, subnet, basis, modular, keuangan usaha, skor).
//! Murni Rust tanpa I/O dan tanpa jaringan. Satu pintu: `run("ns.fn", args)`.

mod base;
mod fin;
mod modular;
mod num;
mod score;
mod stats;
mod subnet;

#[cfg(test)]
mod tests;

use serde_json::Value;

/// Salah pakai (exit 1) atau input tidak valid (exit 2).
#[derive(Debug)]
pub enum CalcError {
    Usage(String),
    Input(String),
}

pub struct CalcResult {
    pub lines: Vec<String>,
    pub json: Value,
}

type RunFn = fn(&[String]) -> Result<CalcResult, CalcError>;

struct Func {
    name: &'static str,
    usage: &'static str,
    about: &'static str,
    min: usize,
    max: Option<usize>,
    run: RunFn,
}

const fn f(
    name: &'static str,
    usage: &'static str,
    about: &'static str,
    min: usize,
    max: Option<usize>,
    run: RunFn,
) -> Func {
    Func {
        name,
        usage,
        about,
        min,
        max,
        run,
    }
}

const FUNCS: &[Func] = &[
    f(
        "stats.desc",
        "<x1> <x2> ...",
        "n, mean, median, mode, quartiles, variance, sd",
        1,
        None,
        stats::desc,
    ),
    f(
        "stats.corr",
        "<x...> / <y...>",
        "Pearson correlation of two equal lists",
        5,
        None,
        stats::corr,
    ),
    f(
        "stats.reg",
        "<x...> / <y...>",
        "simple linear regression y = a + bx, r, r2",
        5,
        None,
        stats::reg,
    ),
    f(
        "subnet.info",
        "<ip/prefix>",
        "network, mask, broadcast, host range, class",
        1,
        Some(1),
        subnet::info,
    ),
    f(
        "subnet.vlsm",
        "<ip/prefix> <hosts>...",
        "VLSM plan, largest request first",
        2,
        None,
        subnet::vlsm,
    ),
    f(
        "subnet.split",
        "<ip/prefix> <new-prefix>",
        "split a block into equal subnets",
        2,
        Some(2),
        subnet::split,
    ),
    f(
        "base.conv",
        "<value> <from> <to>",
        "convert between bases 2..36 (fractions ok)",
        3,
        Some(3),
        base::conv,
    ),
    f(
        "base.table",
        "<value> <from>",
        "same value in bases 2, 8, 10, 16",
        2,
        Some(2),
        base::table,
    ),
    f(
        "base.twos",
        "<bits> <decimal>",
        "two's complement of a signed number, with steps",
        2,
        Some(2),
        base::twos,
    ),
    f(
        "base.untwos",
        "<bits> <binary>",
        "signed value of a two's complement bit string",
        2,
        Some(2),
        base::untwos,
    ),
    f(
        "modular.gcd",
        "<a> <b> [c...]",
        "gcd, lcm, Euclid steps, Bezout (two numbers)",
        2,
        None,
        modular::gcd,
    ),
    f(
        "modular.inv",
        "<a> <m>",
        "modular inverse of a mod m",
        2,
        Some(2),
        modular::inv,
    ),
    f(
        "modular.pow",
        "<base> <exp> <mod>",
        "base^exp mod m by square-and-multiply",
        3,
        Some(3),
        modular::pow,
    ),
    f(
        "modular.crt",
        "<a1> <m1> <a2> <m2> ...",
        "Chinese remainder theorem (non-coprime ok)",
        4,
        None,
        modular::crt,
    ),
    f(
        "modular.isprime",
        "<n>",
        "primality test (n < 2^64)",
        1,
        Some(1),
        modular::isprime,
    ),
    f(
        "modular.factor",
        "<n>",
        "prime factorization, number of divisors",
        1,
        Some(1),
        modular::factor,
    ),
    f(
        "modular.totient",
        "<n>",
        "Euler phi with the formula",
        1,
        Some(1),
        modular::totient,
    ),
    f(
        "fin.bep",
        "<fixed> <price> <var> [target-profit]",
        "break-even units and rupiah",
        3,
        Some(4),
        fin::bep,
    ),
    f(
        "fin.hpp",
        "<units> <cost>...",
        "cost of goods per unit from total costs",
        2,
        None,
        fin::hpp,
    ),
    f(
        "fin.margin",
        "<hpp> <price>",
        "profit, margin and markup",
        2,
        Some(2),
        fin::margin,
    ),
    f(
        "fin.price",
        "<hpp> <percent> [markup|margin]",
        "selling price from markup or margin",
        2,
        Some(3),
        fin::price,
    ),
    f(
        "fin.payback",
        "<investment> <cf1> <cf2> ...",
        "payback period (interpolated)",
        2,
        None,
        fin::payback,
    ),
    f(
        "fin.npv",
        "<rate%> <cf0> <cf1> ...",
        "net present value with the table",
        3,
        None,
        fin::npv,
    ),
    f(
        "fin.irr",
        "<cf0> <cf1> ...",
        "internal rate of return",
        2,
        None,
        fin::irr,
    ),
    f(
        "fin.roi",
        "<investment> <profit>",
        "return on investment",
        2,
        Some(2),
        fin::roi,
    ),
    f(
        "score.wsum",
        "<w1> <r1> <w2> <r2> ...",
        "weighted score (EFAS/IFAS style)",
        2,
        None,
        score::wsum,
    ),
    f(
        "score.saw",
        "<matrix> <weights> <types>",
        "SAW ranking; types b(enefit)/c(ost)",
        3,
        Some(3),
        score::saw,
    ),
    f(
        "score.ahp",
        "<matrix>",
        "AHP priorities and consistency ratio",
        1,
        Some(1),
        score::ahp,
    ),
];

fn namespaces() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    for fun in FUNCS {
        let ns = fun.name.split('.').next().unwrap_or("");
        if !v.contains(&ns) {
            v.push(ns);
        }
    }
    v
}

/// `kit calc` (ringkasan semua) atau `kit calc <ns>` (pemakaian satu namespace).
pub fn catalog(topic: Option<&str>) -> Result<Vec<String>, CalcError> {
    let mut lines = Vec::new();
    match topic {
        None => {
            lines.push(
                "kit calc <ns.fn> <args>   numbers: decimal . or , (no thousands separators)"
                    .into(),
            );
            for ns in namespaces() {
                let names: Vec<&str> = FUNCS
                    .iter()
                    .filter_map(|x| x.name.strip_prefix(ns).and_then(|r| r.strip_prefix('.')))
                    .collect();
                lines.push(format!("  {ns:<8}{}", names.join(" ")));
            }
            lines.push("Details: kit calc <ns>   |   kit guide calc".into());
        }
        Some(ns) => {
            for x in FUNCS
                .iter()
                .filter(|x| x.name.split('.').next() == Some(ns))
            {
                lines.push(format!("{} {}", x.name, x.usage));
                lines.push(format!("    {}", x.about));
            }
            if lines.is_empty() {
                return Err(CalcError::Usage(format!(
                    "unknown namespace or function '{ns}' (try: {})",
                    namespaces().join(", ")
                )));
            }
        }
    }
    Ok(lines)
}

/// Jalankan satu fungsi; jumlah argumen diperiksa di sini.
pub fn run(name: &str, args: &[String]) -> Result<CalcResult, CalcError> {
    let Some(fun) = FUNCS.iter().find(|x| x.name == name) else {
        return Err(CalcError::Usage(format!(
            "unknown function '{name}' (see `kit calc`)"
        )));
    };
    let too_few = args.len() < fun.min;
    let too_many = fun.max.is_some_and(|m| args.len() > m);
    if too_few || too_many {
        return Err(CalcError::Usage(format!(
            "usage: kit calc {} {}",
            fun.name, fun.usage
        )));
    }
    (fun.run)(args)
}
