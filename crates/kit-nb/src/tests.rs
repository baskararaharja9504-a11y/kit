use super::*;
use crate::chrome::file_url;
use std::path::PathBuf;

struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> Tmp {
        let d = std::env::temp_dir().join(format!("kit-nb-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Tmp(d)
    }
    fn p(&self, f: &str) -> PathBuf {
        self.0.join(f)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const NB: &str = r###"{"cells":[
 {"cell_type":"markdown","source":["# Judul\n","\n","Paragraf."]},
 {"cell_type":"code","source":["print('halo')"],"outputs":[{"output_type":"stream","name":"stdout","text":["halo\n"]}]},
 {"cell_type":"markdown","source":["## Akhir"]}],"metadata":{},"nbformat":4,"nbformat_minor":5}"###;

#[test]
fn stamp_matches_chrome_style() {
    assert_eq!(format_stamp(0, 0), "1/1/70, 12:00 AM");
    assert_eq!(format_stamp(1_797_680_820, 0), "12/19/26, 11:47 AM");
    assert_eq!(format_stamp(1_797_680_820, 7), "12/19/26, 6:47 PM");
    assert_eq!(format_stamp(1_797_724_740, 0), "12/19/26, 11:59 PM");
    assert_eq!(format_stamp(1_709_211_900, 0), "2/29/24, 1:05 PM");
    assert_eq!(format_stamp(946_684_800, 0), "1/1/00, 12:00 AM");
    assert_eq!(format_stamp(1_797_680_820, -12), "12/18/26, 11:47 PM");
}

#[test]
fn file_urls_are_percent_encoded() {
    assert_eq!(
        file_url(Path::new("/tmp/a b/c#d.html")),
        "file:///tmp/a%20b/c%23d.html"
    );
    assert_eq!(
        file_url(Path::new(r"C:\x y\z.html")),
        "file:///C:/x%20y/z.html"
    );
    assert_eq!(file_url(Path::new(r"\\?\C:\a.html")), "file:///C:/a.html");
}

#[test]
fn pages_are_counted_from_page_objects() {
    let pdf = b"%PDF-1.4\n3 0 obj\n<</Type /Pages\n/Count 2\n>>\n4 0 obj\n<</Type /Page\n/Parent 3 0 R\n>>\n5 0 obj\n<<\n/Type /Page\n>>\n";
    assert_eq!(count_pages(pdf), 2);
    assert_eq!(count_pages(b"not a pdf"), 0);
}

#[test]
fn html_output_is_written_and_complete() {
    let t = Tmp::new("html");
    fs::write(t.p("a.ipynb"), NB).unwrap();
    let r = convert(
        &t.p("a.ipynb"),
        &Opts {
            out: Some(t.p("a.html")),
            title: Some("Judul Uji".into()),
            url: "https://colab.test/x".into(),
            stamp: "12/19/26, 11:47 AM".into(),
            ..Opts::default()
        },
    )
    .unwrap();
    let h = fs::read_to_string(t.p("a.html")).unwrap();
    assert!(h.contains("Paragraf."));
    assert!(h.contains("print('halo')") && h.contains("<title>Judul Uji</title>"));
    assert!(h.contains("https://colab.test/x") && h.contains("12/19/26, 11:47 AM"));
    assert_eq!(r.json["format"], "html");
    assert_eq!(r.json["markdown"], 2);
    assert_eq!(r.json["code"], 1);
}

#[test]
fn existing_output_needs_force() {
    let t = Tmp::new("force");
    fs::write(t.p("a.ipynb"), NB).unwrap();
    fs::write(t.p("a.html"), "old").unwrap();
    let mut o = Opts {
        out: Some(t.p("a.html")),
        ..Opts::default()
    };
    assert!(matches!(
        convert(&t.p("a.ipynb"), &o),
        Err(NbError::Usage(_))
    ));
    assert_eq!(fs::read_to_string(t.p("a.html")).unwrap(), "old");
    o.force = true;
    convert(&t.p("a.ipynb"), &o).unwrap();
    assert!(fs::read_to_string(t.p("a.html"))
        .unwrap()
        .contains("Paragraf."));
}

#[test]
fn bad_inputs_are_input_errors() {
    let t = Tmp::new("bad");
    let o = Opts {
        out: Some(t.p("o.html")),
        ..Opts::default()
    };
    assert!(matches!(
        convert(&t.p("missing.ipynb"), &o),
        Err(NbError::Input(_))
    ));
    fs::write(t.p("j.ipynb"), "{oops").unwrap();
    assert!(matches!(
        convert(&t.p("j.ipynb"), &o),
        Err(NbError::Input(_))
    ));
    fs::write(t.p("n.ipynb"), "{\"a\":1}").unwrap();
    assert!(matches!(
        convert(&t.p("n.ipynb"), &o),
        Err(NbError::Input(_))
    ));
    assert!(!t.p("o.html").exists());
}

#[test]
fn explicit_chrome_must_exist() {
    let r = find_chrome(Some(Path::new("/definitely/not/chrome")));
    assert!(r.unwrap_err().contains("is not a file"));
}
