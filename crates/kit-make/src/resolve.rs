//! Penomoran dan penyelesaian rujukan silang serta sitasi (DESIGN.md bagian 5).
//!
//! Mengisi `number`, `label`, dan `bookmark` langsung pada model, lalu melaporkan
//! rujukan atau sitasi yang tidak punya target (R1, R3) dan id ganda (R2).

use crate::bib::Bib;
use crate::model::*;
use crate::profile::{CaptionStyle, HeadingNumbering, Profile};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct Target {
    pub label: String,
    pub number: String,
    pub bookmark: String,
    pub title: String,
    pub numbered: bool,
}

#[derive(Debug, Default)]
pub struct Resolved {
    pub diags: Vec<Diag>,
    /// Kunci sitasi menurut urutan pemakaian pertama.
    pub used: Vec<String>,
    pub targets: HashMap<(RefKind, String), Target>,
    pub stats: Stats,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Stats {
    pub headings: usize,
    pub tables: usize,
    pub figures: usize,
    pub refs: usize,
    pub cites: usize,
}

struct St<'a> {
    prof: &'a Profile,
    h: [u32; 4],
    chapter: Option<String>,
    tab_seq: u32,
    fig_seq: u32,
    tab_ch: u32,
    fig_ch: u32,
    next_bm: u32,
    first_line: HashMap<(RefKind, String), u32>,
    out: Resolved,
}

pub fn resolve(doc: &mut Doc, prof: &Profile, bib: &Bib, has_sources_file: bool) -> Resolved {
    let mut st = St {
        prof,
        h: [0; 4],
        chapter: None,
        tab_seq: 0,
        fig_seq: 0,
        tab_ch: 0,
        fig_ch: 0,
        next_bm: 0,
        first_line: HashMap::new(),
        out: Resolved::default(),
    };
    number(&mut doc.blocks, &mut st);
    check_refs(&doc.blocks, bib, has_sources_file, &mut st);
    let mut r = st.out;
    // Daftar pustaka otomatis di akhir bila ada sitasi dan tidak ada penanda.
    if !r.used.is_empty() && !has_marker(&doc.blocks) {
        let line = doc.blocks.last().map_or(1, |n| n.line + 1);
        doc.blocks.push(Node {
            line,
            block: Block::Heading(Heading {
                level: 1,
                text: vec![Inline::Text("Daftar Pustaka".into())],
                id: None,
                numbered: false,
                number: String::new(),
                bookmark: None,
            }),
        });
        doc.blocks.push(Node {
            line,
            block: Block::Bibliography,
        });
    }
    r.diags.sort_by_key(|d| d.line);
    r
}

fn has_marker(nodes: &[Node]) -> bool {
    nodes.iter().any(|n| matches!(n.block, Block::Bibliography))
}

impl St<'_> {
    fn bookmark(&mut self) -> String {
        self.next_bm += 1;
        format!("_Ref{}", 100_000 + self.next_bm)
    }

    fn register(&mut self, kind: RefKind, id: &str, line: u32, t: Target) {
        let key = (kind, id.to_string());
        if let Some(first) = self.first_line.get(&key) {
            self.out.diags.push(Diag::fatal(
                "R2",
                line,
                format!(
                    "duplicate id {}:{id} (first at line {first})",
                    kind.prefix()
                ),
            ));
            return;
        }
        self.first_line.insert(key.clone(), line);
        self.out.targets.insert(key, t);
    }
}

fn number(nodes: &mut [Node], st: &mut St) {
    for n in nodes.iter_mut() {
        let line = n.line;
        match &mut n.block {
            Block::Heading(h) => {
                st.out.stats.headings += 1;
                let numbered = h.numbered
                    && st.prof.headings.numbering == HeadingNumbering::Decimal
                    && h.level <= st.prof.headings.levels;
                if numbered {
                    let l = usize::from(h.level) - 1;
                    st.h[l] += 1;
                    for d in st.h.iter_mut().skip(l + 1) {
                        *d = 0;
                    }
                    h.number = st.h[..=l]
                        .iter()
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join(".");
                    if h.level == 1 {
                        st.chapter = Some(h.number.clone());
                        st.tab_ch = 0;
                        st.fig_ch = 0;
                    }
                } else {
                    h.number.clear();
                }
                h.numbered = numbered;
                if let Some(id) = h.id.clone() {
                    let bm = st.bookmark();
                    h.bookmark = Some(bm.clone());
                    let title = plain(&h.text);
                    let label = if numbered {
                        format!("{} {}", st.prof.captions.label_section, h.number)
                    } else {
                        title.clone()
                    };
                    st.register(
                        RefKind::Sec,
                        sec_id(&id),
                        line,
                        Target {
                            label,
                            number: h.number.clone(),
                            bookmark: bm,
                            title,
                            numbered,
                        },
                    );
                }
            }
            Block::Table(t) => {
                st.out.stats.tables += 1;
                if let Some(c) = &mut t.caption {
                    caption(c, RefKind::Tab, line, st);
                }
            }
            Block::Figure(f) => {
                st.out.stats.figures += 1;
                if let Some(c) = &mut f.caption {
                    caption(c, RefKind::Fig, line, st);
                }
            }
            Block::List { items, .. } => {
                for it in items {
                    number(it, st);
                }
            }
            Block::Quote(inner) => number(inner, st),
            _ => {}
        }
    }
}

/// `{#sec:intro}` dibaca parser sebagai id "sec:intro"; targetnya disimpan sebagai "intro".
fn sec_id(raw: &str) -> &str {
    raw.strip_prefix("sec:").unwrap_or(raw)
}

fn caption(c: &mut Caption, kind: RefKind, line: u32, st: &mut St) {
    let (seq_global, seq_ch, label) = match kind {
        RefKind::Tab => (
            &mut st.tab_seq,
            &mut st.tab_ch,
            st.prof.captions.label_table.clone(),
        ),
        _ => (
            &mut st.fig_seq,
            &mut st.fig_ch,
            st.prof.captions.label_figure.clone(),
        ),
    };
    *seq_global += 1;
    *seq_ch += 1;
    let per_chapter = st.prof.captions.style == CaptionStyle::PerChapter && st.chapter.is_some();
    if per_chapter {
        c.chapter = st.chapter.clone();
        c.seq = *seq_ch;
        c.number = format!("{}.{}", st.chapter.as_deref().unwrap_or("0"), c.seq);
    } else {
        c.chapter = None;
        c.seq = *seq_global;
        c.number = c.seq.to_string();
    }
    c.label = format!("{label} {}", c.number);
    if let Some(id) = c.id.clone() {
        let bm = st.bookmark();
        c.bookmark = Some(bm.clone());
        let t = Target {
            label: c.label.clone(),
            number: c.number.clone(),
            bookmark: bm,
            title: plain(&c.title),
            numbered: true,
        };
        st.register(kind, &id, line, t);
    }
}

fn check_refs(nodes: &[Node], bib: &Bib, has_file: bool, st: &mut St) {
    let mut seen: HashSet<String> = HashSet::new();
    let mut diags: Vec<Diag> = Vec::new();
    let mut used: Vec<String> = Vec::new();
    let mut refs = 0usize;
    let mut cites = 0usize;
    walk_inlines(nodes, &mut |inl, _line| {
        each_inline(inl, &mut |i| match i {
            Inline::Ref { kind, id, line } => {
                refs += 1;
                if !st.out.targets.contains_key(&(*kind, id.clone())) {
                    diags.push(Diag::fatal(
                        "R1",
                        *line,
                        format!("reference @{}:{id} has no target", kind.prefix()),
                    ));
                }
            }
            Inline::Cite { items, line } => {
                cites += 1;
                for it in items {
                    if bib.get(&it.key).is_some() {
                        if seen.insert(it.key.clone()) {
                            used.push(it.key.clone());
                        }
                    } else {
                        let why = if has_file {
                            format!("no entry in {}", bib.origin)
                        } else {
                            "no sumber.toml found (set `sumber` in front matter or --sumber)"
                                .to_string()
                        };
                        diags.push(Diag::fatal(
                            "R3",
                            *line,
                            format!("citation '{}': {why}", it.key),
                        ));
                    }
                }
            }
            _ => {}
        });
    });
    st.out.diags.extend(diags);
    st.out.used = used;
    st.out.stats.refs = refs;
    st.out.stats.cites = cites;
}

/// Judul bab yang dihitung ulang oleh renderer: daftar (level, nomor, teks polos).
pub fn toc_entries(nodes: &[Node]) -> Vec<(u8, String, String)> {
    let mut v = Vec::new();
    for n in nodes {
        if let Block::Heading(h) = &n.block {
            v.push((h.level, h.number.clone(), plain(&h.text)));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse;

    fn run(src: &str, prof: &Profile) -> (Doc, Resolved) {
        let mut p = parse(src).unwrap();
        let r = resolve(&mut p.doc, prof, &Bib::default(), false);
        (p.doc, r)
    }

    fn captions(doc: &Doc) -> Vec<String> {
        let mut v = Vec::new();
        for n in &doc.blocks {
            match &n.block {
                Block::Table(t) => v.extend(t.caption.iter().map(|c| c.label.clone())),
                Block::Figure(f) => v.extend(f.caption.iter().map(|c| c.label.clone())),
                _ => {}
            }
        }
        v
    }

    const SRC: &str = "# Satu\n\n## Sub\n\n| A |\n|---|\n| 1 |\n\n: Uji {#tab:a}\n\n![Peta](p.png){#fig:peta}\n\n# Dua\n\n| A |\n|---|\n| 1 |\n\n: Lain {#tab:b}\n\nLihat @tab:a, @tab:b, @fig:peta dan @sec:sub.\n";

    #[test]
    fn sequential_numbers_and_sections() {
        let (doc, r) = run(
            SRC.replace("## Sub", "## Sub {#sec:sub}").as_str(),
            &Profile::default(),
        );
        assert!(r.diags.is_empty(), "{:?}", r.diags);
        assert_eq!(captions(&doc), ["Tabel 1", "Gambar 1", "Tabel 2"]);
        let t = &r.targets[&(RefKind::Sec, "sub".to_string())];
        assert_eq!(t.number, "1.1");
        assert_eq!(t.label, "Bagian 1.1");
        assert_eq!(r.stats.refs, 4);
    }

    #[test]
    fn per_chapter_numbers_restart() {
        let mut prof = Profile::default();
        prof.captions.style = CaptionStyle::PerChapter;
        let (doc, r) = run(&SRC.replace("## Sub", "## Sub {#sec:sub}"), &prof);
        assert!(r.diags.is_empty(), "{:?}", r.diags);
        assert_eq!(captions(&doc), ["Tabel 1.1", "Gambar 1.1", "Tabel 2.1"]);
    }

    #[test]
    fn unresolved_ref_and_duplicate_id_are_fatal() {
        let src = "# A\n\n| A |\n|---|\n| 1 |\n\n: x {#tab:a}\n\n| A |\n|---|\n| 1 |\n\n: y {#tab:a}\n\nLihat @tab:zzz.\n";
        let (_, r) = run(src, &Profile::default());
        let rules: Vec<&str> = r.diags.iter().map(|d| d.rule).collect();
        assert_eq!(rules, ["R2", "R1"], "{:?}", r.diags);
        assert!(r.diags.iter().all(|d| d.fatal));
        assert_eq!(r.diags[1].line, 15);
    }

    #[test]
    fn unnumbered_headings_do_not_count() {
        let (doc, _) = run(
            "# Kata Pengantar {.unnumbered}\n\n# Pendahuluan\n\n## Latar\n",
            &Profile::default(),
        );
        let nums: Vec<String> = doc
            .blocks
            .iter()
            .filter_map(|n| match &n.block {
                Block::Heading(h) => Some(h.number.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(nums, ["", "1", "1.1"]);
    }

    #[test]
    fn numbering_none_disables_numbers() {
        let mut prof = Profile::default();
        prof.headings.numbering = HeadingNumbering::None;
        let (doc, _) = run("# A\n\n## B\n", &prof);
        assert!(doc.blocks.iter().all(|n| match &n.block {
            Block::Heading(h) => h.number.is_empty() && !h.numbered,
            _ => true,
        }));
    }

    #[test]
    fn citations_resolve_and_append_bibliography() {
        let bib = Bib::parse(
            "[k1]\npenulis=[\"Ali, B.\"]\ntahun=2020\njudul=\"Satu\"\n[k2]\npenulis=[\"Cici, D.\"]\ntahun=2021\njudul=\"Dua\"\n",
            "sumber.toml",
        )
        .unwrap();
        let mut p = parse("# A\n\nTeks [@k2] dan [@k1; @k2] dan [@nope].\n").unwrap();
        let r = resolve(&mut p.doc, &Profile::default(), &bib, true);
        assert_eq!(r.used, ["k2", "k1"]);
        assert_eq!(r.diags.len(), 1);
        assert_eq!(r.diags[0].rule, "R3");
        let n = p.doc.blocks.len();
        assert!(matches!(p.doc.blocks[n - 1].block, Block::Bibliography));
        assert!(matches!(&p.doc.blocks[n - 2].block, Block::Heading(h) if !h.numbered));
    }

    #[test]
    fn explicit_marker_suppresses_auto_append() {
        let bib = Bib::parse("[k1]\npenulis=[\"Ali, B.\"]\njudul=\"Satu\"\n", "s").unwrap();
        let mut p =
            parse("# A\n\n[@k1]\n\n# Daftar Pustaka {.unnumbered}\n\n<!-- pustaka -->\n").unwrap();
        let before = p.doc.blocks.len();
        resolve(&mut p.doc, &Profile::default(), &bib, true);
        assert_eq!(p.doc.blocks.len(), before);
    }
}
