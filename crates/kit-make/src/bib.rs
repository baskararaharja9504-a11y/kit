//! Daftar pustaka dari `sumber.toml` dengan gaya APA konvensi Indonesia:
//! "t.t." tanpa tahun, "dkk." untuk tiga penulis atau lebih, "dan" menggantikan "&".

use crate::model::{CiteItem, Inline};
use kit_core::error::KitError;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

const MAX_SUMBER: u64 = 4 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Buku,
    Jurnal,
    Web,
    Laporan,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub key: String,
    pub kind: Kind,
    pub authors: Vec<String>,
    pub year: String,
    /// Huruf pembeda (a, b, ...) bila penulis pertama dan tahun sama.
    pub suffix: String,
    pub title: String,
    pub publisher: String,
    pub journal: String,
    pub volume: String,
    pub issue: String,
    pub pages: String,
    pub doi: String,
    pub url: String,
    pub site: String,
    pub edition: String,
}

#[derive(Debug, Clone, Default)]
pub struct Bib {
    entries: Vec<Entry>,
    index: HashMap<String, usize>,
    pub origin: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Scalar {
    Int(i64),
    Text(String),
}

impl Scalar {
    fn text(self) -> String {
        match self {
            Scalar::Int(i) => i.to_string(),
            Scalar::Text(s) => s,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Raw {
    tipe: Option<String>,
    penulis: Vec<String>,
    tahun: Option<Scalar>,
    judul: String,
    penerbit: String,
    jurnal: String,
    volume: Option<Scalar>,
    nomor: Option<Scalar>,
    halaman: String,
    doi: String,
    url: String,
    situs: String,
    edisi: Option<Scalar>,
}

impl Bib {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.key.as_str())
    }

    pub fn get(&self, key: &str) -> Option<&Entry> {
        self.index.get(key).map(|&i| &self.entries[i])
    }

    pub fn load(path: &Path) -> Result<Bib, KitError> {
        let meta = fs::metadata(path)
            .map_err(|_| KitError::input(format!("sources file not found: {}", path.display())))?;
        if !meta.is_file() || meta.len() > MAX_SUMBER {
            return Err(KitError::input(format!(
                "sources file is not a regular file under 4 MB: {}",
                path.display()
            )));
        }
        let text = fs::read_to_string(path)
            .map_err(|e| KitError::input(format!("cannot read {}: {e}", path.display())))?;
        Bib::parse(&text, &path.display().to_string())
    }

    pub fn parse(text: &str, origin: &str) -> Result<Bib, KitError> {
        let bad = |m: String| KitError::input(format!("sources {origin}: {m}"));
        let table: toml::Table = toml::from_str(text).map_err(|e| {
            let line = e
                .span()
                .map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1);
            let at = line.map(|l| format!(":{l}")).unwrap_or_default();
            KitError::input(format!("sources {origin}{at}: {}", e.message()))
        })?;
        let mut entries: Vec<Entry> = Vec::new();
        for (key, val) in table {
            if key == "schema" {
                if val.as_integer() != Some(1) {
                    return Err(bad("unsupported schema (this kit reads schema 1)".into()));
                }
                continue;
            }
            let ok_key = key
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '.' | '-'));
            if !ok_key {
                return Err(bad(format!(
                    "bad entry key '{key}' (use letters, digits, _ : . -)"
                )));
            }
            let toml::Value::Table(t) = val else {
                return Err(bad(format!("'{key}' must be a table")));
            };
            let raw: Raw = toml::Value::Table(t)
                .try_into()
                .map_err(|e: toml::de::Error| bad(format!("entry '{key}': {}", e.message())))?;
            let kind = match raw.tipe.as_deref().unwrap_or("buku") {
                "buku" => Kind::Buku,
                "jurnal" => Kind::Jurnal,
                "web" => Kind::Web,
                "laporan" => Kind::Laporan,
                other => {
                    return Err(bad(format!(
                        "entry '{key}': unknown tipe '{other}' (buku, jurnal, web, laporan)"
                    )))
                }
            };
            if raw.judul.trim().is_empty() {
                return Err(bad(format!("entry '{key}': judul is required")));
            }
            if raw.penulis.is_empty() || raw.penulis.iter().any(|a| a.trim().is_empty()) {
                return Err(bad(format!("entry '{key}': penulis is required")));
            }
            if kind == Kind::Jurnal && raw.jurnal.trim().is_empty() {
                return Err(bad(format!(
                    "entry '{key}': jurnal is required for tipe jurnal"
                )));
            }
            entries.push(Entry {
                key,
                kind,
                authors: raw.penulis.iter().map(|a| a.trim().to_string()).collect(),
                year: raw
                    .tahun
                    .map(Scalar::text)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "t.t.".into()),
                suffix: String::new(),
                title: raw.judul.trim().to_string(),
                publisher: raw.penerbit.trim().to_string(),
                journal: raw.jurnal.trim().to_string(),
                volume: raw.volume.map(Scalar::text).unwrap_or_default(),
                issue: raw.nomor.map(Scalar::text).unwrap_or_default(),
                pages: raw.halaman.trim().to_string(),
                doi: raw.doi.trim().to_string(),
                url: raw.url.trim().to_string(),
                site: raw.situs.trim().to_string(),
                edition: raw.edisi.map(Scalar::text).unwrap_or_default(),
            });
        }
        assign_suffixes(&mut entries);
        let index = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.key.clone(), i))
            .collect();
        Ok(Bib {
            entries,
            index,
            origin: origin.to_string(),
        })
    }

    /// Teks sitasi dalam teks: "(Handayani dan Sarwono, 2021, hal. 4; Yuliana dkk., 2026)".
    pub fn cite(&self, items: &[CiteItem]) -> String {
        let parts: Vec<String> = items
            .iter()
            .map(|it| match self.get(&it.key) {
                Some(e) => {
                    let mut s = format!("{}, {}{}", e.author_text(), e.year, e.suffix);
                    if let Some(l) = &it.loc {
                        s.push_str(", ");
                        s.push_str(l);
                    }
                    s
                }
                None => format!("{}?", it.key),
            })
            .collect();
        format!("({})", parts.join("; "))
    }

    /// Daftar pustaka terurut untuk kunci yang dipakai, satu entri per baris inline.
    pub fn reference_list(&self, used: &[String]) -> Vec<Vec<Inline>> {
        let mut es: Vec<&Entry> = used.iter().filter_map(|k| self.get(k)).collect();
        es.sort_by_key(|e| e.sort_key());
        es.dedup_by(|a, b| a.key == b.key);
        es.into_iter().map(Entry::reference).collect()
    }
}

fn assign_suffixes(entries: &mut [Entry]) {
    let mut groups: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (i, e) in entries.iter().enumerate() {
        groups
            .entry((e.first_surname().to_lowercase(), e.year.clone()))
            .or_default()
            .push(i);
    }
    for (_, mut idx) in groups {
        if idx.len() < 2 {
            continue;
        }
        idx.sort_by_key(|&i| entries[i].title.to_lowercase());
        for (n, &i) in idx.iter().enumerate() {
            if let Some(c) = char::from_u32(u32::from(b'a') + u32::try_from(n).unwrap_or(0)) {
                entries[i].suffix = c.to_string();
            }
        }
    }
}

fn surname(a: &str) -> &str {
    a.split(',').next().unwrap_or(a).trim()
}

impl Entry {
    fn first_surname(&self) -> &str {
        surname(&self.authors[0])
    }

    fn sort_key(&self) -> (String, String, String) {
        (
            self.authors
                .iter()
                .map(|a| a.to_lowercase())
                .collect::<Vec<_>>()
                .join(" "),
            format!("{}{}", self.year, self.suffix),
            self.title.to_lowercase(),
        )
    }

    fn author_text(&self) -> String {
        match self.authors.len() {
            1 => surname(&self.authors[0]).to_string(),
            2 => format!(
                "{} dan {}",
                surname(&self.authors[0]),
                surname(&self.authors[1])
            ),
            _ => format!("{} dkk.", surname(&self.authors[0])),
        }
    }

    fn authors_ref(&self) -> String {
        let a = &self.authors;
        match a.len() {
            1 => a[0].clone(),
            2 => format!("{}, dan {}", a[0], a[1]),
            n => format!("{}, dan {}", a[..n - 1].join(", "), a[n - 1]),
        }
    }

    fn reference(&self) -> Vec<Inline> {
        let mut out: Vec<Inline> = Vec::new();
        let authors = self.authors_ref();
        let dot = if authors.ends_with('.') { "" } else { "." };
        out.push(Inline::Text(format!(
            "{authors}{dot} ({}{}). ",
            self.year, self.suffix
        )));
        match self.kind {
            Kind::Jurnal => {
                out.push(Inline::Text(format!("{} ", end_dot(&self.title))));
                let mut ital = self.journal.clone();
                if !self.volume.is_empty() {
                    ital.push_str(", ");
                    ital.push_str(&self.volume);
                }
                out.push(Inline::Italic(vec![Inline::Text(ital)]));
                let mut rest = String::new();
                if !self.issue.is_empty() {
                    rest.push_str(&format!("({})", self.issue));
                }
                if !self.pages.is_empty() {
                    rest.push_str(&format!(", {}", self.pages));
                }
                rest.push('.');
                out.push(Inline::Text(rest));
            }
            Kind::Web => {
                out.push(Inline::Italic(vec![Inline::Text(end_dot(&self.title))]));
                if !self.site.is_empty() {
                    out.push(Inline::Text(format!(" {}", end_dot(&self.site))));
                }
            }
            Kind::Buku | Kind::Laporan => {
                let mut t = self.title.clone();
                let tail = if self.edition.is_empty() {
                    String::new()
                } else {
                    format!(" (edisi ke-{})", self.edition)
                };
                let ends = t.ends_with(['.', '?', '!']);
                if !tail.is_empty() {
                    out.push(Inline::Italic(vec![Inline::Text(std::mem::take(&mut t))]));
                    out.push(Inline::Text(format!("{tail}. ")));
                } else {
                    out.push(Inline::Italic(vec![Inline::Text(t)]));
                    out.push(Inline::Text(if ends { " ".into() } else { ". ".into() }));
                }
                if !self.publisher.is_empty() {
                    out.push(Inline::Text(end_dot(&self.publisher)));
                }
            }
        }
        let link = if !self.doi.is_empty() {
            if self.doi.starts_with("http") {
                self.doi.clone()
            } else {
                format!("https://doi.org/{}", self.doi)
            }
        } else {
            self.url.clone()
        };
        if !link.is_empty() {
            out.push(Inline::Text(" ".into()));
            out.push(Inline::Link {
                url: link.clone(),
                text: vec![Inline::Text(link)],
            });
        }
        // Rapikan spasi ganda atau spasi di ujung.
        if let Some(Inline::Text(t)) = out.last_mut() {
            *t = t.trim_end().to_string();
        }
        out
    }
}

fn end_dot(s: &str) -> String {
    if s.ends_with(['.', '?', '!']) {
        s.to_string()
    } else {
        format!("{s}.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::plain;

    const SRC: &str = r#"
schema = 1
[handayani2021]
tipe = "buku"
penulis = ["Handayani, S.", "Sarwono, J."]
tahun = 2021
judul = "Manajemen Strategis"
penerbit = "Penerbit Contoh"
edisi = 2

[yuliana2026]
tipe = "jurnal"
penulis = ["Yuliana, R.", "Pratama, D.", "Lestari, A."]
tahun = 2026
judul = "Analisis strategi bersaing"
jurnal = "Jurnal Contoh"
volume = 4
nomor = 1
halaman = "10-22"
doi = "10.1234/abc"

[kemenkes]
penulis = ["Kementerian Contoh"]
judul = "Laporan tahunan"
penerbit = "Kementerian Contoh"

[web1]
tipe = "web"
penulis = ["Contoh, B."]
tahun = 2024
judul = "Panduan"
situs = "Situs Contoh"
url = "https://contoh.id/panduan"
"#;

    #[test]
    fn in_text_citations_follow_indonesian_apa() {
        let b = Bib::parse(SRC, "t").unwrap();
        let c = |k: &str, l: Option<&str>| CiteItem {
            key: k.into(),
            loc: l.map(Into::into),
        };
        assert_eq!(
            b.cite(&[c("handayani2021", None)]),
            "(Handayani dan Sarwono, 2021)"
        );
        assert_eq!(
            b.cite(&[c("yuliana2026", Some("hal. 4"))]),
            "(Yuliana dkk., 2026, hal. 4)"
        );
        assert_eq!(b.cite(&[c("kemenkes", None)]), "(Kementerian Contoh, t.t.)");
        assert_eq!(
            b.cite(&[c("handayani2021", None), c("web1", None)]),
            "(Handayani dan Sarwono, 2021; Contoh, 2024)"
        );
        assert_eq!(b.cite(&[c("hilang", None)]), "(hilang?)");
    }

    #[test]
    fn reference_entries_by_type() {
        let b = Bib::parse(SRC, "t").unwrap();
        let used: Vec<String> = ["yuliana2026", "handayani2021", "kemenkes", "web1"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let list: Vec<String> = b.reference_list(&used).iter().map(|e| plain(e)).collect();
        assert_eq!(
            list[0],
            "Contoh, B. (2024). Panduan. Situs Contoh. https://contoh.id/panduan"
        );
        assert_eq!(
            list[1],
            "Handayani, S., dan Sarwono, J. (2021). Manajemen Strategis (edisi ke-2). Penerbit Contoh."
        );
        assert_eq!(
            list[2],
            "Kementerian Contoh. (t.t.). Laporan tahunan. Kementerian Contoh."
        );
        assert_eq!(
            list[3],
            "Yuliana, R., Pratama, D., dan Lestari, A. (2026). Analisis strategi bersaing. Jurnal Contoh, 4(1), 10-22. https://doi.org/10.1234/abc"
        );
    }

    #[test]
    fn same_author_and_year_get_suffixes() {
        let src = "[a]\npenulis=[\"Budi, A.\"]\ntahun=2020\njudul=\"Zeta\"\n[b]\npenulis=[\"Budi, A.\"]\ntahun=2020\njudul=\"Alfa\"\n";
        let b = Bib::parse(src, "t").unwrap();
        assert_eq!(b.get("b").unwrap().suffix, "a");
        assert_eq!(b.get("a").unwrap().suffix, "b");
        let c = CiteItem {
            key: "a".into(),
            loc: None,
        };
        assert_eq!(b.cite(&[c]), "(Budi, 2020b)");
    }

    #[test]
    fn invalid_entries_are_input_errors() {
        for src in [
            "[x]\npenulis=[\"A\"]\n",
            "[x]\njudul=\"T\"\n",
            "[x]\npenulis=[\"A\"]\njudul=\"T\"\ntipe=\"film\"\n",
            "[x]\npenulis=[\"A\"]\njudul=\"T\"\ntipe=\"jurnal\"\n",
            "[x]\npenulis=[\"A\"]\njudul=\"T\"\nsalah=1\n",
            "schema = 3\n",
            "judul = \"x\"\n",
        ] {
            let e = Bib::parse(src, "s.toml").unwrap_err();
            assert_eq!(e.code, 2, "{src}");
            assert!(e.msg.starts_with("sources s.toml"), "{}", e.msg);
        }
    }
}
