//! kit-make: Markdown + profil TOML -> docx (DESIGN.md bagian 5 dan 6).
//!
//! Alur: `analyze` (parse, profil, sumber, penomoran, gambar) lalu `make` (tulis docx).
//! `kit-check` memakai `analyze` yang sama untuk memeriksa sumber Markdown.

pub mod bib;
pub mod docx;
pub mod images;
pub mod model;
pub mod ooxml;
pub mod parse;
pub mod profile;
pub mod resolve;

use bib::Bib;
use kit_core::error::KitError;
use model::{Diag, Doc};
use profile::Loaded;
use resolve::Resolved;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// Hasil analisis satu sumber Markdown.
pub struct Analysis {
    pub doc: Doc,
    pub loaded: Loaded,
    pub bib: Bib,
    pub has_bib_file: bool,
    pub resolved: Resolved,
    pub images: images::ImageMap,
    pub logo: Option<images::Img>,
    /// Folder sumber, tempat jalur relatif (gambar, sumber.toml) diselesaikan.
    pub src_dir: PathBuf,
    /// Semua temuan (parse, resolve, gambar), urut menurut baris.
    pub diags: Vec<Diag>,
}

#[derive(Default, Clone)]
pub struct Options {
    /// Profil (nama bawaan atau berkas); menimpa front-matter. Relatif terhadap folder kerja.
    pub profile: Option<String>,
    /// Berkas sumber pustaka; menimpa front-matter dan `sumber.toml`.
    pub sumber: Option<PathBuf>,
}

pub fn read_source(path: &Path) -> Result<String, KitError> {
    let meta = fs::metadata(path)
        .map_err(|_| KitError::input(format!("cannot read {}: no such file", path.display())))?;
    if !meta.is_file() {
        return Err(KitError::input(format!("not a file: {}", path.display())));
    }
    if meta.len() > parse::MAX_SRC as u64 {
        return Err(KitError::input(format!(
            "source too large: {} bytes (max {})",
            meta.len(),
            parse::MAX_SRC
        )));
    }
    let bytes = fs::read(path)
        .map_err(|e| KitError::input(format!("cannot read {}: {e}", path.display())))?;
    String::from_utf8(bytes)
        .map_err(|_| KitError::input(format!("{} is not valid UTF-8", path.display())))
}

pub fn analyze(src: &Path, opts: &Options) -> Result<Analysis, KitError> {
    let text = read_source(src)?;
    let parsed = parse::parse(&text)?;
    let mut doc = parsed.doc;
    let src_dir = src
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    // Profil: --profile (relatif ke folder kerja) > front-matter (relatif ke sumber) > bawaan.
    let loaded = match (&opts.profile, &doc.front.profile) {
        (Some(p), _) => profile::load(p, Path::new("."))?,
        (None, Some(p)) => profile::load(p, &src_dir)?,
        (None, None) => profile::load(profile::BUILTIN_NAME, &src_dir)?,
    };

    // Sumber pustaka: --sumber > front-matter > sumber.toml di folder sumber.
    let (bib, has_bib_file) = if let Some(p) = &opts.sumber {
        (Bib::load(p)?, true)
    } else if let Some(p) = &doc.front.sumber {
        (Bib::load(&src_dir.join(p))?, true)
    } else {
        let p = src_dir.join("sumber.toml");
        if p.is_file() {
            (Bib::load(&p)?, true)
        } else {
            (Bib::default(), false)
        }
    };

    let mut diags = parsed.diags;
    let resolved = resolve::resolve(&mut doc, &loaded.profile, &bib, has_bib_file);
    diags.extend(resolved.diags.iter().cloned());
    let (images, img_diags) = images::load(&doc, &src_dir);
    diags.extend(img_diags);

    let logo = match &loaded.profile.cover.logo {
        Some(p) if loaded.profile.sections.cover => match images::load_one(p, &loaded.base) {
            Ok(i) => Some(i),
            Err(m) => {
                diags.push(Diag::fatal("M1", 1, format!("cover logo: {m}")));
                None
            }
        },
        _ => None,
    };
    diags.sort_by_key(|d| d.line);
    Ok(Analysis {
        doc,
        loaded,
        bib,
        has_bib_file,
        resolved,
        images,
        logo,
        src_dir,
        diags,
    })
}

pub struct MakeOpts {
    pub base: Options,
    pub out: Option<PathBuf>,
    pub force: bool,
}

pub struct MakeReport {
    pub lines: Vec<String>,
    pub json: Value,
}

pub fn make(src: &Path, opts: &MakeOpts) -> Result<MakeReport, KitError> {
    let a = analyze(src, &opts.base)?;
    let name = src
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| src.display().to_string());
    let fatal: Vec<&Diag> = a.diags.iter().filter(|d| d.fatal).collect();
    if let Some(first) = fatal.first() {
        let more = if fatal.len() > 1 {
            format!(
                " (+{} more; run `kit check {}`)",
                fatal.len() - 1,
                src.display()
            )
        } else {
            String::new()
        };
        return Err(KitError::input(format!(
            "{name}:{} {} {}{more}",
            first.line, first.rule, first.msg
        )));
    }

    let out_path = match &opts.out {
        Some(p) => p.clone(),
        None => {
            let stem = src
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "out".into());
            PathBuf::from(format!("{stem}.docx"))
        }
    };
    if out_path.extension().and_then(|e| e.to_str()) != Some("docx") {
        return Err(KitError::usage("output must end in .docx"));
    }
    if out_path.exists() && !opts.force {
        return Err(KitError::usage(format!(
            "{} exists (use --force to overwrite)",
            out_path.display()
        )));
    }

    let bytes = docx::render(&docx::Input {
        doc: &a.doc,
        prof: &a.loaded.profile,
        bib: &a.bib,
        used: &a.resolved.used,
        targets: &a.resolved.targets,
        images: &a.images,
        logo: a.logo.as_ref(),
    })?;

    // Tulis ke berkas sementara lalu ganti nama: tidak ada docx setengah jadi.
    let tmp = out_path.with_extension("docx.kit-tmp");
    fs::write(&tmp, &bytes)
        .map_err(|e| KitError::input(format!("cannot write {}: {e}", out_path.display())))?;
    if let Err(e) = fs::rename(&tmp, &out_path) {
        let _ = fs::remove_file(&tmp);
        return Err(KitError::input(format!(
            "cannot write {}: {e}",
            out_path.display()
        )));
    }

    let s = a.resolved.stats;
    let kb = bytes.len() as f64 / 1024.0;
    let mut lines = vec![format!(
        "docx  {}  {kb:.1} KB  profile {}",
        out_path.display(),
        a.loaded.name
    )];
    lines.push(format!(
        "headings {}, tables {}, figures {}, refs {}, cites {}, references {}",
        s.headings,
        s.tables,
        s.figures,
        s.refs,
        s.cites,
        a.resolved.used.len()
    ));
    for d in a.diags.iter().filter(|d| !d.fatal).take(5) {
        lines.push(format!("warn: {name}:{} {} {}", d.line, d.rule, d.msg));
    }
    if a.loaded.profile.sections.toc
        && a.doc.blocks.iter().any(|n| {
            matches!(&n.block, model::Block::Heading(h) if h.level <= a.loaded.profile.headings.levels)
        })
    {
        lines.push(
            "toc: page numbers fill in when opened in Word (confirm the field update)".into(),
        );
    }
    let json = json!({
        "kind": "docx",
        "path": out_path.display().to_string(),
        "bytes": bytes.len(),
        "profile": a.loaded.name,
        "headings": s.headings,
        "tables": s.tables,
        "figures": s.figures,
        "refs": s.refs,
        "cites": s.cites,
        "references": a.resolved.used.len(),
        "warnings": a.diags.iter().filter(|d| !d.fatal).count(),
    });
    Ok(MakeReport { lines, json })
}
