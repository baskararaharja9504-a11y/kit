//! ipynb -> satu halaman HTML yang meniru hasil "print" Colab (kartu sel, kode monokrom,
//! panah heading). Baris panjang di-wrap, jadi tidak ada kode yang terpotong.
//!
//! Ukuran di CSS memakai satuan px asli Colab. PDF dicetak dengan `zoom` 2/3 di kertas Legal
//! sehingga 1 px = 0,5 pt, sama seperti print Colab dari Chrome/Edge.

use pulldown_cmark::{html, CowStr, Event, Options, Parser, Tag, TagEnd};
use serde_json::Value;

/// Teks yang dicetak di header dan footer tiap halaman (cetakan Chrome: tanggal, judul, URL).
pub struct HtmlOpts<'a> {
    pub title: &'a str,
    pub stamp: &'a str,
    pub url: &'a str,
}

/// Jumlah elemen yang dirender.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Stats {
    pub markdown: usize,
    pub code: usize,
    pub outputs: usize,
    pub images: usize,
}

pub(crate) fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + s.len() / 8);
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}

fn src_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .concat(),
        _ => String::new(),
    }
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            if it.peek() == Some(&'[') {
                it.next();
                for d in it.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Gabungkan segmen `\r` (progress bar) seperti terminal: ambil segmen terakhir tiap baris.
fn clean_stream(s: &str) -> String {
    strip_ansi(s)
        .split('\n')
        .map(|l| l.rsplit('\r').find(|p| !p.is_empty()).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Teks monospace per baris. Spasi awal dibuang dan diganti padding (hanging indent),
/// sehingga baris yang di-wrap lanjut dengan indent yang rapi.
fn mono_lines(src: &str) -> String {
    let src = src.replace('\r', "").replace('\t', "    ");
    let mut lines: Vec<&str> = src.split('\n').collect();
    while lines.len() > 1 && lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    let mut out = String::new();
    for line in lines {
        let body = line.trim_start_matches(' ');
        let indent = line.len() - body.len();
        if body.is_empty() {
            out.push_str("<div class=\"l\"><br></div>");
        } else {
            out.push_str(&format!(
                "<div class=\"l\" style=\"padding-left:{}ch;text-indent:-4ch\">{}</div>",
                indent + 4,
                esc(body.trim_end())
            ));
        }
    }
    out
}

const ARROW: &str = "<svg class=\"arr\" viewBox=\"0 0 24 24\" width=\"20\" height=\"20\"><path d=\"M7.41 8.59 12 13.17l4.59-4.58L18 10l-6 6-6-6z\"/></svg>";

/// Markdown -> HTML; setiap heading diberi panah lipat seperti sel teks Colab.
/// `arrows` = false untuk sel terakhir: print Colab merendernya tanpa panah.
fn markdown_html(src: &str, arrows: bool) -> String {
    let parser = Parser::new_ext(src, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH);
    let events: Vec<Event> = parser
        .map(|ev| match ev {
            Event::Start(Tag::Heading { level, .. }) => {
                let a = if arrows { ARROW } else { "" };
                Event::Html(CowStr::from(format!(
                    "<div class=\"hd\">{a}<h{}>",
                    level as usize
                )))
            }
            Event::End(TagEnd::Heading(level)) => {
                Event::Html(CowStr::from(format!("</h{}></div>", level as usize)))
            }
            other => other,
        })
        .collect();
    let mut h = String::new();
    html::push_html(&mut h, events.into_iter());
    h
}

fn render_output(o: &Value, st: &mut Stats) -> String {
    match o["output_type"].as_str().unwrap_or("") {
        "stream" => {
            let t = clean_stream(&src_of(&o["text"]));
            let cls = if o["name"].as_str() == Some("stderr") {
                "stream err"
            } else {
                "stream"
            };
            format!(
                "<div class=\"{cls}\">{}</div>",
                mono_lines(t.trim_end_matches('\n'))
            )
        }
        "display_data" | "execute_result" => {
            let d = &o["data"];
            for (mime, ext) in [("image/png", "png"), ("image/jpeg", "jpeg")] {
                if d.get(mime).is_some() {
                    st.images += 1;
                    let b64: String = src_of(&d[mime])
                        .chars()
                        .filter(|c| !c.is_whitespace())
                        .collect();
                    return format!("<img src=\"data:image/{ext};base64,{b64}\">");
                }
            }
            if d.get("text/html").is_some() {
                return format!("<div class=\"html\">{}</div>", src_of(&d["text/html"]));
            }
            if d.get("text/plain").is_some() {
                let t = clean_stream(&src_of(&d["text/plain"]));
                return format!("<div class=\"stream\">{}</div>", mono_lines(&t));
            }
            String::new()
        }
        "error" => {
            let tb = o["traceback"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default();
            format!(
                "<div class=\"stream err\">{}</div>",
                mono_lines(&strip_ansi(&tb))
            )
        }
        _ => String::new(),
    }
}

/// Font diberi alias lewat `@font-face` + `size-adjust`: bila font asli Colab (Google Sans
/// Text, Consolas) terpasang, ukurannya persis; bila tidak, DM Sans / Anonymous Pro dipakai
/// dengan ukuran yang dikalibrasi agar lebar teksnya sama. Tanpa semuanya, pakai font umum.
const CSS: &str = r#"
@font-face{font-family:'kit-gs';src:local('Google Sans Text'),local('GoogleSansText-Regular');size-adjust:100%}
@font-face{font-family:'kit-dm';src:local('DM Sans'),local('DMSans-Regular');size-adjust:98.25%}
@font-face{font-family:'kit-cs';src:local('Consolas');size-adjust:100%}
@font-face{font-family:'kit-ap';src:local('Anonymous Pro'),local('AnonymousPro-Regular');size-adjust:100.57%}
*{box-sizing:border-box}
html,body{margin:0;padding:0;background:#fff}
body{font-family:'kit-gs','kit-dm','Roboto',Arial,sans-serif;font-size:16px;line-height:25.67px;color:#1f1f1f;
  -webkit-print-color-adjust:exact;print-color-adjust:exact}
.band{background:#f8fafd;padding:8px 12px 8px}
.card{background:#fff;border-radius:24px;padding:22.7px 33px 20px 53.3px}
.tx{margin:0 0 12px}
.tx p{margin:8px 0}
.tx ul,.tx ol{margin:8px 0 9.3px;padding-left:40px}
.tx li{margin:0}
.hd{position:relative;break-after:avoid}
.hd .arr{position:absolute;left:-40px;top:50%;margin-top:-10px;fill:#1f1f1f}
.tx h1,.tx h2,.tx h3,.tx h4{margin:0;font-weight:400}
.tx h1{font-size:26.16px;line-height:41px;padding:12px 0 13.3px}
.tx h2{font-size:23.41px;line-height:34px;padding:20.7px 0 12px}
.tx h3{font-size:19.34px;line-height:30px;padding:14px 0 6px}
.tx h4{font-size:16.29px;line-height:26px;padding:10px 0 4px}
.cc{margin:22.7px -20.8px 18.6px -8.2px;padding:1px 0;border-radius:12px;background:#fff;
  box-shadow:inset 0 0 0 1px #c4c7c5;box-decoration-break:clone;-webkit-box-decoration-break:clone}
.src{padding:10px 12px 8px 45.6px;font-family:'kit-cs','kit-ap',monospace;font-size:14px;line-height:19px}
.out{padding:9px 12px 3px 45.6px;box-shadow:inset 0 1px 0 #e1e3e1;font-family:'kit-cs','kit-ap',monospace;
  font-size:14px;line-height:17.5px}
.l{white-space:pre-wrap;overflow-wrap:anywhere;break-inside:avoid;color:#1f1f1f}
.stream{margin:0}
.out img{display:block;max-width:100%;height:auto;break-inside:avoid;margin:2px 0 4px}
.out table{border-collapse:collapse;font-size:12px}
.out td,.out th{border:1px solid #ddd;padding:2px 6px}
"#;

/// Escape untuk string CSS (`content:"..."`) di dalam elemen `<style>`.
fn css_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '<' => o.push_str("\\3C "),
            '\n' | '\r' => o.push_str("\\A "),
            _ => o.push(c),
        }
    }
    o
}

/// Aturan halaman: Legal, margin 0,4 in, dan header/footer lewat margin box CSS.
///
/// `zoom` 2/3 pada `html` ikut mengecilkan margin halaman dan semua panjang di dalam `@page`,
/// jadi nilai di bawah ditulis dibagi 2/3 (mis. font 12pt tercetak 8pt). Posisi sudah dicocokkan
/// dengan header/footer Chrome pada print Colab: tanggal x=24pt, judul x=246pt, nomor halaman
/// rata kanan di x=588pt, baris header y=15,3pt dan footer y=984,3pt.
fn page_css(o: &HtmlOpts) -> String {
    let font = "font:12pt Arial,'Liberation Sans',Helvetica,sans-serif;color:#000;vertical-align:top;white-space:nowrap;overflow:visible";
    format!(
        "@page{{size:8.5in 14in;margin:43.2pt 45pt 43.2pt 42pt;\
         @top-left{{content:\"{stamp}\";{font};padding-top:22.6pt;text-indent:-5.8pt}}\
         @top-center{{content:\"{title}\";{font};padding-top:22.6pt;width:180pt;text-align:left;text-indent:1.2pt}}\
         @bottom-left{{content:\"{url}\";{font};padding-top:6.4pt;text-indent:-5.8pt}}\
         @bottom-right{{content:counter(page) \"/\" counter(pages);{font};padding-top:6.4pt;text-align:right;margin-right:-9.05pt}}}}\
         html{{zoom:0.6666667}}",
        stamp = css_str(o.stamp),
        title = css_str(o.title),
        url = css_str(o.url),
    )
}

/// Bangun dokumen HTML lengkap dari notebook.
pub fn build_html(nb: &Value, o: &HtmlOpts) -> (String, Stats) {
    let cells = nb["cells"].as_array().cloned().unwrap_or_default();
    let mut st = Stats::default();
    let mut body = String::new();
    for (idx, c) in cells.iter().enumerate() {
        let src = src_of(&c["source"]);
        match c["cell_type"].as_str().unwrap_or("") {
            "markdown" => {
                st.markdown += 1;
                let arrows = idx + 1 != cells.len();
                body.push_str(&format!(
                    "<section class=\"tx\">{}</section>\n",
                    markdown_html(&src, arrows)
                ));
            }
            "code" => {
                st.code += 1;
                body.push_str("<section class=\"cc\">");
                body.push_str(&format!("<div class=\"src\">{}</div>", mono_lines(&src)));
                let outs: String = c["outputs"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|x| render_output(x, &mut st))
                            .collect::<Vec<_>>()
                            .join("")
                    })
                    .unwrap_or_default();
                if !outs.trim().is_empty() {
                    st.outputs += c["outputs"].as_array().map_or(0, Vec::len);
                    body.push_str(&format!("<div class=\"out\">{outs}</div>"));
                }
                body.push_str("</section>\n");
            }
            _ => {}
        }
    }
    let doc = format!(
        "<!DOCTYPE html><html lang=\"id\"><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">\
         <title>{}</title><style>{}{}</style></head>\
         <body><div class=\"band\"><div class=\"card\">{}</div></div></body></html>",
        esc(o.title),
        CSS,
        page_css(o),
        body
    );
    (doc, st)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn opts() -> HtmlOpts<'static> {
        HtmlOpts {
            title: "t.ipynb - Colab",
            stamp: "",
            url: "",
        }
    }

    #[test]
    fn mono_lines_keep_indent_as_hanging_padding() {
        let h = mono_lines("if x:\n    y = 1\n\n        z");
        assert!(h.contains("padding-left:4ch;text-indent:-4ch\">if x:"));
        assert!(h.contains("padding-left:8ch;text-indent:-4ch\">y = 1"));
        assert!(h.contains("<div class=\"l\"><br></div>"));
        assert!(h.contains("padding-left:12ch;text-indent:-4ch\">z"));
    }

    #[test]
    fn mono_lines_drop_trailing_blank_lines_and_escape() {
        let h = mono_lines("a < b & \"c\"\n\n\n");
        assert_eq!(h.matches("class=\"l\"").count(), 1);
        assert!(h.contains("a &lt; b &amp; &quot;c&quot;"));
    }

    #[test]
    fn stream_cleaning_follows_terminal_rules() {
        assert_eq!(clean_stream("10%\r50%\rdone\nnext"), "done\nnext");
        assert_eq!(clean_stream("\u{1b}[31mred\u{1b}[0m ok"), "red ok");
        assert_eq!(strip_ansi("a\u{1b}[1;32mb"), "ab");
    }

    #[test]
    fn long_code_lines_are_wrapped_not_cut() {
        let long = format!("x = '{}'", "abcdefghij".repeat(40));
        let nb = json!({"cells": [{"cell_type": "code", "source": [long.clone()], "outputs": []}]});
        let (doc, st) = build_html(&nb, &opts());
        assert!(doc.contains(&long));
        assert!(doc.contains("overflow-wrap:anywhere"));
        assert!(doc.contains("white-space:pre-wrap"));
        assert_eq!(st.code, 1);
    }

    #[test]
    fn counts_cells_outputs_and_images() {
        let nb = json!({"cells": [
            {"cell_type": "markdown", "source": "# T"},
            {"cell_type": "code", "source": "print(1)", "outputs": [
                {"output_type": "stream", "name": "stdout", "text": ["1\n"]},
                {"output_type": "display_data", "data": {"image/png": "AAAA\nBBBB"}}]},
            {"cell_type": "code", "source": "pass", "outputs": []},
            {"cell_type": "raw", "source": "ignored"}]});
        let (doc, st) = build_html(&nb, &opts());
        assert_eq!(
            st,
            Stats {
                markdown: 1,
                code: 2,
                outputs: 2,
                images: 1
            }
        );
        assert!(doc.contains("data:image/png;base64,AAAABBBB"));
        assert!(!doc.contains("ignored"));
    }

    #[test]
    fn only_the_last_cell_loses_heading_arrows() {
        let nb = json!({"cells": [
            {"cell_type": "markdown", "source": "# One\n\n### Sub"},
            {"cell_type": "markdown", "source": "## Last\n\n### Last sub"}]});
        let (doc, _) = build_html(&nb, &opts());
        assert_eq!(doc.matches("class=\"arr\"").count(), 2);
        let last = doc.split("<section class=\"tx\">").nth(2).unwrap();
        assert!(last.contains("<h2>Last</h2>") && !last.contains("arr"));
    }

    #[test]
    fn page_css_escapes_header_and_footer_text() {
        let css = page_css(&HtmlOpts {
            title: "a\"b\\c</style>",
            stamp: "12/19/26, 11:47 AM",
            url: "https://x.test/a?b=1&c=2#d",
        });
        assert!(css.contains("content:\"a\\\"b\\\\c\\3C /style>\""));
        assert!(css.contains("content:\"12/19/26, 11:47 AM\""));
        assert!(css.contains("content:\"https://x.test/a?b=1&c=2#d\""));
        assert!(css.contains("counter(page) \"/\" counter(pages)"));
        assert!(css.contains("size:8.5in 14in"));
        assert!(css.contains("zoom:0.6666667"));
    }

    #[test]
    fn document_blocks_scripts_and_network() {
        let nb = json!({"cells": [{"cell_type": "code", "source": "1", "outputs": [
            {"output_type": "display_data", "data": {"text/html": "<script>alert(1)</script>"}}]}]});
        let (doc, _) = build_html(&nb, &opts());
        assert!(doc.contains("Content-Security-Policy"));
        assert!(doc.contains("default-src 'none'"));
        assert!(doc.contains("img-src data:"));
    }

    #[test]
    fn code_is_monochrome() {
        let (doc, _) = build_html(&json!({"cells": []}), &opts());
        assert!(!doc.contains("class=\"k\"") && !doc.contains("syntax"));
    }
}
