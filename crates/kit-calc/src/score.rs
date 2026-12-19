//! `score.*`: skor berbobot (EFAS/IFAS), SAW dan AHP.
//! Matriks ditulis dalam satu argumen: baris dipisah `;`, sel dipisah spasi, pecahan `1/3` boleh.

use crate::num::{fmt_id, input, kv, parse_f64, parse_ratio};
use crate::{CalcError, CalcResult};
use serde_json::json;

fn parse_matrix(s: &str) -> Result<Vec<Vec<f64>>, CalcError> {
    let mut rows: Vec<Vec<f64>> = Vec::new();
    for row in s
        .split([';', '\n'])
        .map(str::trim)
        .filter(|r| !r.is_empty())
    {
        let cells: Vec<f64> = row
            .split_whitespace()
            .map(parse_ratio)
            .collect::<Result<_, _>>()?;
        if let Some(first) = rows.first() {
            if first.len() != cells.len() {
                return input("matrix rows have different lengths");
            }
        }
        rows.push(cells);
    }
    if rows.is_empty() {
        return input("empty matrix");
    }
    Ok(rows)
}

fn f4(x: f64) -> String {
    fmt_id(x, 4)
}

pub fn wsum(args: &[String]) -> Result<CalcResult, CalcError> {
    if !args.len().is_multiple_of(2) {
        return Err(CalcError::Usage(
            "pairs needed: <weight> <rating> ...".into(),
        ));
    }
    let mut lines = Vec::new();
    let (mut wt, mut total) = (0.0, 0.0);
    let mut items = Vec::new();
    for (i, pair) in args.chunks(2).enumerate() {
        let (w, r) = (parse_f64(&pair[0])?, parse_f64(&pair[1])?);
        wt += w;
        total += w * r;
        lines.push(format!(
            "{:>2}. bobot {} x rating {} = {}",
            i + 1,
            f4(w),
            f4(r),
            f4(w * r)
        ));
        items.push(json!({"weight": w, "rating": r, "score": w * r}));
    }
    lines.push(kv("total skor", f4(total)));
    lines.push(kv("total bobot", f4(wt)));
    if (wt - 1.0).abs() > 1e-9 {
        lines.push("peringatan: total bobot bukan 1".into());
    }
    Ok(CalcResult {
        lines,
        json: json!({"items": items, "total_score": total, "total_weight": wt}),
    })
}

pub fn saw(args: &[String]) -> Result<CalcResult, CalcError> {
    let m = parse_matrix(&args[0])?;
    let cols = m[0].len();
    let w: Vec<f64> = args[1]
        .split_whitespace()
        .map(parse_f64)
        .collect::<Result<_, _>>()?;
    let benefit: Vec<bool> = args[2]
        .split_whitespace()
        .map(|t| match t.to_lowercase().as_str() {
            "b" | "benefit" | "+" => Ok(true),
            "c" | "cost" | "-" => Ok(false),
            other => input(format!("unknown type '{other}' (b or c)")),
        })
        .collect::<Result<_, _>>()?;
    if w.len() != cols || benefit.len() != cols {
        return input(format!(
            "matrix has {cols} criteria but {} weights and {} types",
            w.len(),
            benefit.len()
        ));
    }
    if m.iter().flatten().any(|x| *x <= 0.0) {
        return input("SAW needs all values greater than 0");
    }
    let col = |j: usize| m.iter().map(move |r| r[j]);
    let norm: Vec<Vec<f64>> = m
        .iter()
        .map(|r| {
            (0..cols)
                .map(|j| {
                    if benefit[j] {
                        r[j] / col(j).fold(f64::MIN, f64::max)
                    } else {
                        col(j).fold(f64::MAX, f64::min) / r[j]
                    }
                })
                .collect()
        })
        .collect();
    let scores: Vec<f64> = norm
        .iter()
        .map(|r| r.iter().zip(&w).map(|(a, b)| a * b).sum())
        .collect();
    let mut lines = vec!["Matriks ternormalisasi:".to_string()];
    for (i, r) in norm.iter().enumerate() {
        let cells: Vec<String> = r.iter().map(|x| f4(*x)).collect();
        lines.push(format!("  A{}  {}", i + 1, cells.join("  ")));
    }
    let mut order: Vec<usize> = (0..scores.len()).collect();
    order.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]));
    lines.push("Peringkat (skor V = jumlah bobot x nilai):".into());
    for (rank, i) in order.iter().enumerate() {
        lines.push(format!(
            "  {}. A{}  V = {}",
            rank + 1,
            i + 1,
            f4(scores[*i])
        ));
    }
    if (w.iter().sum::<f64>() - 1.0).abs() > 1e-9 {
        lines.push("peringatan: total bobot bukan 1".into());
    }
    Ok(CalcResult {
        lines,
        json: json!({"scores": scores, "ranking": order.iter().map(|i| i + 1).collect::<Vec<_>>()}),
    })
}

/// Random index Saaty untuk n = 1..=10.
const RI: [f64; 10] = [0.0, 0.0, 0.58, 0.90, 1.12, 1.24, 1.32, 1.41, 1.45, 1.49];

pub fn ahp(args: &[String]) -> Result<CalcResult, CalcError> {
    let a = parse_matrix(&args[0])?;
    let n = a.len();
    if a.iter().any(|r| r.len() != n) {
        return input("AHP matrix must be square");
    }
    if n > 10 {
        return input("AHP supports up to 10 criteria (random index table)");
    }
    for (i, row) in a.iter().enumerate() {
        if (row[i] - 1.0).abs() > 1e-9 {
            return input(format!("diagonal entry {} must be 1", i + 1));
        }
        for (j, &x) in row.iter().enumerate() {
            if x <= 0.0 {
                return input("all entries must be greater than 0");
            }
            if (x * a[j][i] - 1.0).abs() > 1e-6 {
                return input(format!(
                    "not reciprocal: a[{0}][{1}] * a[{1}][{0}] must be 1",
                    i + 1,
                    j + 1
                ));
            }
        }
    }
    let nf = n as f64;
    let mut w = vec![1.0 / nf; n];
    for _ in 0..10_000 {
        let mut next: Vec<f64> = a
            .iter()
            .map(|r| r.iter().zip(&w).map(|(x, y)| x * y).sum())
            .collect();
        let s: f64 = next.iter().sum();
        next.iter_mut().for_each(|x| *x /= s);
        let diff: f64 = next.iter().zip(&w).map(|(x, y)| (x - y).abs()).sum();
        w = next;
        if diff < 1e-14 {
            break;
        }
    }
    let lambda: f64 = a
        .iter()
        .zip(&w)
        .map(|(r, wi)| r.iter().zip(&w).map(|(x, y)| x * y).sum::<f64>() / wi)
        .sum::<f64>()
        / nf;
    let ci = if n > 1 {
        (lambda - nf) / (nf - 1.0)
    } else {
        0.0
    };
    let cr = if RI[n - 1] > 0.0 { ci / RI[n - 1] } else { 0.0 };
    let mut lines: Vec<String> = w
        .iter()
        .enumerate()
        .map(|(i, x)| format!("  K{}  bobot {}", i + 1, f4(*x)))
        .collect();
    lines.insert(0, "Prioritas (eigenvector ternormalisasi):".into());
    lines.push(kv("lambda maks", f4(lambda)));
    lines.push(kv("CI", f4(ci)));
    lines.push(kv("CR", f4(cr)));
    lines.push(kv(
        "konsistensi",
        if cr < 0.1 {
            "konsisten (CR < 0,1)"
        } else {
            "TIDAK konsisten (CR >= 0,1), ulangi penilaian"
        },
    ));
    Ok(CalcResult {
        lines,
        json: json!({"weights": w, "lambda_max": lambda, "ci": ci, "cr": cr, "consistent": cr < 0.1}),
    })
}
