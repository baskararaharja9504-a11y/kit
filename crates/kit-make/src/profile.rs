//! Profil format (TOML, `schema = 1`): DESIGN.md bagian 6.

use kit_core::error::KitError;
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

/// Profil bawaan yang ikut dikompilasi; nama `umum`.
pub const BUILTIN_NAME: &str = "umum";
pub const BUILTIN_TEXT: &str = include_str!("../../../profiles/umum.toml");

const MAX_PROFILE: u64 = 1 << 20;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    pub schema: u32,
    pub page: Page,
    pub font: Font,
    pub para: Para,
    pub headings: Headings,
    pub captions: Captions,
    pub table: Table,
    pub sections: Sections,
    pub cover: Cover,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            schema: 1,
            page: Page::default(),
            font: Font::default(),
            para: Para::default(),
            headings: Headings::default(),
            captions: Captions::default(),
            table: Table::default(),
            sections: Sections::default(),
            cover: Cover::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub enum PageSize {
    A4,
    A5,
    Letter,
    Legal,
}

impl PageSize {
    /// (lebar, tinggi) dalam twip.
    pub fn twips(self) -> (u32, u32) {
        match self {
            PageSize::A4 => (11906, 16838),
            PageSize::A5 => (8391, 11906),
            PageSize::Letter => (12240, 15840),
            PageSize::Legal => (12240, 20160),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Margins {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Default for Margins {
    fn default() -> Self {
        Self {
            left: 4.0,
            top: 3.0,
            right: 3.0,
            bottom: 3.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Page {
    pub size: PageSize,
    pub margin_cm: Margins,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            size: PageSize::A4,
            margin_cm: Margins::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Font {
    pub body: String,
    pub size: f64,
    pub mono: String,
    pub mono_size: Option<f64>,
}

impl Default for Font {
    fn default() -> Self {
        Self {
            body: "Times New Roman".into(),
            size: 12.0,
            mono: "Courier New".into(),
            mono_size: None,
        }
    }
}

impl Font {
    pub fn mono_pt(&self) -> f64 {
        self.mono_size.unwrap_or((self.size - 1.0).max(8.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Align {
    Justify,
    Left,
    Center,
    Right,
}

impl Align {
    pub fn val(self) -> &'static str {
        match self {
            Align::Justify => "both",
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Para {
    pub spacing: f64,
    pub align: Align,
    pub first_line_cm: f64,
    pub space_after_pt: f64,
}

impl Default for Para {
    fn default() -> Self {
        Self {
            spacing: 1.5,
            align: Align::Justify,
            first_line_cm: 1.25,
            space_after_pt: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HeadingNumbering {
    Decimal,
    None,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Headings {
    pub levels: u8,
    pub numbering: HeadingNumbering,
    pub sizes: Option<Vec<f64>>,
    pub h1_caps: bool,
}

impl Default for Headings {
    fn default() -> Self {
        Self {
            levels: 3,
            numbering: HeadingNumbering::Decimal,
            sizes: None,
            h1_caps: false,
        }
    }
}

impl Headings {
    /// Ukuran huruf judul tingkat 1..=4 dalam pt.
    pub fn size_pt(&self, level: u8, body: f64) -> f64 {
        let i = usize::from(level.clamp(1, 4)) - 1;
        if let Some(v) = self.sizes.as_ref().and_then(|s| s.get(i)) {
            return *v;
        }
        if i == 0 {
            body + 2.0
        } else {
            body
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CaptionStyle {
    Sequential,
    PerChapter,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CaptionPos {
    Above,
    Below,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Captions {
    pub style: CaptionStyle,
    pub label_table: String,
    pub label_figure: String,
    pub label_section: String,
    pub table_caption: CaptionPos,
    pub sep: String,
}

impl Default for Captions {
    fn default() -> Self {
        Self {
            style: CaptionStyle::Sequential,
            label_table: "Tabel".into(),
            label_figure: "Gambar".into(),
            label_section: "Bagian".into(),
            table_caption: CaptionPos::Above,
            sep: ".".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Borders {
    All,
    Horizontal,
    None,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Table {
    pub header_fill: String,
    pub font_size: f64,
    pub borders: Borders,
}

impl Default for Table {
    fn default() -> Self {
        Self {
            header_fill: "D9D9D9".into(),
            font_size: 10.0,
            borders: Borders::All,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NumFmt {
    Roman,
    Arabic,
}

impl NumFmt {
    pub fn val(self) -> &'static str {
        match self {
            NumFmt::Roman => "lowerRoman",
            NumFmt::Arabic => "decimal",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sections {
    pub cover: bool,
    pub front: NumFmt,
    pub body: NumFmt,
    pub toc: bool,
    pub toc_title: String,
}

impl Default for Sections {
    fn default() -> Self {
        Self {
            cover: true,
            front: NumFmt::Roman,
            body: NumFmt::Arabic,
            toc: true,
            toc_title: "Daftar Isi".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CoverLayout {
    Centered,
    AlignedColon,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cover {
    pub layout: CoverLayout,
    pub byline: String,
    pub logo: Option<String>,
    pub logo_width_cm: f64,
}

impl Default for Cover {
    fn default() -> Self {
        Self {
            layout: CoverLayout::Centered,
            byline: "Disusun oleh:".into(),
            logo: None,
            logo_width_cm: 3.0,
        }
    }
}

/// Profil beserta asalnya (untuk menyelesaikan jalur relatif seperti logo).
#[derive(Debug, Clone)]
pub struct Loaded {
    pub profile: Profile,
    pub name: String,
    /// Folder tempat jalur relatif di profil diselesaikan.
    pub base: PathBuf,
}

impl Profile {
    pub fn parse(text: &str, origin: &str) -> Result<Profile, KitError> {
        let p: Profile = toml::from_str(text).map_err(|e| {
            let line = e
                .span()
                .map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1);
            let at = line.map(|l| format!(":{l}")).unwrap_or_default();
            KitError::input(format!("profile {origin}{at}: {}", e.message()))
        })?;
        p.validate(origin)?;
        Ok(p)
    }

    fn validate(&self, origin: &str) -> Result<(), KitError> {
        let bad = |m: String| KitError::input(format!("profile {origin}: {m}"));
        if self.schema != 1 {
            return Err(bad(format!(
                "unsupported schema {} (this kit reads schema 1)",
                self.schema
            )));
        }
        if self.font.body.trim().is_empty() || self.font.mono.trim().is_empty() {
            return Err(bad("font names must not be empty".into()));
        }
        if !(6.0..=72.0).contains(&self.font.size) {
            return Err(bad("font.size must be 6..72 pt".into()));
        }
        if let Some(m) = self.font.mono_size {
            if !(4.0..=72.0).contains(&m) {
                return Err(bad("font.mono_size must be 4..72 pt".into()));
            }
        }
        if !(0.5..=3.0).contains(&self.para.spacing) {
            return Err(bad("para.spacing must be 0.5..3".into()));
        }
        if !(0.0..=10.0).contains(&self.para.first_line_cm) {
            return Err(bad("para.first_line_cm must be 0..10".into()));
        }
        if !(0.0..=100.0).contains(&self.para.space_after_pt) {
            return Err(bad("para.space_after_pt must be 0..100".into()));
        }
        if !(1..=4).contains(&self.headings.levels) {
            return Err(bad("headings.levels must be 1..4".into()));
        }
        if let Some(s) = &self.headings.sizes {
            if s.is_empty() || s.len() > 4 || s.iter().any(|v| !(6.0..=72.0).contains(v)) {
                return Err(bad("headings.sizes needs 1..4 values of 6..72 pt".into()));
            }
        }
        let m = self.page.margin_cm;
        for (name, v) in [
            ("left", m.left),
            ("top", m.top),
            ("right", m.right),
            ("bottom", m.bottom),
        ] {
            if !(0.0..=10.0).contains(&v) {
                return Err(bad(format!("page.margin_cm.{name} must be 0..10")));
            }
        }
        let (w, h) = self.page.size.twips();
        if cm_to_twips(m.left + m.right) + 1440 >= w || cm_to_twips(m.top + m.bottom) + 1440 >= h {
            return Err(bad("margins leave less than 2.5 cm of text area".into()));
        }
        if !(4.0..=72.0).contains(&self.table.font_size) {
            return Err(bad("table.font_size must be 4..72 pt".into()));
        }
        let fill = &self.table.header_fill;
        if !(fill.len() == 6 && fill.chars().all(|c| c.is_ascii_hexdigit())) && fill != "auto" {
            return Err(bad(
                "table.header_fill must be 6 hex digits or \"auto\"".into()
            ));
        }
        if !(0.5..=30.0).contains(&self.cover.logo_width_cm) {
            return Err(bad("cover.logo_width_cm must be 0.5..30".into()));
        }
        Ok(())
    }

    /// Lebar area teks dalam twip.
    pub fn text_width_twips(&self) -> u32 {
        let (w, _) = self.page.size.twips();
        let m = self.page.margin_cm;
        w.saturating_sub(cm_to_twips(m.left + m.right))
    }
}

pub fn cm_to_twips(cm: f64) -> u32 {
    (cm * 566.929_133_86).round().max(0.0) as u32
}

pub fn pt_to_half(pt: f64) -> u32 {
    (pt * 2.0).round().max(1.0) as u32
}

/// Muat profil: nama bawaan (`umum`) atau jalur berkas. `rel_to` menyelesaikan jalur relatif
/// dari front-matter; `--profile` di CLI memakai folder kerja.
pub fn load(spec: &str, rel_to: &Path) -> Result<Loaded, KitError> {
    if spec == BUILTIN_NAME {
        return Ok(Loaded {
            profile: Profile::parse(BUILTIN_TEXT, BUILTIN_NAME)?,
            name: BUILTIN_NAME.into(),
            base: rel_to.to_path_buf(),
        });
    }
    let path = {
        let p = Path::new(spec);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            rel_to.join(p)
        }
    };
    let meta = fs::metadata(&path)
        .map_err(|_| KitError::input(format!("profile not found: {}", path.display())))?;
    if !meta.is_file() || meta.len() > MAX_PROFILE {
        return Err(KitError::input(format!(
            "profile is not a regular file under 1 MB: {}",
            path.display()
        )));
    }
    let text = fs::read_to_string(&path)
        .map_err(|e| KitError::input(format!("cannot read profile {}: {e}", path.display())))?;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| spec.to_string());
    Ok(Loaded {
        profile: Profile::parse(&text, &path.display().to_string())?,
        name,
        base: path.parent().map(Path::to_path_buf).unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_profile_equals_defaults() {
        let p = Profile::parse(BUILTIN_TEXT, "umum").unwrap();
        assert_eq!(p, Profile::default());
    }

    #[test]
    fn unknown_key_is_rejected_with_line() {
        let e = Profile::parse("schema = 1\n[font]\nbodi = \"x\"\n", "t.toml").unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("t.toml:3"), "{}", e.msg);
        assert!(e.msg.contains("bodi"), "{}", e.msg);
    }

    #[test]
    fn schema_other_than_one_is_rejected() {
        let e = Profile::parse("schema = 2\n", "t.toml").unwrap_err();
        assert!(e.msg.contains("schema 2"), "{}", e.msg);
    }

    #[test]
    fn bad_enum_and_ranges() {
        assert!(Profile::parse("[para]\nalign = \"middle\"\n", "t").is_err());
        assert!(Profile::parse("[font]\nsize = 3.0\n", "t").is_err());
        assert!(Profile::parse(
            "[page.margin_cm]\nleft = 12.0\ntop = 1.0\nright = 1.0\nbottom = 1.0\n",
            "t"
        )
        .is_err());
        assert!(Profile::parse("[table]\nheader_fill = \"zz\"\n", "t").is_err());
    }

    #[test]
    fn partial_profile_fills_defaults() {
        let p = Profile::parse("[font]\nsize = 11.0\n", "t").unwrap();
        assert_eq!(p.font.size, 11.0);
        assert_eq!(p.font.body, "Times New Roman");
        assert_eq!(p.page, Page::default());
    }

    #[test]
    fn unit_helpers() {
        assert_eq!(cm_to_twips(2.54), 1440);
        assert_eq!(pt_to_half(12.0), 24);
        assert_eq!(Headings::default().size_pt(1, 12.0), 14.0);
        assert_eq!(Headings::default().size_pt(3, 12.0), 12.0);
        assert_eq!(Font::default().mono_pt(), 11.0);
    }
}
