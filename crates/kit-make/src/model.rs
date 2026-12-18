//! Model dokumen perantara: hasil parse Markdown, sebelum ditulis ke docx.

use crate::profile::Align;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RefKind {
    Tab,
    Fig,
    Sec,
}

impl RefKind {
    pub fn prefix(self) -> &'static str {
        match self {
            RefKind::Tab => "tab",
            RefKind::Fig => "fig",
            RefKind::Sec => "sec",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CiteItem {
    pub key: String,
    /// Penunjuk lokasi, mis. `hal. 4`.
    pub loc: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(String),
    Bold(Vec<Inline>),
    Italic(Vec<Inline>),
    Strike(Vec<Inline>),
    Code(String),
    Link {
        url: String,
        text: Vec<Inline>,
    },
    Ref {
        kind: RefKind,
        id: String,
        line: u32,
    },
    Cite {
        items: Vec<CiteItem>,
        line: u32,
    },
    Break,
    /// Hanya sementara selama parse; gambar mandiri menjadi `Block::Figure`.
    Image {
        url: String,
        alt: Vec<Inline>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Caption {
    pub title: Vec<Inline>,
    pub id: Option<String>,
    pub line: u32,
    /// "Tabel 3" atau "Tabel 2.3" (diisi saat resolve).
    pub label: String,
    /// Bagian angka saja: "3" atau "2.3".
    pub number: String,
    /// Nomor urut dalam bab, untuk field SEQ gaya per-bab.
    pub seq: u32,
    /// Nomor bab untuk gaya per-bab.
    pub chapter: Option<String>,
    pub bookmark: Option<String>,
}

impl Caption {
    pub fn new(title: Vec<Inline>, id: Option<String>, line: u32) -> Self {
        Self {
            title,
            id,
            line,
            label: String::new(),
            number: String::new(),
            seq: 0,
            chapter: None,
            bookmark: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Heading {
    pub level: u8,
    pub text: Vec<Inline>,
    pub id: Option<String>,
    pub numbered: bool,
    /// "2.1" bila bernomor (diisi saat resolve).
    pub number: String,
    pub bookmark: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub aligns: Vec<Option<Align>>,
    pub head: Vec<Vec<Inline>>,
    pub rows: Vec<Vec<Vec<Inline>>>,
    pub caption: Option<Caption>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    pub path: String,
    pub alt: String,
    pub caption: Option<Caption>,
    pub id: Option<String>,
    pub width_pct: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading(Heading),
    Para(Vec<Inline>),
    List {
        ordered: bool,
        start: u64,
        items: Vec<Vec<Node>>,
    },
    Code {
        lang: String,
        text: String,
    },
    Quote(Vec<Node>),
    Table(Table),
    Figure(Figure),
    PageBreak,
    Rule,
    /// Penanda `<!-- pustaka -->`: daftar pustaka ditaruh di sini.
    Bibliography,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub line: u32,
    pub block: Block,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Front {
    pub title: String,
    pub author: String,
    pub course: String,
    pub date: String,
    pub profile: Option<String>,
    pub sumber: Option<String>,
    pub cover: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Doc {
    pub front: Front,
    pub blocks: Vec<Node>,
    /// Banyak baris front-matter (supaya nomor baris diagnosis sesuai berkas asli).
    pub body_start_line: u32,
}

/// Temuan saat parse atau resolve. Yang `fatal` menghentikan `make`.
#[derive(Debug, Clone, PartialEq)]
pub struct Diag {
    pub rule: &'static str,
    pub line: u32,
    pub msg: String,
    pub fatal: bool,
}

impl Diag {
    pub fn fatal(rule: &'static str, line: u32, msg: impl Into<String>) -> Self {
        Self {
            rule,
            line,
            msg: msg.into(),
            fatal: true,
        }
    }

    pub fn soft(rule: &'static str, line: u32, msg: impl Into<String>) -> Self {
        Self {
            rule,
            line,
            msg: msg.into(),
            fatal: false,
        }
    }
}

/// Teks polos dari inline (tanpa format), untuk daftar isi dan penelusuran.
pub fn plain(inl: &[Inline]) -> String {
    let mut s = String::new();
    push_plain(inl, &mut s);
    s
}

fn push_plain(inl: &[Inline], s: &mut String) {
    for i in inl {
        match i {
            Inline::Text(t) | Inline::Code(t) => s.push_str(t),
            Inline::Bold(v) | Inline::Italic(v) | Inline::Strike(v) => push_plain(v, s),
            Inline::Link { text, .. } => push_plain(text, s),
            Inline::Ref { kind, id, .. } => {
                s.push('@');
                s.push_str(kind.prefix());
                s.push(':');
                s.push_str(id);
            }
            Inline::Cite { items, .. } => {
                s.push_str("[@");
                s.push_str(
                    &items
                        .iter()
                        .map(|c| c.key.as_str())
                        .collect::<Vec<_>>()
                        .join("; @"),
                );
                s.push(']');
            }
            Inline::Break => s.push(' '),
            Inline::Image { alt, .. } => push_plain(alt, s),
        }
    }
}

/// Kunjungi setiap deretan inline di dalam `nodes` (paragraf, judul, sel, keterangan, daftar).
pub fn walk_inlines(nodes: &[Node], f: &mut dyn FnMut(&[Inline], u32)) {
    for n in nodes {
        match &n.block {
            Block::Heading(h) => f(&h.text, n.line),
            Block::Para(v) => f(v, n.line),
            Block::List { items, .. } => {
                for it in items {
                    walk_inlines(it, f);
                }
            }
            Block::Quote(inner) => walk_inlines(inner, f),
            Block::Table(t) => {
                for c in &t.head {
                    f(c, n.line);
                }
                for r in &t.rows {
                    for c in r {
                        f(c, n.line);
                    }
                }
                if let Some(c) = &t.caption {
                    f(&c.title, c.line);
                }
            }
            Block::Figure(fig) => {
                if let Some(c) = &fig.caption {
                    f(&c.title, c.line);
                }
            }
            Block::Code { .. } | Block::PageBreak | Block::Rule | Block::Bibliography => {}
        }
    }
}

/// Kunjungi setiap inline (rekursif ke dalam format dan tautan).
pub fn each_inline(inl: &[Inline], f: &mut dyn FnMut(&Inline)) {
    for i in inl {
        f(i);
        match i {
            Inline::Bold(v) | Inline::Italic(v) | Inline::Strike(v) => each_inline(v, f),
            Inline::Link { text, .. } => each_inline(text, f),
            Inline::Image { alt, .. } => each_inline(alt, f),
            _ => {}
        }
    }
}
