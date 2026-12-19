//! kit-nb: notebook Jupyter/Colab (.ipynb) -> PDF bergaya hasil "print" Colab.
//!
//! Alur: ipynb -> satu halaman HTML (kartu sel, kode monokrom, header/footer lewat CSS)
//! -> Chrome/Chromium/Edge yang terpasang, dipanggil lewat command line. Baris kode panjang
//! di-wrap, jadi tidak ada yang terpotong seperti pada print langsung dari Colab.

mod chrome;
mod html;

pub use chrome::{count_pages, find_chrome};
pub use html::{build_html, HtmlOpts, Stats};

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Galat dengan kelas yang sama seperti kontrak exit code `kit` (1 salah pakai, 2 input, 3 internal).
#[derive(Debug)]
pub enum NbError {
    Usage(String),
    Input(String),
    Internal(String),
}

#[derive(Debug, Clone)]
pub struct Opts {
    /// Berkas keluaran; `.html` = hanya HTML, selain itu PDF. Bawaan: `<nama>.pdf` di folder kerja.
    pub out: Option<PathBuf>,
    /// Judul di header. Bawaan: `<nama>.ipynb - Colab`.
    pub title: Option<String>,
    /// Teks footer kiri (mis. URL Colab). Bawaan: kosong.
    pub url: String,
    /// Teks header kiri (mis. tanggal cetak), atau `now` untuk waktu sekarang. Bawaan: kosong.
    pub stamp: String,
    /// Selisih zona waktu untuk `--stamp now`, dalam jam.
    pub tz_hours: i32,
    pub chrome: Option<PathBuf>,
    pub force: bool,
    pub timeout_secs: u64,
}

impl Default for Opts {
    fn default() -> Self {
        Self {
            out: None,
            title: None,
            url: String::new(),
            stamp: String::new(),
            tz_hours: 0,
            chrome: None,
            force: false,
            timeout_secs: 180,
        }
    }
}

pub struct Report {
    pub lines: Vec<String>,
    pub json: Value,
}

/// "12/19/26, 11:47 AM" (gaya cetak Chrome en-US) dari detik Unix dan selisih zona jam.
pub fn format_stamp(unix_secs: i64, tz_hours: i32) -> String {
    let t = unix_secs + i64::from(tz_hours) * 3600;
    let days = t.div_euclid(86_400);
    let sod = t.rem_euclid(86_400);
    // civil_from_days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let (h, mi) = (sod / 3600, (sod % 3600) / 60);
    let ap = if h < 12 { "AM" } else { "PM" };
    let h12 = if h % 12 == 0 { 12 } else { h % 12 };
    format!("{m}/{d}/{:02}, {h12}:{mi:02} {ap}", y.rem_euclid(100))
}

fn stem_of(p: &Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "notebook".into())
}

fn parse_notebook(src: &Path) -> Result<Value, NbError> {
    let raw = fs::read_to_string(src)
        .map_err(|e| NbError::Input(format!("cannot read {}: {e}", src.display())))?;
    let nb: Value = serde_json::from_str(&raw)
        .map_err(|e| NbError::Input(format!("{} is not valid JSON: {e}", src.display())))?;
    if !nb["cells"].is_array() {
        return Err(NbError::Input(format!(
            "{} is not a notebook (no cells array)",
            src.display()
        )));
    }
    Ok(nb)
}

pub fn convert(src: &Path, o: &Opts) -> Result<Report, NbError> {
    let stem = stem_of(src);
    let out = o
        .out
        .clone()
        .unwrap_or_else(|| PathBuf::from(format!("{stem}.pdf")));
    let html_only = out
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("html"));
    if out.exists() && !o.force {
        return Err(NbError::Usage(format!(
            "{} exists (use --force to overwrite)",
            out.display()
        )));
    }
    let nb = parse_notebook(src)?;
    let title = o
        .title
        .clone()
        .unwrap_or_else(|| format!("{stem}.ipynb - Colab"));
    let stamp = if o.stamp == "now" {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        format_stamp(secs, o.tz_hours)
    } else {
        o.stamp.clone()
    };
    let (doc, st) = build_html(
        &nb,
        &HtmlOpts {
            title: &title,
            stamp: &stamp,
            url: &o.url,
        },
    );
    let io = |what: &str, p: &Path, e: std::io::Error| {
        NbError::Internal(format!("cannot {what} {}: {e}", p.display()))
    };
    let counts = format!(
        "{} text, {} code, {} outputs, {} images",
        st.markdown, st.code, st.outputs, st.images
    );

    if html_only {
        fs::write(&out, &doc).map_err(|e| io("write", &out, e))?;
        return Ok(Report {
            lines: vec![
                format!("nb2pdf  {}  {counts}", src.display()),
                format!("html    {}", out.display()),
            ],
            json: json!({"input": src.display().to_string(), "output": out.display().to_string(),
                "format": "html", "markdown": st.markdown, "code": st.code,
                "outputs": st.outputs, "images": st.images}),
        });
    }

    let chrome = find_chrome(o.chrome.as_deref()).map_err(NbError::Usage)?;
    let work = PathBuf::from(".kit-out");
    fs::create_dir_all(&work).map_err(|e| io("create", &work, e))?;
    let pid = std::process::id();
    let tmp_html = work.join(format!("nb2pdf-{pid}.html"));
    let tmp_pdf = work.join(format!("nb2pdf-{pid}.pdf"));
    fs::write(&tmp_html, &doc).map_err(|e| io("write", &tmp_html, e))?;

    let printed = chrome::print_pdf(
        &chrome,
        &tmp_html,
        &tmp_pdf,
        &work,
        Duration::from_secs(o.timeout_secs.max(1)),
    );
    let _ = fs::remove_file(&tmp_html);
    if let Err(e) = printed {
        let _ = fs::remove_file(&tmp_pdf);
        return Err(NbError::Internal(e));
    }
    let bytes = fs::read(&tmp_pdf).map_err(|e| io("read", &tmp_pdf, e))?;
    if !bytes.starts_with(b"%PDF") {
        let _ = fs::remove_file(&tmp_pdf);
        return Err(NbError::Internal(
            "the browser did not produce a PDF".into(),
        ));
    }
    let pages = count_pages(&bytes);
    let kit_tmp = out.with_extension("pdf.kit-tmp");
    fs::write(&kit_tmp, &bytes).map_err(|e| io("write", &kit_tmp, e))?;
    let _ = fs::remove_file(&tmp_pdf);
    fs::rename(&kit_tmp, &out).map_err(|e| io("write", &out, e))?;

    Ok(Report {
        lines: vec![
            format!("nb2pdf  {}  {counts}", src.display()),
            format!(
                "pdf     {}  {pages} pages  {} bytes",
                out.display(),
                bytes.len()
            ),
        ],
        json: json!({"input": src.display().to_string(), "output": out.display().to_string(),
            "format": "pdf", "pages": pages, "bytes": bytes.len(), "markdown": st.markdown,
            "code": st.code, "outputs": st.outputs, "images": st.images}),
    })
}

#[cfg(test)]
mod tests;
