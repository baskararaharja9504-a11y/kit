//! Tes end-to-end `kit calc`: katalog, kode keluar, JSON, angka negatif dan pemisah daftar.

mod common;
use common::*;

#[test]
fn catalog_lists_namespaces_and_stays_in_budget() {
    let w = Work::new("calc-cat");
    let o = w.kit(&["calc"]).ok();
    for ns in ["stats", "subnet", "base", "modular", "fin", "score"] {
        assert!(o.contains(ns), "{ns} in {o}");
    }
    assert_budget(&o);
    let fin = w.kit(&["calc", "fin"]).ok();
    assert!(fin.contains("fin.npv <rate%> <cf0> <cf1> ..."), "{fin}");
    assert!(w
        .kit(&["guide", "calc"])
        .ok()
        .contains("kit calc <ns.fn> <args>"));
    assert!(w.kit(&["guide"]).ok().contains("calc [ns.fn ...]"));
}

#[test]
fn runs_functions_with_idid_numbers() {
    let w = Work::new("calc-run");
    let o = w
        .kit(&["calc", "fin.bep", "10000000", "50000", "30000"])
        .ok();
    assert!(o.contains("Rp25.000.000") && o.contains("500 unit"), "{o}");
    let s = w
        .kit(&["calc", "stats.desc", "2", "4", "4", "4", "5", "5", "7", "9"])
        .ok();
    assert!(s.contains("4,5714"), "{s}");
    assert!(w
        .kit(&["calc", "fin.margin", "6000", "8000"])
        .ok()
        .contains("33,33%"));
    assert!(w
        .kit(&["calc", "stats.desc", "1,5", "2,5"])
        .ok()
        .contains("rata-rata"));
}

#[test]
fn negative_numbers_and_list_separator() {
    let w = Work::new("calc-neg");
    let o = w
        .kit(&["calc", "fin.npv", "10", "-1000", "500", "500", "500"])
        .ok();
    assert!(o.contains("Rp243,43"), "{o}");
    let t = w.kit(&["calc", "base.twos", "8", "-10"]).ok();
    assert!(t.contains("1111 0110"), "{t}");
    let r = w
        .kit(&["calc", "stats.reg", "1", "2", "3", "/", "6", "4", "2"])
        .ok();
    assert!(r.contains("y = 8 - 2x"), "{r}");
}

#[test]
fn json_output_has_machine_numbers() {
    let w = Work::new("calc-json");
    let a = w
        .kit(&[
            "--json", "calc", "fin.npv", "10", "-1000", "500", "500", "500",
        ])
        .ok();
    let v: serde_json::Value = serde_json::from_str(a.trim()).expect("json");
    assert!((v["npv"].as_f64().unwrap() - 243.4261).abs() < 1e-3, "{a}");
    // --json juga boleh setelah subcommand
    let b = w
        .kit(&["calc", "modular.pow", "4", "13", "497", "--json"])
        .ok();
    assert!(b.contains("\"result\":\"445\""), "{b}");
    let c = w.kit(&["--json", "calc"]).ok();
    assert!(c.contains("catalog"), "{c}");
}

#[test]
fn matrices_as_single_quoted_arguments() {
    let w = Work::new("calc-mat");
    let o = w
        .kit(&["calc", "score.saw", "80 70; 60 90", "0.6 0.4", "b b"])
        .ok();
    assert!(
        o.contains("A1  V = 0,9111") && o.contains("A2  V = 0,85"),
        "{o}"
    );
    let a = w
        .kit(&["calc", "score.ahp", "1 3 5; 1/3 1 2; 1/5 1/2 1"])
        .ok();
    assert!(
        a.contains("K1  bobot 0,6483") && a.contains("konsisten"),
        "{a}"
    );
}

#[test]
fn exit_codes_follow_the_contract() {
    let w = Work::new("calc-exit");
    let usage = w.kit(&["calc", "nope.fn"]);
    assert_eq!(usage.code(), 1);
    assert!(
        usage.err().starts_with("error: unknown function"),
        "{}",
        usage.err()
    );
    let arity = w.kit(&["calc", "base.conv", "ff"]);
    assert_eq!(arity.code(), 1);
    assert!(arity
        .err()
        .contains("usage: kit calc base.conv <value> <from> <to>"));
    let ns = w.kit(&["calc", "zzz"]);
    assert_eq!(ns.code(), 1);
    let bad = w.kit(&["calc", "modular.inv", "6", "9"]);
    assert_eq!(bad.code(), 2);
    assert!(bad.err().contains("no inverse"), "{}", bad.err());
    let num = w.kit(&["calc", "stats.desc", "6.217.500"]);
    assert_eq!(num.code(), 2);
    assert_eq!(w.kit(&["calc", "subnet.info", "999.1.1.1/8"]).code(), 2);
    // tidak menulis berkas apa pun
    assert!(!w.path(".kit-out").exists());
}

#[test]
fn long_output_overflows_to_kit_out_with_full_flag_override() {
    let w = Work::new("calc-long");
    let split = w.kit(&["calc", "subnet.split", "10.0.0.0/16", "24"]);
    let out = split.ok();
    assert_budget(&out);
    assert!(w.path(".kit-out").exists(), "overflow file expected");
    let full = w
        .kit(&["--full", "calc", "subnet.split", "10.0.0.0/16", "24"])
        .ok();
    assert!(full.lines().count() > 200 && full.contains("10.0.255.0/24"));
}
