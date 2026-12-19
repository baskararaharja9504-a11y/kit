//! `fin.*`: hitungan keuangan usaha untuk kewirausahaan (BEP, HPP, margin, NPV, IRR, payback).
//! Nilai uang ditulis format rupiah id-ID (Rp6.217.500), persen dengan koma (16,8%).

use crate::num::{fmt_id, fmt_pct, fmt_rp, input, kv, parse_f64};
use crate::{CalcError, CalcResult};
use serde_json::json;

fn nums(args: &[String]) -> Result<Vec<f64>, CalcError> {
    args.iter().map(|a| parse_f64(a)).collect()
}

fn positive(x: f64, what: &str) -> Result<f64, CalcError> {
    if x > 0.0 {
        Ok(x)
    } else {
        input(format!("{what} must be greater than 0"))
    }
}

pub fn bep(args: &[String]) -> Result<CalcResult, CalcError> {
    let v = nums(args)?;
    let (fixed, price, var) = (v[0], positive(v[1], "price")?, v[2]);
    if fixed < 0.0 || var < 0.0 {
        return input("costs must not be negative");
    }
    let cm = price - var;
    if cm <= 0.0 {
        return input(format!(
            "no break-even: price {} is not above variable cost {}",
            fmt_rp(price),
            fmt_rp(var)
        ));
    }
    let units = fixed / cm;
    let mut lines = vec![
        kv(
            "margin kontribusi / unit",
            format!("{} ({})", fmt_rp(cm), fmt_pct(cm / price)),
        ),
        kv("BEP unit", bep_units_text(units)),
        kv("BEP rupiah", fmt_rp(units * price)),
    ];
    let mut target_json = json!(null);
    if let Some(t) = v.get(3) {
        let tu = (fixed + t) / cm;
        lines.push(kv(
            &format!("untuk laba {}", fmt_rp(*t)),
            format!("{} unit, penjualan {}", tu.ceil(), fmt_rp(tu * price)),
        ));
        target_json = json!({"profit": t, "units": tu, "sales": tu * price});
    }
    Ok(CalcResult {
        lines,
        json: json!({"contribution_margin": cm, "bep_units": units, "bep_units_ceil": units.ceil(),
                     "bep_rupiah": units * price, "target": target_json}),
    })
}

pub fn hpp(args: &[String]) -> Result<CalcResult, CalcError> {
    let v = nums(args)?;
    let units = positive(v[0], "units")?;
    if v[1..].iter().any(|c| *c < 0.0) {
        return input("costs must not be negative");
    }
    let total: f64 = v[1..].iter().sum();
    let lines = vec![
        kv("total biaya", fmt_rp(total)),
        kv("unit produksi", fmt_id(units, 2)),
        kv("HPP per unit", fmt_rp(total / units)),
    ];
    Ok(CalcResult {
        lines,
        json: json!({"total_cost": total, "units": units, "hpp_per_unit": total / units}),
    })
}

pub fn margin(args: &[String]) -> Result<CalcResult, CalcError> {
    let v = nums(args)?;
    let (hpp, price) = (positive(v[0], "hpp")?, positive(v[1], "price")?);
    let profit = price - hpp;
    let lines = vec![
        kv("laba per unit", fmt_rp(profit)),
        kv("margin (laba / harga jual)", fmt_pct(profit / price)),
        kv("markup (laba / HPP)", fmt_pct(profit / hpp)),
    ];
    Ok(CalcResult {
        lines,
        json: json!({"profit": profit, "margin": profit / price, "markup": profit / hpp}),
    })
}

pub fn price(args: &[String]) -> Result<CalcResult, CalcError> {
    let hpp = positive(parse_f64(&args[0])?, "hpp")?;
    let pct = parse_f64(&args[1])? / 100.0;
    let mode = args.get(2).map_or("markup", String::as_str);
    let p = match mode {
        "markup" => {
            if pct < 0.0 {
                return input("markup must not be negative");
            }
            hpp * (1.0 + pct)
        }
        "margin" => {
            if !(0.0..1.0).contains(&pct) {
                return input("margin must be from 0 to below 100");
            }
            hpp / (1.0 - pct)
        }
        other => {
            return Err(CalcError::Usage(format!(
                "unknown mode '{other}' (markup or margin)"
            )))
        }
    };
    let lines = vec![
        kv(&format!("harga jual ({mode} {})", fmt_pct(pct)), fmt_rp(p)),
        kv("laba per unit", fmt_rp(p - hpp)),
    ];
    Ok(CalcResult {
        lines,
        json: json!({"price": p, "profit": p - hpp, "mode": mode}),
    })
}

pub fn payback(args: &[String]) -> Result<CalcResult, CalcError> {
    let v = nums(args)?;
    let inv = positive(v[0], "investment")?;
    let mut cum = 0.0;
    for (i, cf) in v[1..].iter().enumerate() {
        if cum + cf >= inv && *cf > 0.0 {
            let t = i as f64 + (inv - cum) / cf;
            let lines = vec![
                kv("investasi", fmt_rp(inv)),
                kv("payback period", format!("{} periode", fmt_id(t, 2))),
                kv(&format!("kumulatif akhir periode {i}"), fmt_rp(cum)),
            ];
            return Ok(CalcResult {
                lines,
                json: json!({"payback_periods": t}),
            });
        }
        cum += cf;
    }
    let lines = vec![
        kv("investasi", fmt_rp(inv)),
        kv(
            "payback period",
            format!("belum balik modal dalam {} periode", v.len() - 1),
        ),
        kv("kumulatif arus kas", fmt_rp(cum)),
    ];
    Ok(CalcResult {
        lines,
        json: json!({"payback_periods": null, "cumulative": cum}),
    })
}

fn npv_at(rate: f64, cfs: &[f64]) -> f64 {
    cfs.iter()
        .enumerate()
        .map(|(t, cf)| cf / (1.0 + rate).powi(i32::try_from(t).unwrap_or(0)))
        .sum()
}

pub fn npv(args: &[String]) -> Result<CalcResult, CalcError> {
    let v = nums(args)?;
    let rate = v[0] / 100.0;
    if rate <= -1.0 {
        return input("rate must be above -100%");
    }
    let cfs = &v[1..];
    let mut lines = vec![format!(
        "t  arus kas  faktor diskonto  nilai kini (i = {})",
        fmt_pct(rate)
    )];
    for (t, cf) in cfs.iter().enumerate() {
        let factor = 1.0 / (1.0 + rate).powi(i32::try_from(t).unwrap_or(0));
        lines.push(format!(
            "{t}  {}  {}  {}",
            fmt_rp(*cf),
            fmt_id(factor, 4),
            fmt_rp(cf * factor)
        ));
    }
    let total = npv_at(rate, cfs);
    lines.push(kv("NPV", fmt_rp(total)));
    lines.push(kv(
        "keputusan",
        if total > 0.0 {
            "layak (NPV > 0)"
        } else {
            "tidak layak (NPV <= 0)"
        },
    ));
    Ok(CalcResult {
        lines,
        json: json!({"npv": total, "rate": rate}),
    })
}

pub fn irr(args: &[String]) -> Result<CalcResult, CalcError> {
    let cfs = nums(args)?;
    if !cfs.iter().any(|c| *c < 0.0) || !cfs.iter().any(|c| *c > 0.0) {
        return input("cash flows need at least one negative and one positive value");
    }
    // Cari perubahan tanda pertama pada grid -99% .. 1000%, lalu bagi dua.
    let mut lo = -0.99f64;
    let mut found = None;
    let mut prev = npv_at(lo, &cfs);
    for i in 1..=2200 {
        let hi = -0.99 + f64::from(i) * 0.005;
        let cur = npv_at(hi, &cfs);
        if prev == 0.0 {
            found = Some((lo, lo));
            break;
        }
        if prev * cur < 0.0 {
            found = Some((lo, hi));
            break;
        }
        lo = hi;
        prev = cur;
    }
    let Some((mut a, mut b)) = found else {
        return input("no IRR found between -99% and 1000%");
    };
    for _ in 0..200 {
        let mid = (a + b) / 2.0;
        if npv_at(a, &cfs) * npv_at(mid, &cfs) <= 0.0 {
            b = mid;
        } else {
            a = mid;
        }
    }
    let r = (a + b) / 2.0;
    let lines = vec![
        kv("IRR", fmt_pct(r)),
        kv("cek NPV pada IRR", fmt_rp(npv_at(r, &cfs))),
    ];
    Ok(CalcResult {
        lines,
        json: json!({"irr": r}),
    })
}

pub fn roi(args: &[String]) -> Result<CalcResult, CalcError> {
    let v = nums(args)?;
    let inv = positive(v[0], "investment")?;
    let lines = vec![kv("ROI (laba / investasi)", fmt_pct(v[1] / inv))];
    Ok(CalcResult {
        lines,
        json: json!({"roi": v[1] / inv}),
    })
}

fn bep_units_text(units: f64) -> String {
    if (units - units.round()).abs() < 1e-9 {
        format!("{} unit", fmt_id(units.round(), 0))
    } else {
        format!(
            "{} -> {} unit (dibulatkan ke atas)",
            fmt_id(units, 2),
            fmt_id(units.ceil(), 0)
        )
    }
}
