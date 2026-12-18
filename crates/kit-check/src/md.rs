//! Pemeriksaan sumber Markdown: aturan yang sama dengan docx, pada model `kit-make`.

use crate::common::*;
use crate::{Facts, Finding, Options};
use kit_core::error::KitError;
use kit_make::model::*;
use std::collections::HashSet;
use std::path::Path;

pub fn check(
    path: &Path,
    name: &str,
    opts: &Options,
    facts: Option<&Facts>,
) -> Result<Vec<Finding>, KitError> {
    let a = kit_make::analyze(
        path,
        &kit_make::Options {
            profile: opts.profile.clone(),
            sumber: opts.sumber.clone(),
        },
    )?;
    let mut out: Vec<Finding> = Vec::new();
    let at = |rule: &'static str, line: u32, msg: String| Finding {
        rule,
        loc: format!("{name}:{line}"),
        msg,
        pos: line,
    };

    // Temuan parse, resolve, dan gambar (R1, R2, R3, R7, M1, M2).
    for d in &a.diags {
        out.push(at(d.rule, d.line, d.msg.clone()));
    }

    // R3 kebalikannya: entri pustaka yang tidak pernah dikutip.
    if a.has_bib_file {
        let used: HashSet<&str> = a.resolved.used.iter().map(String::as_str).collect();
        for key in a.bib.keys() {
            if !used.contains(key) {
                out.push(Finding {
                    rule: "R3",
                    loc: format!("{}:{key}", a.bib.origin.trim_start_matches("./")),
                    msg: format!("entry '{key}' is never cited"),
                    pos: u32::MAX,
                });
            }
        }
    }

    // R4 placeholder dan R9 fakta, pada setiap potong teks.
    walk_inlines(&a.doc.blocks, &mut |inl, line| {
        let text = plain(inl);
        if let Some(m) = placeholder(&text) {
            out.push(at(
                "R4",
                line,
                format!("placeholder left: {}", clip(&m, 30)),
            ));
        }
        if let Some(f) = facts {
            for msg in f.check(&text) {
                out.push(at("R9", line, msg));
            }
        }
    });

    // R6 loncat level heading.
    let heads: Vec<(u8, u32, String)> = a
        .doc
        .blocks
        .iter()
        .filter_map(|n| match &n.block {
            Block::Heading(h) => Some((h.level, n.line, plain(&h.text))),
            _ => None,
        })
        .collect();
    let levels: Vec<u8> = heads.iter().map(|h| h.0).collect();
    for i in level_jumps(&levels) {
        out.push(at(
            "R6",
            heads[i].1,
            format!(
                "heading level jumps from {} to {} at '{}'",
                heads[i - 1].0,
                heads[i].0,
                clip(&heads[i].2, 40)
            ),
        ));
    }

    // R7 tabel/gambar tanpa judul dan R8 sel kosong.
    let mut tab_n = 0usize;
    scan_blocks(&a.doc.blocks, &mut |n: &Node| match &n.block {
        Block::Table(t) => {
            tab_n += 1;
            if t.caption.is_none() {
                out.push(at(
                    "R7",
                    n.line,
                    format!("table {tab_n} has no caption (add `: Title {{#tab:id}}` below it)"),
                ));
            }
            let rows = std::iter::once(&t.head).chain(t.rows.iter());
            for (r, cells) in rows.enumerate() {
                for (c, cell) in cells.iter().enumerate() {
                    if plain(cell).trim().is_empty() {
                        out.push(at(
                            "R8",
                            n.line,
                            format!("table {tab_n} row {} column {} is empty", r + 1, c + 1),
                        ));
                    }
                }
            }
        }
        Block::Figure(f) if f.caption.is_none() => {
            let why = if f.id.is_some() {
                "has an id but no title, so it cannot be referenced"
            } else {
                "has no title (put it in the alt text: ![Title](path))"
            };
            out.push(at(
                "R7",
                n.line,
                format!("figure '{}' {why}", clip(&f.path, 40)),
            ));
        }
        _ => {}
    });
    Ok(out)
}

fn scan_blocks(nodes: &[Node], f: &mut dyn FnMut(&Node)) {
    for n in nodes {
        f(n);
        match &n.block {
            Block::List { items, .. } => {
                for it in items {
                    scan_blocks(it, f);
                }
            }
            Block::Quote(inner) => scan_blocks(inner, f),
            _ => {}
        }
    }
}
