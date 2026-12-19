//! Tes end-to-end `kit nb2pdf`. Browser diganti skrip palsu (Unix) agar kontrak pemanggilan
//! dan penanganan galat teruji tanpa Chrome sungguhan.

mod common;
use common::*;
use std::fs;

const NB: &str = r###"{"cells":[
 {"cell_type":"markdown","source":["# Judul\n","\n","Paragraf pertama."]},
 {"cell_type":"code","source":["x = 'baris kode yang sangat panjang ",
   "abcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghij'\n","print(x)"],
  "outputs":[{"output_type":"stream","name":"stdout","text":["hasil\n"]}]},
 {"cell_type":"markdown","source":["## Penutup"]}],
 "metadata":{},"nbformat":4,"nbformat_minor":5}"###;

#[test]
fn html_only_needs_no_browser() {
    let w = Work::new("nb-html");
    fs::write(w.path("a.ipynb"), NB).unwrap();
    let o = w.kit(&["nb2pdf", "a.ipynb", "-o", "a.html"]).ok();
    assert!(o.contains("2 text, 1 code, 1 outputs, 0 images"), "{o}");
    let h = fs::read_to_string(w.path("a.html")).unwrap();
    assert!(h.contains("abcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghij"));
    assert!(h.contains("<title>a.ipynb - Colab</title>"));
    assert!(h.contains("Content-Security-Policy"));
    assert!(!w.path(".kit-out").exists());
}

#[test]
fn json_output_and_overwrite_rules() {
    let w = Work::new("nb-json");
    fs::write(w.path("a.ipynb"), NB).unwrap();
    let j = w.kit(&["nb2pdf", "a.ipynb", "-o", "a.html", "--json"]).ok();
    let v: serde_json::Value = serde_json::from_str(&j).unwrap();
    assert_eq!(v["format"], "html");
    assert_eq!(v["code"], 1);
    let again = w.kit(&["nb2pdf", "a.ipynb", "-o", "a.html"]);
    assert_eq!(again.code(), 1);
    assert!(again.err().contains("use --force"), "{}", again.err());
    w.kit(&["nb2pdf", "a.ipynb", "-o", "a.html", "--force"])
        .ok();
}

#[test]
fn bad_inputs_and_flags() {
    let w = Work::new("nb-bad");
    fs::write(w.path("j.ipynb"), "{oops").unwrap();
    fs::write(w.path("n.ipynb"), "{\"a\":1}").unwrap();
    fs::write(w.path("a.ipynb"), NB).unwrap();
    assert_eq!(
        w.kit(&["nb2pdf", "missing.ipynb", "-o", "o.html"]).code(),
        2
    );
    assert_eq!(w.kit(&["nb2pdf", "j.ipynb", "-o", "o.html"]).code(), 2);
    assert_eq!(w.kit(&["nb2pdf", "n.ipynb", "-o", "o.html"]).code(), 2);
    assert_eq!(w.kit(&["nb2pdf", "a.ipynb", "--tz", "99"]).code(), 1);
    assert_eq!(w.kit(&["nb2pdf"]).code(), 1);
    let nochrome = w.kit(&["nb2pdf", "a.ipynb", "--chrome", "/definitely/not/chrome"]);
    assert_eq!(nochrome.code(), 1);
    assert!(
        nochrome.err().contains("is not a file"),
        "{}",
        nochrome.err()
    );
    assert!(!w.path("a.pdf").exists());
}

#[test]
fn guide_lists_nb2pdf() {
    let w = Work::new("nb-guide");
    assert!(w.kit(&["guide"]).ok().contains("nb2pdf <file>"));
    let g = w.kit(&["guide", "nb2pdf"]).ok();
    assert_budget(&g);
    assert!(g.contains("Chrome") && g.contains("--stamp"));
}

#[cfg(unix)]
mod fake_browser {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn script(w: &Work, body: &str) -> String {
        let p = w.path("fakechrome.sh");
        fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p.to_string_lossy().into_owned()
    }

    const OK: &str = r#"for a in "$@"; do case "$a" in --print-to-pdf=*) out="${a#--print-to-pdf=}";; esac; done
echo "$@" > args.log
printf '%%PDF-1.4\n<</Type /Page\n>>\n<</Type /Page\n>>\n' > "$out""#;

    #[test]
    fn pdf_is_printed_through_the_command_line() {
        let w = Work::new("nb-fake-ok");
        fs::write(w.path("a.ipynb"), NB).unwrap();
        let c = script(&w, OK);
        let o = w
            .kit(&[
                "nb2pdf",
                "a.ipynb",
                "--chrome",
                &c,
                "--stamp",
                "12/19/26, 11:47 AM",
            ])
            .ok();
        assert!(o.contains("a.pdf") && o.contains("2 pages"), "{o}");
        assert!(fs::read(w.path("a.pdf")).unwrap().starts_with(b"%PDF"));
        let args = fs::read_to_string(w.path("args.log")).unwrap();
        for want in [
            "--headless=new",
            "--no-pdf-header-footer",
            "--print-to-pdf=",
            "file://",
        ] {
            assert!(args.contains(want), "{want} missing in: {args}");
        }
        assert!(args.contains("--user-data-dir="));
        // sisa sementara dibersihkan: tidak ada html, pdf, profil, atau log di .kit-out
        let left: Vec<_> = fs::read_dir(w.path(".kit-out"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert!(left.is_empty(), "leftovers: {left:?}");
        assert!(!w.path("a.pdf.kit-tmp").exists());
        // tidak menimpa tanpa --force
        assert_eq!(w.kit(&["nb2pdf", "a.ipynb", "--chrome", &c]).code(), 1);
        w.kit(&["nb2pdf", "a.ipynb", "--chrome", &c, "--force"])
            .ok();
    }

    #[test]
    fn browser_failure_is_an_internal_error() {
        let w = Work::new("nb-fake-fail");
        fs::write(w.path("a.ipynb"), NB).unwrap();
        let c = script(&w, "echo '[1:2:ERROR:boom.cc(1)] cannot print' >&2\nexit 1");
        let r = w.kit(&["nb2pdf", "a.ipynb", "--chrome", &c]);
        assert_eq!(r.code(), 3);
        assert!(r.err().contains("browser failed") && r.err().contains("cannot print"));
        assert!(!w.path("a.pdf").exists());
    }

    #[test]
    fn non_pdf_output_is_rejected() {
        let w = Work::new("nb-fake-junk");
        fs::write(w.path("a.ipynb"), NB).unwrap();
        let c = script(
            &w,
            r#"for a in "$@"; do case "$a" in --print-to-pdf=*) out="${a#--print-to-pdf=}";; esac; done
echo junk > "$out""#,
        );
        let r = w.kit(&["nb2pdf", "a.ipynb", "--chrome", &c]);
        assert_eq!(r.code(), 3);
        assert!(r.err().contains("did not produce a PDF"), "{}", r.err());
        assert!(!w.path("a.pdf").exists());
    }

    #[test]
    fn slow_browser_times_out() {
        let w = Work::new("nb-fake-slow");
        fs::write(w.path("a.ipynb"), NB).unwrap();
        let c = script(&w, "exec sleep 30");
        let r = w.kit(&["nb2pdf", "a.ipynb", "--chrome", &c, "--timeout", "1"]);
        assert_eq!(r.code(), 3);
        assert!(r.err().contains("timed out"), "{}", r.err());
    }
}
