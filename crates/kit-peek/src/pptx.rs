//! pptx: judul dan jumlah teks/gambar tiap slide, urut sesuai presentasi (bukan nama berkas).

use crate::ooxml::Package;
use crate::xml::{Ev, Events};
use crate::{file_size, head_line, json_base, Report, Visit};
use kit_core::error::KitError;
use kit_core::text::one_line;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

pub struct Slide {
    pub title: Option<String>,
    /// Jumlah bentuk yang berisi teks (judul ikut dihitung).
    pub text_shapes: usize,
    pub images: usize,
    /// Setiap paragraf teks, berurutan.
    pub lines: Vec<String>,
}

/// `ppt/_rels/presentation.xml.rels`: id relasi -> path bagian.
fn parse_rels(bytes: &[u8]) -> Result<HashMap<String, String>, KitError> {
    let mut map = HashMap::new();
    let mut ev = Events::new(bytes, "ppt/_rels/presentation.xml.rels");
    while let Some(e) = ev.next_event()? {
        if let Ev::Start(t) | Ev::Empty(t) = e {
            if t.name == "Relationship" {
                if let (Some(id), Some(target)) = (t.attr("Id"), t.attr("Target")) {
                    let path = match target.strip_prefix('/') {
                        Some(abs) => abs.to_string(),
                        None => format!("ppt/{target}"),
                    };
                    map.insert(id.to_string(), path);
                }
            }
        }
    }
    Ok(map)
}

/// Urutan slide dari `p:sldIdLst` (relasi `r:id`).
fn slide_order(pres: &[u8]) -> Result<Vec<String>, KitError> {
    let mut ids = Vec::new();
    let mut ev = Events::new(pres, "ppt/presentation.xml");
    while let Some(e) = ev.next_event()? {
        if let Ev::Start(t) | Ev::Empty(t) = e {
            if t.name == "sldId" {
                if let Some(r) = t.attr_q("r:id") {
                    ids.push(r.to_string());
                }
            }
        }
    }
    Ok(ids)
}

fn parse_slide(bytes: &[u8], what: &str) -> Result<Slide, KitError> {
    let mut s = Slide {
        title: None,
        text_shapes: 0,
        images: 0,
        lines: Vec::new(),
    };
    let mut ev = Events::new(bytes, what);
    let mut in_sp = false;
    let mut sp_is_title = false;
    let mut sp_has_text = false;
    let mut in_t = false;
    let mut para = String::new();
    let mut title = String::new();
    while let Some(e) = ev.next_event()? {
        match e {
            Ev::Start(t) => match t.name.as_str() {
                "sp" => {
                    in_sp = true;
                    sp_is_title = false;
                    sp_has_text = false;
                }
                "pic" => s.images += 1,
                "t" => in_t = true,
                "p" => para.clear(),
                "ph" if in_sp => {
                    sp_is_title = matches!(t.attr("type"), Some("title" | "ctrTitle"));
                }
                _ => {}
            },
            Ev::Empty(t) => match t.name.as_str() {
                "pic" => s.images += 1,
                "ph" if in_sp => {
                    sp_is_title = matches!(t.attr("type"), Some("title" | "ctrTitle"));
                }
                "br" => para.push(' '),
                _ => {}
            },
            Ev::Text(x) if in_t => para.push_str(&x),
            Ev::End(n) => match n.as_str() {
                "t" => in_t = false,
                "p" => {
                    let line = para.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !line.is_empty() {
                        if in_sp {
                            sp_has_text = true;
                        }
                        if in_sp && sp_is_title {
                            if !title.is_empty() {
                                title.push(' ');
                            }
                            title.push_str(&line);
                        }
                        s.lines.push(line);
                    }
                    para.clear();
                }
                "sp" => {
                    if sp_has_text {
                        s.text_shapes += 1;
                    }
                    in_sp = false;
                    sp_is_title = false;
                }
                _ => {}
            },
            _ => {}
        }
    }
    s.title = if !title.is_empty() {
        Some(title)
    } else {
        s.lines.first().cloned()
    };
    Ok(s)
}

pub fn parse(path: &Path) -> Result<Vec<Slide>, KitError> {
    file_size(path)?;
    let mut pkg = Package::open(path, "pptx")?;
    let pres = pkg.require("ppt/presentation.xml")?;
    let order = slide_order(&pres)?;
    let rels = match pkg.read("ppt/_rels/presentation.xml.rels")? {
        Some(b) => parse_rels(&b)?,
        None => HashMap::new(),
    };
    let mut slides = Vec::new();
    for rid in order {
        let Some(part) = rels.get(&rid) else { continue };
        let Some(bytes) = pkg.read(part)? else {
            continue;
        };
        slides.push(parse_slide(&bytes, part)?);
    }
    Ok(slides)
}

pub fn summary(path: &Path) -> Result<Report, KitError> {
    let bytes = file_size(path)?;
    let slides = parse(path)?;
    let mut m = json_base("pptx", path, bytes);
    m.insert("slides".into(), json!(slides.len()));
    m.insert(
        "items".into(),
        json!(slides
            .iter()
            .enumerate()
            .map(|(i, s)| json!({
                "n": i + 1,
                "title": s.title,
                "text_shapes": s.text_shapes,
                "images": s.images,
            }))
            .collect::<Vec<_>>()),
    );
    let mut r = Report::new(Value::Object(m));
    r.line(head_line(
        "pptx",
        path,
        bytes,
        &format!("{} slides", slides.len()),
    ));
    let w = slides.len().to_string().len();
    for (i, s) in slides.iter().enumerate() {
        let title = s
            .title
            .as_deref()
            .map(|t| one_line(t, 80))
            .unwrap_or_else(|| "(no text)".into());
        r.line(format!(
            "  {:>w$}  {title}  [{} text, {} img]",
            i + 1,
            s.text_shapes,
            s.images
        ));
    }
    Ok(r)
}

pub fn scan(path: &Path, v: Visit) -> Result<(), KitError> {
    for (i, s) in parse(path)?.iter().enumerate() {
        for (j, line) in s.lines.iter().enumerate() {
            if !v(&format!("s{}:{}", i + 1, j + 1), line) {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Teks slide `a..=b` (`--page`).
pub fn slides(path: &Path, a: usize, b: usize) -> Result<Report, KitError> {
    let bytes = file_size(path)?;
    let all = parse(path)?;
    if a > all.len() {
        return Err(KitError::input(format!(
            "slide {a} out of range (1..{})",
            all.len()
        )));
    }
    let b = b.min(all.len());
    let mut m = json_base("pptx", path, bytes);
    let mut items = Vec::new();
    let mut r = Report::new(Value::Null);
    for n in a..=b {
        let s = &all[n - 1];
        r.line(format!(
            "slide {n}: {}",
            s.title
                .as_deref()
                .map(|t| one_line(t, 100))
                .unwrap_or_default()
        ));
        for l in &s.lines {
            r.line(format!("  {l}"));
        }
        items.push(json!({"n": n, "title": s.title, "lines": s.lines}));
    }
    m.insert("slides".into(), json!(items));
    r.json = Value::Object(m);
    Ok(r)
}
