//! zip dan folder: pohon 2 level, bahasa dan LOC per ekstensi, manifest, entry point, README.
//!
//! Aman untuk masukan tak tepercaya: tidak ada yang diekstrak; nama entri berbahaya
//! (zip-slip) diabaikan; isi dibaca terbatas per berkas dan total; symlink tidak diikuti.

use crate::{file_size, head_line, io_msg, json_base, Report, Visit, MAX_ENTRIES};
use kit_core::error::KitError;
use kit_core::text::{human_bytes, one_line, truncate_chars};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use zip::result::ZipError;
use zip::ZipArchive;

/// Batas baca isi satu berkas dan total dalam satu perintah.
const READ_CAP: u64 = 1 << 20;
const TOTAL_READ: u64 = 64 << 20;
const MAX_DEPTH: usize = 12;
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    ".kit-out",
    "__pycache__",
    ".venv",
    "venv",
    "__MACOSX",
];
const MANIFESTS: &[&str] = &[
    "Cargo.toml",
    "package.json",
    "pom.xml",
    "composer.json",
    "pyproject.toml",
    "requirements.txt",
    "go.mod",
    "build.gradle",
    "build.gradle.kts",
    "CMakeLists.txt",
];

struct Entry {
    /// Path relatif ber-`/`, setelah akar tunggal dibuang.
    path: String,
    size: u64,
    zip_idx: usize,
    /// Isi tidak boleh dibaca (rasio kompresi mencurigakan).
    no_read: bool,
}

enum Root {
    Dir(PathBuf),
    Zip(ZipArchive<File>),
}

struct Src {
    root: Root,
    entries: Vec<Entry>,
    /// Akar tunggal yang dibuang dari nama (`proj/`), bila ada.
    stripped: Option<String>,
    warns: Vec<String>,
    skipped: BTreeSet<String>,
    read_total: u64,
}

fn unsafe_name(name: &str) -> bool {
    name.contains('\0')
        || name.starts_with('/')
        || name.starts_with('\\')
        || name.split(['/', '\\']).any(|c| c == "..")
        || name.as_bytes().get(1) == Some(&b':')
}

fn junk(name: &str) -> bool {
    name.split('/').next() == Some("__MACOSX") || name.ends_with(".DS_Store")
}

impl Src {
    fn open(path: &Path, is_dir: bool) -> Result<Src, KitError> {
        let mut src = Src {
            root: Root::Dir(path.to_path_buf()),
            entries: Vec::new(),
            stripped: None,
            warns: Vec::new(),
            skipped: BTreeSet::new(),
            read_total: 0,
        };
        if is_dir {
            src.walk_dir(path)?;
        } else {
            src.open_zip(path)?;
        }
        src.entries.sort_by(|a, b| a.path.cmp(&b.path));
        src.strip_single_root();
        if !is_dir {
            src.drop_skipped_dirs();
        }
        Ok(src)
    }

    /// Zip diperlakukan sama seperti folder: `.git`, `node_modules`, dst. tidak ikut dihitung.
    fn drop_skipped_dirs(&mut self) {
        let mut hit = BTreeSet::new();
        self.entries.retain(|e| {
            let mut parts = e.path.split('/').peekable();
            while let Some(c) = parts.next() {
                if parts.peek().is_some() && SKIP_DIRS.contains(&c) {
                    hit.insert(c.to_string());
                    return false;
                }
            }
            true
        });
        self.skipped.extend(hit);
    }

    fn open_zip(&mut self, path: &Path) -> Result<(), KitError> {
        file_size(path)?;
        let file = File::open(path).map_err(|e| {
            KitError::input(format!("cannot read {}: {}", path.display(), io_msg(&e)))
        })?;
        let mut zip =
            ZipArchive::new(file).map_err(|e| KitError::input(format!("not a valid zip: {e}")))?;
        if zip.len() > MAX_ENTRIES {
            return Err(KitError::input(format!(
                "too many entries in zip: {} (max {MAX_ENTRIES})",
                zip.len()
            )));
        }
        let (mut unsafe_n, mut bomb_n, mut total) = (0usize, 0usize, 0u64);
        for i in 0..zip.len() {
            let Ok(e) = zip.by_index_raw(i) else { continue };
            if e.is_dir() {
                continue;
            }
            let name = e.name().unwrap_or_default().into_owned();
            if unsafe_name(&name) {
                unsafe_n += 1;
                continue;
            }
            if junk(&name) {
                continue;
            }
            let size = e.size();
            total = total.saturating_add(size);
            let ratio_bad = size > (10 << 20) && size / e.compressed_size().max(1) > 200;
            if ratio_bad {
                bomb_n += 1;
            }
            self.entries.push(Entry {
                path: name,
                size,
                zip_idx: i,
                no_read: ratio_bad,
            });
        }
        if unsafe_n > 0 {
            self.warns.push(format!(
                "{unsafe_n} entries with unsafe paths ('..' or absolute) ignored"
            ));
        }
        if bomb_n > 0 {
            self.warns.push(format!(
                "{bomb_n} entries with compression ratio >200 (possible zip bomb): content not read"
            ));
        }
        if total > (4u64 << 30) {
            self.warns.push(format!(
                "declared uncompressed size is {}",
                human_bytes(total)
            ));
        }
        self.root = Root::Zip(zip);
        Ok(())
    }

    fn walk_dir(&mut self, root: &Path) -> Result<(), KitError> {
        let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
        while let Some((dir, rel, depth)) = stack.pop() {
            let rd = fs::read_dir(&dir).map_err(|e| {
                KitError::input(format!("cannot read {}: {}", dir.display(), io_msg(&e)))
            })?;
            for ent in rd.flatten() {
                let name = ent.file_name().to_string_lossy().into_owned();
                let Ok(meta) = fs::symlink_metadata(ent.path()) else {
                    continue;
                };
                if meta.file_type().is_symlink() {
                    continue;
                }
                let rel_path = if rel.is_empty() {
                    name.clone()
                } else {
                    format!("{rel}/{name}")
                };
                if meta.is_dir() {
                    if SKIP_DIRS.contains(&name.as_str()) {
                        self.skipped.insert(name);
                    } else if depth + 1 > MAX_DEPTH {
                        self.skipped.insert(format!("{rel_path} (too deep)"));
                    } else {
                        stack.push((ent.path(), rel_path, depth + 1));
                    }
                } else if meta.is_file() {
                    if junk(&rel_path) {
                        continue;
                    }
                    if self.entries.len() >= MAX_ENTRIES {
                        return Err(KitError::input(format!(
                            "too many files in folder (max {MAX_ENTRIES})"
                        )));
                    }
                    self.entries.push(Entry {
                        path: rel_path,
                        size: meta.len(),
                        zip_idx: 0,
                        no_read: false,
                    });
                }
            }
        }
        Ok(())
    }

    /// Bila semua berkas ada di bawah satu folder (`proj/...`), buang awalan itu dari tampilan.
    fn strip_single_root(&mut self) {
        if self.entries.len() < 2 || !matches!(self.root, Root::Zip(_)) {
            return;
        }
        let first = self.entries[0]
            .path
            .split('/')
            .next()
            .unwrap_or("")
            .to_string();
        let all = self
            .entries
            .iter()
            .all(|e| e.path.split_once('/').is_some_and(|(h, _)| h == first));
        if all && !first.is_empty() {
            let pre = format!("{first}/");
            for e in &mut self.entries {
                e.path = e.path[pre.len()..].to_string();
            }
            self.stripped = Some(pre);
        }
    }

    /// Baca paling banyak `READ_CAP` byte berkas ke-`i`; `None` bila tak terbaca atau anggaran habis.
    fn read(&mut self, i: usize) -> Option<Vec<u8>> {
        if self.entries[i].no_read || self.read_total >= TOTAL_READ {
            return None;
        }
        let want = self.entries[i].size.min(READ_CAP);
        let mut buf = Vec::new();
        match &mut self.root {
            Root::Dir(root) => {
                let full = root.join(&self.entries[i].path);
                File::open(full)
                    .ok()?
                    .take(READ_CAP)
                    .read_to_end(&mut buf)
                    .ok()?;
            }
            Root::Zip(z) => {
                let f = match z.by_index(self.entries[i].zip_idx) {
                    Ok(f) => f,
                    Err(ZipError::UnsupportedArchive(_) | ZipError::InvalidPassword) => {
                        return None
                    }
                    Err(_) => return None,
                };
                f.take(READ_CAP).read_to_end(&mut buf).ok()?;
            }
        }
        self.read_total += want.max(buf.len() as u64);
        Some(buf)
    }
}

fn is_binary(buf: &[u8]) -> bool {
    buf.iter().take(8192).any(|b| *b == 0)
}

fn ext_of(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    match file.rsplit_once('.') {
        Some((stem, e)) if !stem.is_empty() => e.to_ascii_lowercase(),
        _ => String::new(),
    }
}

fn lang_of(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "rs" => "Rust",
        "py" => "Python",
        "java" => "Java",
        "js" | "mjs" | "cjs" | "jsx" => "JavaScript",
        "ts" | "tsx" => "TypeScript",
        "php" => "PHP",
        "c" | "h" => "C",
        "cpp" | "cc" | "cxx" | "hpp" => "C++",
        "cs" => "C#",
        "go" => "Go",
        "rb" => "Ruby",
        "kt" => "Kotlin",
        "swift" => "Swift",
        "asm" | "s" => "Assembly",
        "sql" => "SQL",
        "html" | "htm" => "HTML",
        "css" | "scss" => "CSS",
        "sh" | "bash" => "Shell",
        "bat" | "cmd" | "ps1" => "Script",
        "md" => "Markdown",
        "txt" => "Text",
        "json" => "JSON",
        "xml" => "XML",
        "yml" | "yaml" => "YAML",
        "toml" => "TOML",
        "tex" => "LaTeX",
        "r" => "R",
        "lua" => "Lua",
        "dart" => "Dart",
        "vue" => "Vue",
        _ => return None,
    })
}

fn skip_loc(path: &str) -> bool {
    let file = path.rsplit('/').next().unwrap_or(path);
    file == "package-lock.json"
        || file == "Cargo.lock"
        || file.ends_with(".lock")
        || file.contains(".min.")
}

fn count_lines(buf: &[u8]) -> usize {
    let n = buf.iter().filter(|b| **b == b'\n').count();
    if buf.last().is_some_and(|b| *b != b'\n') {
        n + 1
    } else {
        n
    }
}

/// Apakah isi berkas menandakan titik masuk program?
fn entry_marker(ext: &str, text: &str) -> bool {
    match ext {
        "java" => text.contains("static void main"),
        "rs" => text.contains("fn main()"),
        "py" => text.contains("__name__") && text.contains("__main__"),
        "go" => text.contains("package main") && text.contains("func main()"),
        "c" | "cpp" | "cc" => text.contains("int main("),
        "cs" => text.contains("static void Main") || text.contains("static int Main"),
        "kt" => text.contains("fun main("),
        _ => false,
    }
}

const ENTRY_NAMES: &[&str] = &[
    "index.php",
    "index.html",
    "index.js",
    "server.js",
    "app.js",
    "manage.py",
    "app.py",
    "main.py",
    "main.asm",
];

#[derive(Default)]
struct Analysis {
    langs: BTreeMap<&'static str, (usize, usize)>,
    entries: Vec<String>,
    text_files: usize,
    binary_files: usize,
    unread: usize,
    manifests: Vec<(String, String)>,
    readme: Option<String>,
}

fn depth(p: &str) -> usize {
    p.matches('/').count()
}

fn analyze(src: &mut Src) -> Analysis {
    let mut a = Analysis::default();
    let mut order: Vec<usize> = (0..src.entries.len()).collect();
    // berkas dangkal lebih dulu, supaya anggaran baca habis di berkas dalam, bukan README/manifest
    order.sort_by_key(|i| (depth(&src.entries[*i].path), src.entries[*i].path.clone()));
    for i in order {
        let path = src.entries[i].path.clone();
        let file = path.rsplit('/').next().unwrap_or(&path).to_string();
        let ext = ext_of(&path);
        let lang = lang_of(&ext).filter(|_| !skip_loc(&path));
        let is_manifest = depth(&path) <= 2 && MANIFESTS.contains(&file.as_str());
        let is_readme = depth(&path) == 0 && file.to_ascii_lowercase().starts_with("readme");
        let named_entry =
            ENTRY_NAMES.contains(&file.as_str()) || path == "src/main.rs" || file == "main.go";
        if lang.is_none() && !is_manifest && !is_readme && !named_entry {
            continue;
        }
        let Some(buf) = src.read(i) else {
            a.unread += 1;
            continue;
        };
        if is_binary(&buf) {
            a.binary_files += 1;
            continue;
        }
        a.text_files += 1;
        let text = String::from_utf8_lossy(&buf);
        if let Some(l) = lang {
            let e = a.langs.entry(l).or_insert((0, 0));
            e.0 += count_lines(&buf);
            e.1 += 1;
        }
        if named_entry || entry_marker(&ext, &text) {
            a.entries.push(path.clone());
        }
        if is_manifest {
            a.manifests
                .push((path.clone(), manifest_info(&file, &text)));
        }
        if is_readme && a.readme.is_none() {
            a.readme = readme_line(&text);
        }
    }
    a.entries.sort_by_key(|p| (depth(p), p.clone()));
    a.manifests.sort_by_key(|(p, _)| (depth(p), p.clone()));
    a
}

fn readme_line(text: &str) -> Option<String> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with("[![")
                && !l.starts_with("<!--")
                && !l.starts_with("![")
                && !l.starts_with("---")
        })
        .take(2)
        .collect();
    if lines.is_empty() {
        None
    } else {
        Some(one_line(&lines.join(" / ").replace('#', ""), 150))
    }
}

/// Ringkasan satu baris isi manifest.
fn manifest_info(file: &str, text: &str) -> String {
    match file {
        "Cargo.toml" => toml_info(text, &["package", "workspace"]),
        "pyproject.toml" => toml_info(text, &["project", "tool.poetry"]),
        "package.json" => match serde_json::from_str::<Value>(text) {
            Ok(v) => {
                let mut p = Vec::new();
                if let Some(n) = v["name"].as_str() {
                    p.push(
                        format!("{n} {}", v["version"].as_str().unwrap_or(""))
                            .trim()
                            .to_string(),
                    );
                }
                if let Some(m) = v["main"].as_str() {
                    p.push(format!("main {m}"));
                }
                if let Some(s) = v["scripts"].as_object() {
                    let k: Vec<&str> = s.keys().take(4).map(String::as_str).collect();
                    if !k.is_empty() {
                        p.push(format!("scripts {}", k.join("/")));
                    }
                }
                let deps = v["dependencies"].as_object().map_or(0, |d| d.len());
                if deps > 0 {
                    p.push(format!("{deps} deps"));
                }
                p.join(", ")
            }
            Err(_) => "invalid json".into(),
        },
        "composer.json" => match serde_json::from_str::<Value>(text) {
            Ok(v) => {
                let mut p = Vec::new();
                if let Some(n) = v["name"].as_str() {
                    p.push(n.to_string());
                }
                let req = v["require"].as_object().map_or(0, |d| d.len());
                if req > 0 {
                    p.push(format!("{req} require"));
                }
                p.join(", ")
            }
            Err(_) => "invalid json".into(),
        },
        "pom.xml" => pom_info(text),
        "requirements.txt" => format!(
            "{} requirements",
            text.lines()
                .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
                .count()
        ),
        "go.mod" => text
            .lines()
            .filter(|l| l.starts_with("module ") || l.starts_with("go "))
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

/// `name`/`version` dari tabel `[package]`/`[project]`; `workspace` bila ada `[workspace]`.
fn toml_info(text: &str, tables: &[&str]) -> String {
    let mut cur = String::new();
    let (mut name, mut version) = (None, None);
    let mut workspace = false;
    for l in text.lines() {
        let l = l.trim();
        if let Some(t) = l.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            cur = t.trim().to_string();
            if cur == "workspace" {
                workspace = true;
            }
            continue;
        }
        if !tables.contains(&cur.as_str()) {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else {
            continue;
        };
        let v = v.trim().trim_matches('"').to_string();
        match k.trim() {
            "name" if name.is_none() => name = Some(v),
            "version" if version.is_none() && !v.starts_with('{') => version = Some(v),
            _ => {}
        }
    }
    let mut p = Vec::new();
    if workspace {
        p.push("workspace".to_string());
    }
    if let Some(n) = name {
        p.push(
            format!("{n} {}", version.unwrap_or_default())
                .trim()
                .to_string(),
        );
    }
    p.join("; ")
}

fn pom_info(text: &str) -> String {
    use crate::xml::{Ev, Events};
    let mut stack: Vec<String> = Vec::new();
    let (mut group, mut artifact, mut version, mut main_class) = (None, None, None, None);
    let mut ev = Events::new(text.as_bytes(), "pom.xml");
    while let Ok(Some(e)) = ev.next_event() {
        match e {
            Ev::Start(t) => stack.push(t.name),
            Ev::End(_) => {
                stack.pop();
            }
            Ev::Text(s) => {
                let s = s.trim().to_string();
                if s.is_empty() {
                    continue;
                }
                let top = stack.last().map(String::as_str).unwrap_or("");
                if stack.len() == 2 && stack[0] == "project" {
                    match top {
                        "groupId" => group = Some(s),
                        "artifactId" => artifact = Some(s),
                        "version" => version = Some(s),
                        _ => {}
                    }
                } else if top == "mainClass" && main_class.is_none() {
                    main_class = Some(s);
                }
            }
            Ev::Empty(_) => {}
        }
    }
    let mut p = Vec::new();
    if let Some(a) = artifact {
        let g = group.map(|g| format!("{g}:")).unwrap_or_default();
        p.push(
            format!("{g}{a} {}", version.unwrap_or_default())
                .trim()
                .to_string(),
        );
    }
    if let Some(m) = main_class {
        p.push(format!("mainClass {m}"));
    }
    p.join(", ")
}

/// Pohon 2 level: satu baris per entri teratas, anak tingkat dua ditulis sebaris.
fn tree_lines(entries: &[Entry]) -> Vec<String> {
    #[derive(Default)]
    struct Top {
        files: usize,
        children: BTreeMap<String, bool>, // nama -> folder?
        is_dir: bool,
    }
    let mut tops: BTreeMap<String, Top> = BTreeMap::new();
    for e in entries {
        match e.path.split_once('/') {
            None => {
                tops.entry(e.path.clone()).or_default();
            }
            Some((head, rest)) => {
                let t = tops.entry(head.to_string()).or_default();
                t.is_dir = true;
                t.files += 1;
                match rest.split_once('/') {
                    Some((child, _)) => {
                        t.children.insert(child.to_string(), true);
                    }
                    None => {
                        t.children.entry(rest.to_string()).or_insert(false);
                    }
                }
            }
        }
    }
    let mut dirs: Vec<(&String, &Top)> = tops.iter().filter(|(_, t)| t.is_dir).collect();
    let mut files: Vec<(&String, &Top)> = tops.iter().filter(|(_, t)| !t.is_dir).collect();
    dirs.sort_by_key(|(n, _)| n.to_lowercase());
    files.sort_by_key(|(n, _)| n.to_lowercase());
    let mut out = Vec::new();
    for (name, t) in dirs.iter().chain(files.iter()) {
        if !t.is_dir {
            out.push(format!("  {name}"));
            continue;
        }
        let mut kids: Vec<String> = t
            .children
            .iter()
            .map(|(k, d)| if *d { format!("{k}/") } else { k.clone() })
            .collect();
        let extra = kids.len().saturating_sub(6);
        kids.truncate(6);
        let mut s = format!("  {name}/ ({} files): {}", t.files, kids.join(", "));
        if extra > 0 {
            s.push_str(&format!(", +{extra}"));
        }
        out.push(truncate_chars(&s, 150));
    }
    out
}

pub fn summary(path: &Path, is_dir: bool) -> Result<Report, KitError> {
    let bytes = if is_dir { 0 } else { file_size(path)? };
    let mut src = Src::open(path, is_dir)?;
    let a = analyze(&mut src);
    let total: u64 = src.entries.iter().map(|e| e.size).sum();
    let kind = if is_dir { "dir" } else { "zip" };

    let mut langs: Vec<(&&str, &(usize, usize))> = a.langs.iter().collect();
    langs.sort_by(|x, y| y.1 .0.cmp(&x.1 .0).then(x.0.cmp(y.0)));

    let mut m = json_base(kind, path, bytes);
    m.insert("files".into(), json!(src.entries.len()));
    m.insert("uncompressed_bytes".into(), json!(total));
    m.insert("root".into(), json!(src.stripped));
    m.insert(
        "languages".into(),
        json!(langs
            .iter()
            .map(|(l, (loc, f))| json!({"lang": l, "loc": loc, "files": f}))
            .collect::<Vec<_>>()),
    );
    m.insert(
        "manifests".into(),
        json!(a
            .manifests
            .iter()
            .map(|(p, i)| json!({"path": p, "info": i}))
            .collect::<Vec<_>>()),
    );
    m.insert("entry_points".into(), json!(a.entries));
    m.insert("readme".into(), json!(a.readme));
    m.insert("warnings".into(), json!(src.warns));

    let mut r = Report::new(Value::Null);
    let shown_path = if is_dir {
        let n = crate::base_name(path);
        format!(
            "dir  {n}/  {} files, {}",
            src.entries.len(),
            human_bytes(total)
        )
    } else {
        head_line(
            "zip",
            path,
            bytes,
            &format!(
                "{} files, {} uncompressed",
                src.entries.len(),
                human_bytes(total)
            ),
        )
    };
    r.line(shown_path);
    if let Some(root) = &src.stripped {
        r.line(format!("root: {root}"));
    }
    if langs.is_empty() {
        r.line("langs: none recognized");
    } else {
        let shown: Vec<String> = langs
            .iter()
            .take(6)
            .map(|(l, (loc, f))| format!("{l} {loc} loc ({f})"))
            .collect();
        let more = if langs.len() > 6 {
            format!(", +{}", langs.len() - 6)
        } else {
            String::new()
        };
        r.line(format!("langs: {}{more}", shown.join(", ")));
    }
    if !a.manifests.is_empty() {
        let items: Vec<String> = a
            .manifests
            .iter()
            .take(5)
            .map(|(p, i)| {
                if i.is_empty() {
                    p.clone()
                } else {
                    format!("{p} ({i})")
                }
            })
            .collect();
        r.line(truncate_chars(
            &format!("manifest: {}", items.join("; ")),
            160,
        ));
    }
    if !a.entries.is_empty() {
        let e: Vec<&str> = a.entries.iter().take(5).map(String::as_str).collect();
        let more = if a.entries.len() > 5 {
            format!(", +{}", a.entries.len() - 5)
        } else {
            String::new()
        };
        r.line(format!("entry: {}{more}", e.join(", ")));
    }
    if let Some(l) = &a.readme {
        r.line(format!("readme: {l}"));
    }
    if !src.skipped.is_empty() {
        let s: Vec<&str> = src.skipped.iter().map(String::as_str).collect();
        r.line(format!("skipped: {}", s.join(", ")));
    }
    if a.binary_files + a.unread > 0 {
        r.line(format!(
            "note: {} binary and {} unreadable file(s) not counted",
            a.binary_files, a.unread
        ));
    }
    for w in &src.warns {
        r.line(format!("warn: {w}"));
    }
    r.line("tree:");
    let tree = tree_lines(&src.entries);
    m.insert(
        "tree".into(),
        json!(tree
            .iter()
            .map(|l| l.trim().to_string())
            .collect::<Vec<_>>()),
    );
    for l in tree {
        r.line(l);
    }
    r.json = Value::Object(m);
    Ok(r)
}

/// Teks tiap berkas teks, urut path, untuk `--find`; baris dikunjungi dengan lokasi `path:baris`.
pub fn scan(path: &Path, is_dir: bool, v: Visit) -> Result<(), KitError> {
    if !is_dir {
        file_size(path)?;
    }
    let mut src = Src::open(path, is_dir)?;
    for i in 0..src.entries.len() {
        let Some(buf) = src.read(i) else { continue };
        if is_binary(&buf) {
            continue;
        }
        let name = src.entries[i].path.clone();
        let text = String::from_utf8_lossy(&buf);
        for (n, line) in text.lines().enumerate() {
            if !v(&format!("{name}:{}", n + 1), line) {
                return Ok(());
            }
        }
    }
    Ok(())
}

const SECTION_LINES: usize = 200;

/// `--section <path>`: awal isi satu berkas, atau daftar isi bila `path` adalah folder.
pub fn section(path: &Path, is_dir: bool, want: &str) -> Result<Report, KitError> {
    let bytes = if is_dir { 0 } else { file_size(path)? };
    let mut src = Src::open(path, is_dir)?;
    let want = want.trim().trim_start_matches("./").trim_end_matches('/');
    let kind = if is_dir { "dir" } else { "zip" };
    let mut m = json_base(kind, path, bytes);

    if let Some(i) = src.entries.iter().position(|e| e.path == want) {
        let size = src.entries[i].size;
        let Some(buf) = src.read(i) else {
            return Err(KitError::input(format!(
                "cannot read '{want}' (unreadable or too suspicious)"
            )));
        };
        if is_binary(&buf) {
            return Err(KitError::input(format!(
                "'{want}' is a binary file ({})",
                human_bytes(size)
            )));
        }
        let text = String::from_utf8_lossy(&buf);
        let all: Vec<&str> = text.lines().collect();
        let shown = all.len().min(SECTION_LINES);
        let mut r = Report::new(Value::Null);
        r.line(format!("{want}  {}", human_bytes(size)));
        for l in &all[..shown] {
            r.line(truncate_chars(l, 200));
        }
        let truncated = all.len() > shown || size > READ_CAP;
        if truncated {
            r.line(format!(
                "... truncated (first {shown} lines of {})",
                human_bytes(size)
            ));
        }
        m.insert("path".into(), json!(want));
        m.insert(
            "lines".into(),
            json!(all[..shown]
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()),
        );
        m.insert("truncated".into(), json!(truncated));
        r.json = Value::Object(m);
        return Ok(r);
    }

    let prefix = format!("{want}/");
    let kids: Vec<&Entry> = src
        .entries
        .iter()
        .filter(|e| want.is_empty() || e.path.starts_with(&prefix))
        .collect();
    if kids.is_empty() {
        let hint: Vec<&str> = src
            .entries
            .iter()
            .take(5)
            .map(|e| e.path.as_str())
            .collect();
        return Err(KitError::input(format!(
            "'{want}' not found (e.g. {})",
            hint.join(", ")
        )));
    }
    let mut r = Report::new(Value::Null);
    r.line(format!("{want}/  {} file(s)", kids.len()));
    for e in kids.iter().take(100) {
        r.line(format!("  {}  {}", e.path, human_bytes(e.size)));
    }
    if kids.len() > 100 {
        r.line(format!("  ... +{} more", kids.len() - 100));
    }
    m.insert("path".into(), json!(want));
    m.insert(
        "files".into(),
        json!(kids
            .iter()
            .map(|e| json!({"path": e.path, "bytes": e.size}))
            .collect::<Vec<_>>()),
    );
    r.json = Value::Object(m);
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsafe_names_detected() {
        assert!(unsafe_name("../evil"));
        assert!(unsafe_name("a/../../evil"));
        assert!(unsafe_name("/etc/passwd"));
        assert!(unsafe_name("C:\\x"));
        assert!(unsafe_name("a\\..\\b"));
        assert!(!unsafe_name("src/main.rs"));
        assert!(!unsafe_name("a..b/c"));
    }

    #[test]
    fn extension_and_lines() {
        assert_eq!(ext_of("src/Main.JAVA"), "java");
        assert_eq!(ext_of("Makefile"), "");
        assert_eq!(ext_of(".gitignore"), "");
        assert_eq!(count_lines(b"a\nb\n"), 2);
        assert_eq!(count_lines(b"a\nb"), 2);
        assert_eq!(count_lines(b""), 0);
    }

    #[test]
    fn manifests_summarized() {
        let c = "[workspace]\nmembers=[]\n[package]\nname = \"kit\"\nversion = \"0.1.0\"\n";
        assert_eq!(manifest_info("Cargo.toml", c), "workspace; kit 0.1.0");
        let p = r#"{"name":"app","version":"1.0.0","main":"index.js","scripts":{"start":"x","test":"y"},"dependencies":{"a":"1"}}"#;
        assert_eq!(
            manifest_info("package.json", p),
            "app 1.0.0, main index.js, scripts start/test, 1 deps"
        );
        let x = "<project><groupId>id.ac</groupId><artifactId>rental</artifactId><version>1.2</version><dependencies><dependency><artifactId>junit</artifactId></dependency></dependencies></project>";
        assert_eq!(manifest_info("pom.xml", x), "id.ac:rental 1.2");
    }

    #[test]
    fn entry_markers() {
        assert!(entry_marker("java", "public static void main(String[] a)"));
        assert!(entry_marker("py", "if __name__ == \"__main__\":"));
        assert!(!entry_marker("py", "def f(): pass"));
        assert!(entry_marker("c", "int main(void) {}"));
    }

    #[test]
    fn readme_skips_badges() {
        let t = "[![ci](x)](y)\n\n# kit\n\nToolkit Rust untuk mahasiswa.\n";
        assert_eq!(
            readme_line(t).as_deref(),
            Some("kit / Toolkit Rust untuk mahasiswa.")
        );
    }
}
