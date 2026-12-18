//! ipynb: kernel, sel (jenis + 1 baris awal), ada tidaknya output.

use crate::{file_size, head_line, io_msg, json_base, Report, Visit};
use kit_core::error::KitError;
use kit_core::text::one_line;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

#[derive(Deserialize, Default)]
struct Meta {
    kernelspec: Option<Kernel>,
    language_info: Option<Lang>,
}

#[derive(Deserialize, Default)]
struct Kernel {
    name: Option<String>,
    display_name: Option<String>,
}

#[derive(Deserialize, Default)]
struct Lang {
    name: Option<String>,
    version: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Source {
    One(String),
    Many(Vec<String>),
}

impl Default for Source {
    fn default() -> Self {
        Source::Many(Vec::new())
    }
}

impl Source {
    fn text(&self) -> String {
        match self {
            Source::One(s) => s.clone(),
            Source::Many(v) => v.concat(),
        }
    }
}

#[derive(Deserialize)]
struct Cell<O> {
    #[serde(default)]
    cell_type: String,
    #[serde(default)]
    source: Source,
    #[serde(default = "Vec::new")]
    outputs: Vec<O>,
}

#[derive(Deserialize)]
struct Notebook<O> {
    #[serde(default)]
    metadata: Meta,
    #[serde(default)]
    nbformat: u32,
    #[serde(default)]
    nbformat_minor: u32,
    cells: Option<Vec<Cell<O>>>,
    worksheets: Option<IgnoredAny>,
}

fn load<O: DeserializeOwned>(path: &Path) -> Result<(Notebook<O>, u64), KitError> {
    let bytes = file_size(path)?;
    let data = fs::read(path)
        .map_err(|e| KitError::input(format!("cannot read {}: {}", path.display(), io_msg(&e))))?;
    let nb: Notebook<O> = serde_json::from_slice(&data)
        .map_err(|e| KitError::input(format!("not a valid ipynb (json): {e}")))?;
    if nb.cells.is_none() {
        return Err(KitError::input(if nb.worksheets.is_some() {
            "unsupported ipynb: nbformat 3 (worksheets); convert to nbformat 4"
        } else {
            "not a valid ipynb: missing 'cells'"
        }));
    }
    Ok((nb, bytes))
}

fn kernel_line(nb: &Notebook<IgnoredAny>) -> String {
    let mut parts = Vec::new();
    if let Some(k) = &nb.metadata.kernelspec {
        match (&k.name, &k.display_name) {
            (Some(n), Some(d)) if n != d => parts.push(format!("kernel {n} ({d})")),
            (Some(n), _) | (None, Some(n)) => parts.push(format!("kernel {n}")),
            _ => {}
        }
    }
    if parts.is_empty() {
        parts.push("kernel -".into());
    }
    parts.push(format!("nbformat {}.{}", nb.nbformat, nb.nbformat_minor));
    if let Some(l) = &nb.metadata.language_info {
        if let Some(n) = &l.name {
            parts.push(match &l.version {
                Some(v) => format!("{n} {v}"),
                None => n.clone(),
            });
        }
    }
    parts.join(", ")
}

fn first_line(src: &str) -> String {
    let l = src.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    one_line(l, 90)
}

fn kind_label(t: &str) -> &str {
    match t {
        "markdown" => "md",
        "code" => "code",
        "raw" => "raw",
        other => other,
    }
}

pub fn summary(path: &Path) -> Result<Report, KitError> {
    let (nb, bytes) = load::<IgnoredAny>(path)?;
    let cells = nb.cells.as_deref().unwrap_or(&[]);
    let count = |t: &str| cells.iter().filter(|c| c.cell_type == t).count();
    let (code, md, raw) = (count("code"), count("markdown"), count("raw"));
    let with_out = cells
        .iter()
        .filter(|c| c.cell_type == "code" && !c.outputs.is_empty())
        .count();

    let mut m = json_base("ipynb", path, bytes);
    m.insert(
        "kernel".into(),
        json!(nb.metadata.kernelspec.as_ref().and_then(|k| k.name.clone())),
    );
    m.insert(
        "nbformat".into(),
        json!(format!("{}.{}", nb.nbformat, nb.nbformat_minor)),
    );
    m.insert("cells".into(), json!(cells.len()));
    m.insert("code".into(), json!(code));
    m.insert("markdown".into(), json!(md));
    m.insert("raw".into(), json!(raw));
    m.insert("code_with_output".into(), json!(with_out));
    m.insert(
        "items".into(),
        json!(cells
            .iter()
            .enumerate()
            .map(|(i, c)| json!({
                "n": i + 1,
                "type": c.cell_type,
                "first_line": first_line(&c.source.text()),
                "has_output": !c.outputs.is_empty(),
            }))
            .collect::<Vec<_>>()),
    );
    let mut r = Report::new(Value::Object(m));
    r.line(head_line(
        "ipynb",
        path,
        bytes,
        &format!("{} cells", cells.len()),
    ));
    r.line(kernel_line(&nb));
    let mut counts = format!("{code} code ({with_out} with output), {md} markdown");
    if raw > 0 {
        counts.push_str(&format!(", {raw} raw"));
    }
    r.line(format!("cells: {counts}"));
    let w = cells.len().to_string().len();
    for (i, c) in cells.iter().enumerate() {
        let out = if c.cell_type == "code" && !c.outputs.is_empty() {
            "  [out]"
        } else {
            ""
        };
        r.line(format!(
            "  {:>w$} {:<4} {}{out}",
            i + 1,
            kind_label(&c.cell_type),
            first_line(&c.source.text())
        ));
    }
    Ok(r)
}

pub fn scan(path: &Path, v: Visit) -> Result<(), KitError> {
    let (nb, _) = load::<IgnoredAny>(path)?;
    for (i, c) in nb.cells.unwrap_or_default().iter().enumerate() {
        let text = c.source.text();
        for (j, line) in text.lines().enumerate() {
            if !v(&format!("c{}:{}", i + 1, j + 1), line) {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Teks keluaran sel (stream atau text/plain), maksimal `MAX_OUT_LINES` baris; gambar hanya dilabeli.
const MAX_OUT_LINES: usize = 15;

fn describe_output(o: &Value, lines: &mut Vec<String>) {
    let join = |v: &Value| -> String {
        match v {
            Value::String(s) => s.clone(),
            Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
            _ => String::new(),
        }
    };
    match o.get("output_type").and_then(Value::as_str).unwrap_or("") {
        "stream" => {
            for l in join(&o["text"]).lines() {
                lines.push(l.to_string());
            }
        }
        "execute_result" | "display_data" => {
            let data = &o["data"];
            if let Some(obj) = data.as_object() {
                if let Some(t) = obj.get("text/plain") {
                    for l in join(t).lines() {
                        lines.push(l.to_string());
                    }
                }
                for k in obj.keys().filter(|k| k.starts_with("image/")) {
                    lines.push(format!("[{k}]"));
                }
            }
        }
        "error" => {
            let name = o["ename"].as_str().unwrap_or("error");
            let val = o["evalue"].as_str().unwrap_or("");
            lines.push(format!("{name}: {val}"));
        }
        _ => {}
    }
}

/// `--section <n>`: sumber lengkap sel ke-n dan cuplikan outputnya.
pub fn section(path: &Path, id: &str) -> Result<Report, KitError> {
    let (nb, bytes) = load::<Value>(path)?;
    let cells = nb.cells.unwrap_or_default();
    let n: usize = id
        .trim()
        .parse()
        .map_err(|_| KitError::usage(format!("bad cell number '{id}' (use 1..{})", cells.len())))?;
    if n == 0 || n > cells.len() {
        return Err(KitError::input(format!(
            "cell {n} out of range (1..{})",
            cells.len()
        )));
    }
    let c = &cells[n - 1];
    let src = c.source.text();
    let mut out_lines = Vec::new();
    for o in &c.outputs {
        describe_output(o, &mut out_lines);
    }
    let mut m = json_base("ipynb", path, bytes);
    m.insert("cell".into(), json!(n));
    m.insert("type".into(), json!(c.cell_type));
    m.insert("source".into(), json!(src));
    m.insert("outputs".into(), json!(c.outputs.len()));
    m.insert(
        "output_text".into(),
        json!(out_lines.iter().take(MAX_OUT_LINES).collect::<Vec<_>>()),
    );
    let mut r = Report::new(Value::Object(m));
    r.line(format!("cell {n} ({})", kind_label(&c.cell_type)));
    for l in src.lines() {
        r.line(l.to_string());
    }
    if !c.outputs.is_empty() {
        r.line(format!("-- {} output(s) --", c.outputs.len()));
        for l in out_lines.iter().take(MAX_OUT_LINES) {
            r.line(kit_core::text::truncate_chars(l, 160));
        }
        if out_lines.len() > MAX_OUT_LINES {
            r.line(format!(
                "... {} more output lines",
                out_lines.len() - MAX_OUT_LINES
            ));
        }
    }
    Ok(r)
}
