//! Tes unit: tiap angka sudah dihitung manual (lihat komentar bila tidak jelas).

use crate::num::{fmt_id, fmt_pct, fmt_rp, parse_f64, parse_int, parse_ratio};
use crate::{catalog, run, CalcError, CalcResult};

fn go(name: &str, args: &[&str]) -> Result<CalcResult, CalcError> {
    let v: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    run(name, &v)
}

fn text(name: &str, args: &[&str]) -> String {
    go(name, args).expect("calc ok").lines.join("\n")
}

fn num(name: &str, args: &[&str], key: &str) -> f64 {
    go(name, args).expect("calc ok").json[key]
        .as_f64()
        .unwrap_or(f64::NAN)
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

fn is_input_err(r: Result<CalcResult, CalcError>) -> bool {
    matches!(r, Err(CalcError::Input(_)))
}

#[test]
fn number_parsing_and_format() {
    near(parse_f64("16,8").unwrap(), 16.8);
    near(parse_f64("1.5").unwrap(), 1.5);
    near(parse_f64("-2e3").unwrap(), -2000.0);
    for bad in ["6.217.500", "1.234,5", "abc", "inf", "NaN", "", "1,2,3"] {
        assert!(parse_f64(bad).is_err(), "{bad}");
    }
    near(parse_ratio("1/4").unwrap(), 0.25);
    assert!(parse_ratio("1/0").is_err());
    assert!(parse_int("12x").is_err());
    assert!(parse_int("99999999999999999999").is_err());
    assert_eq!(fmt_id(1_234_567.891, 2), "1.234.567,89");
    assert_eq!(fmt_id(0.5, 2), "0,5");
    assert_eq!(fmt_id(-0.001, 2), "0");
    assert_eq!(fmt_id(-1234.0, 2), "-1.234");
    assert_eq!(fmt_id(999.999, 2), "1.000");
    assert_eq!(fmt_rp(6_217_500.0), "Rp6.217.500");
    assert_eq!(fmt_rp(-1500.0), "-Rp1.500");
    assert_eq!(fmt_rp(454.545), "Rp454,55");
    assert_eq!(fmt_pct(0.168), "16,8%");
}

#[test]
fn registry_checks_arity_and_names() {
    assert!(matches!(go("nope.fn", &[]), Err(CalcError::Usage(_))));
    assert!(matches!(go("stats.desc", &[]), Err(CalcError::Usage(_))));
    assert!(matches!(
        go("base.conv", &["1", "2"]),
        Err(CalcError::Usage(_))
    ));
    let all = catalog(None).unwrap();
    assert!(all.len() <= 12 && all.iter().any(|l| l.contains("modular")));
    assert!(catalog(Some("fin"))
        .unwrap()
        .iter()
        .any(|l| l.starts_with("fin.npv")));
    assert!(catalog(Some("zzz")).is_err());
}

#[test]
fn stats_desc_known_values() {
    // 2 4 4 4 5 5 7 9: mean 5, populasi var 4 sd 2, sampel var 32/7, Q1 4, Q3 5,5 (QUARTILE.INC)
    let r = go("stats.desc", &["2", "4", "4", "4", "5", "5", "7", "9"]).unwrap();
    near(r.json["mean"].as_f64().unwrap(), 5.0);
    near(r.json["var_pop"].as_f64().unwrap(), 4.0);
    near(r.json["sd_pop"].as_f64().unwrap(), 2.0);
    near(r.json["var_sample"].as_f64().unwrap(), 32.0 / 7.0);
    near(r.json["median"].as_f64().unwrap(), 4.5);
    near(r.json["q1"].as_f64().unwrap(), 4.0);
    near(r.json["q3"].as_f64().unwrap(), 5.5);
    assert_eq!(r.json["mode"][0].as_f64().unwrap(), 4.0);
    assert!(r.lines.iter().any(|l| l.contains("4 (3x)")));
}

#[test]
fn stats_edge_cases() {
    let one = go("stats.desc", &["7"]).unwrap();
    assert!(one.json["var_sample"].is_null());
    assert!(one.lines.iter().any(|l| l.contains("tidak ada")));
    // dua modus
    let bi = text("stats.desc", &["1", "1", "2", "2", "3"]);
    assert!(bi.contains("1, 2 (2x)"), "{bi}");
}

#[test]
fn stats_corr_and_reg() {
    // x 1..5, y 2 4 5 4 5: sxy 6, sxx 10, syy 6 -> b 0,6; a 2,2; r 6/sqrt(60)
    let args = ["1", "2", "3", "4", "5", "/", "2", "4", "5", "4", "5"];
    near(num("stats.corr", &args, "r"), 6.0 / 60f64.sqrt());
    near(num("stats.reg", &args, "slope"), 0.6);
    near(num("stats.reg", &args, "intercept"), 2.2);
    assert!(text("stats.reg", &args).contains("y = 2,2 + 0,6x"));
    assert!(matches!(
        go("stats.corr", &["1", "2", "3", "4", "5"]),
        Err(CalcError::Usage(_))
    ));
    assert!(is_input_err(go(
        "stats.corr",
        &["1", "2", "3", "/", "1", "2", "3", "4"]
    )));
    assert!(is_input_err(go(
        "stats.reg",
        &["2", "2", "2", "/", "1", "2", "3"]
    )));
    let neg = text("stats.reg", &["1", "2", "3", "/", "6", "4", "2"]);
    assert!(neg.contains("y = 8 - 2x"), "{neg}");
}

#[test]
fn subnet_info_and_errors() {
    let t = text("subnet.info", &["192.168.1.130/26"]);
    for want in [
        "255.255.255.192",
        "0.0.0.63",
        "192.168.1.128",
        "192.168.1.191",
        "62",
        "C / privat",
    ] {
        assert!(t.contains(want), "{want} in {t}");
    }
    assert!(text("subnet.info", &["10.1.2.3/31"]).contains("10.1.2.2 - 10.1.2.3"));
    assert!(text("subnet.info", &["8.8.8.8/32"]).contains("jumlah host                   1"));
    assert!(text("subnet.info", &["172.20.0.1/12"]).contains("privat"));
    assert!(text("subnet.info", &["172.32.0.1/12"]).contains("publik"));
    for bad in [
        "300.1.1.1/24",
        "1.2.3/24",
        "1.2.3.4",
        "1.2.3.4/33",
        "a.b.c.d/8",
    ] {
        assert!(is_input_err(go("subnet.info", &[bad])), "{bad}");
    }
}

#[test]
fn subnet_vlsm_and_split() {
    let v = go("subnet.vlsm", &["192.168.1.0/24", "20", "100", "2", "50"]).unwrap();
    let nets: Vec<String> = v.json["allocations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| format!("{}/{}", a["network"].as_str().unwrap(), a["prefix"]))
        .collect();
    assert_eq!(
        nets,
        [
            "192.168.1.0/25",
            "192.168.1.128/26",
            "192.168.1.192/27",
            "192.168.1.224/30"
        ]
    );
    // label permintaan mengikuti urutan input: 100 adalah #2
    assert_eq!(v.json["allocations"][0]["request"], 2);
    assert!(is_input_err(go(
        "subnet.vlsm",
        &["192.168.1.0/24", "200", "100"]
    )));
    assert!(is_input_err(go("subnet.vlsm", &["192.168.1.0/24", "0"])));
    let s = go("subnet.split", &["10.0.0.0/24", "26"]).unwrap();
    assert_eq!(s.json["count"], 4);
    assert_eq!(s.json["subnets"][3]["network"], "10.0.0.192");
    assert!(is_input_err(go("subnet.split", &["10.0.0.0/24", "24"])));
    assert!(is_input_err(go("subnet.split", &["10.0.0.0/8", "32"])));
}

#[test]
fn base_conversions() {
    assert!(text("base.conv", &["ff", "16", "2"]).starts_with("ff (basis 16) = 11111111"));
    assert!(text("base.conv", &["255", "10", "16"]).contains("= ff (basis 16)"));
    assert!(text("base.conv", &["2.5", "10", "2"]).contains("= 10.1 (basis 2)"));
    assert!(text("base.conv", &["10.1", "2", "10"]).contains("= 2.5 (basis 10)"));
    assert!(text("base.conv", &["-101", "2", "10"]).contains("= -5"));
    assert!(text("base.conv", &["0.1", "10", "2"]).contains("0.000110011001100110011001..."));
    assert!(text("base.conv", &["zz", "36", "10"]).contains("= 1295"));
    for bad in [
        ("12", "2", "10"),
        ("1", "1", "10"),
        ("1", "10", "37"),
        ("g", "16", "10"),
    ] {
        assert!(
            is_input_err(go("base.conv", &[bad.0, bad.1, bad.2])),
            "{bad:?}"
        );
    }
    let t = text("base.table", &["255", "10"]);
    assert!(t.contains("11111111") && t.contains("377") && t.contains("ff"));
}

#[test]
fn twos_complement_roundtrip() {
    let t = text("base.twos", &["8", "-10"]);
    assert!(
        t.contains("1111 0110") && t.contains("F6") && t.contains("0000 1010"),
        "{t}"
    );
    assert!(text("base.twos", &["8", "127"]).contains("0111 1111"));
    assert!(text("base.twos", &["8", "-128"]).contains("1000 0000"));
    assert!(is_input_err(go("base.twos", &["8", "128"])));
    assert!(is_input_err(go("base.twos", &["8", "-129"])));
    assert!(is_input_err(go("base.twos", &["1", "0"])));
    let u = go("base.untwos", &["8", "1111 0110"]).unwrap();
    assert_eq!(u.json["signed"], -10);
    assert_eq!(
        go("base.untwos", &["8", "01111111"]).unwrap().json["signed"],
        127
    );
    assert!(is_input_err(go("base.untwos", &["8", "111"])));
    assert!(is_input_err(go("base.untwos", &["8", "1111012"])));
    for v in -128..=127i32 {
        let enc = go("base.twos", &["8", &v.to_string()]).unwrap();
        let bits = enc.json["binary"].as_str().unwrap().to_string();
        let back = go("base.untwos", &["8", &bits]).unwrap();
        assert_eq!(back.json["signed"], v);
    }
}

#[test]
fn modular_gcd_inv_pow() {
    let g = go("modular.gcd", &["48", "18"]).unwrap();
    assert_eq!(g.json["gcd"], "6");
    assert_eq!(g.json["lcm"], "144");
    let (x, y): (i128, i128) = (
        g.json["bezout"]["x"].as_str().unwrap().parse().unwrap(),
        g.json["bezout"]["y"].as_str().unwrap().parse().unwrap(),
    );
    assert_eq!(48 * x + 18 * y, 6);
    assert_eq!(
        go("modular.gcd", &["12", "18", "30"]).unwrap().json["gcd"],
        "6"
    );
    assert_eq!(go("modular.gcd", &["-12", "18"]).unwrap().json["gcd"], "6");
    assert_eq!(go("modular.gcd", &["0", "5"]).unwrap().json["gcd"], "5");
    assert!(is_input_err(go("modular.gcd", &["0", "0"])));
    assert_eq!(
        go("modular.inv", &["3", "11"]).unwrap().json["inverse"],
        "4"
    );
    assert_eq!(
        go("modular.inv", &["-3", "11"]).unwrap().json["inverse"],
        "7"
    );
    assert!(is_input_err(go("modular.inv", &["6", "9"])));
    assert!(is_input_err(go("modular.inv", &["3", "1"])));
    // 4^13 mod 497 = 445 (contoh klasik)
    assert_eq!(
        go("modular.pow", &["4", "13", "497"]).unwrap().json["result"],
        "445"
    );
    assert_eq!(
        go("modular.pow", &["2", "0", "7"]).unwrap().json["result"],
        "1"
    );
    assert_eq!(
        go("modular.pow", &["5", "3", "1"]).unwrap().json["result"],
        "0"
    );
    assert_eq!(
        go("modular.pow", &["-2", "3", "7"]).unwrap().json["result"],
        "6"
    );
    // modulus besar tidak meluap: 2^64-59 prima, Fermat: a^(p-1) = 1
    assert_eq!(
        go(
            "modular.pow",
            &["3", "18446744073709551556", "18446744073709551557"]
        )
        .unwrap()
        .json["result"],
        "1"
    );
    assert!(is_input_err(go("modular.pow", &["2", "-1", "7"])));
}

#[test]
fn modular_crt() {
    let r = go("modular.crt", &["2", "3", "3", "5", "2", "7"]).unwrap();
    assert_eq!(
        (
            r.json["x"].as_str().unwrap(),
            r.json["modulus"].as_str().unwrap()
        ),
        ("23", "105")
    );
    // tidak saling prima tetapi konsisten: x = 1 (mod 4), x = 3 (mod 6) -> 9 (mod 12)
    let c = go("modular.crt", &["1", "4", "3", "6"]).unwrap();
    assert_eq!(
        (
            c.json["x"].as_str().unwrap(),
            c.json["modulus"].as_str().unwrap()
        ),
        ("9", "12")
    );
    assert!(is_input_err(go("modular.crt", &["1", "4", "2", "6"])));
    assert!(matches!(
        go("modular.crt", &["1", "4", "2"]),
        Err(CalcError::Usage(_))
    ));
    assert!(is_input_err(go("modular.crt", &["1", "0", "2", "3"])));
}

#[test]
fn modular_primes_and_factors() {
    for p in ["2", "3", "97", "7919", "18446744073709551557"] {
        assert_eq!(
            go("modular.isprime", &[p]).unwrap().json["prime"],
            true,
            "{p}"
        );
    }
    for c in ["0", "1", "91", "561", "3215031751", "18446744073709551556"] {
        assert_eq!(
            go("modular.isprime", &[c]).unwrap().json["prime"],
            false,
            "{c}"
        );
    }
    assert!(text("modular.factor", &["360"]).contains("2^3 * 3^2 * 5"));
    assert!(text("modular.factor", &["360"]).contains("24"));
    // 600851475143 = 71 * 839 * 1471 * 6857; 10^12+39 prima; (2^31-1)^2 komposit kuadrat
    assert!(text("modular.factor", &["600851475143"]).contains("71 * 839 * 1471 * 6857"));
    assert!(text("modular.factor", &["4611686014132420609"]).contains("2147483647^2"));
    assert!(text("modular.factor", &["9223372036854775783"]).contains("ya"));
    assert!(is_input_err(go("modular.factor", &["1"])));
    assert_eq!(go("modular.totient", &["36"]).unwrap().json["phi"], 12);
    assert_eq!(go("modular.totient", &["97"]).unwrap().json["phi"], 96);
    assert_eq!(go("modular.totient", &["1"]).unwrap().json["phi"], 1);
    assert!(text("modular.totient", &["36"]).contains("(1 - 1/2) * (1 - 1/3)"));
}

#[test]
fn fin_bep_hpp_margin_price() {
    let b = go("fin.bep", &["10000000", "50000", "30000"]).unwrap();
    near(b.json["bep_units"].as_f64().unwrap(), 500.0);
    near(b.json["bep_rupiah"].as_f64().unwrap(), 25_000_000.0);
    let t = go("fin.bep", &["10000000", "50000", "30000", "2000000"]).unwrap();
    near(t.json["target"]["units"].as_f64().unwrap(), 600.0);
    let odd = text("fin.bep", &["1000", "300", "100"]);
    assert!(odd.contains("5 unit"), "{odd}");
    assert!(text("fin.bep", &["1000", "350", "100"]).contains("4 unit"));
    assert!(text("fin.bep", &["1000", "330", "100"]).contains("dibulatkan ke atas"));
    assert!(is_input_err(go("fin.bep", &["1000", "100", "100"])));
    assert!(is_input_err(go("fin.bep", &["-1", "100", "10"])));
    near(
        num("fin.hpp", &["100", "5000000", "1000000"], "hpp_per_unit"),
        60_000.0,
    );
    assert!(is_input_err(go("fin.hpp", &["0", "100"])));
    let m = go("fin.margin", &["6000", "8000"]).unwrap();
    near(m.json["margin"].as_f64().unwrap(), 0.25);
    near(m.json["markup"].as_f64().unwrap(), 1.0 / 3.0);
    near(num("fin.price", &["6000", "30"], "price"), 7800.0);
    near(num("fin.price", &["6000", "25", "margin"], "price"), 8000.0);
    assert!(is_input_err(go("fin.price", &["6000", "100", "margin"])));
    assert!(matches!(
        go("fin.price", &["6000", "10", "x"]),
        Err(CalcError::Usage(_))
    ));
}

#[test]
fn fin_payback_npv_irr_roi() {
    near(
        num(
            "fin.payback",
            &["1000", "400", "400", "400"],
            "payback_periods",
        ),
        2.5,
    );
    near(
        num("fin.payback", &["1000", "1500"], "payback_periods"),
        2.0 / 3.0,
    );
    let never = go("fin.payback", &["1000", "100", "100"]).unwrap();
    assert!(never.json["payback_periods"].is_null());
    // 500/1,1 + 500/1,21 + 500/1,331 - 1000 = 243,43
    let n = num("fin.npv", &["10", "-1000", "500", "500", "500"], "npv");
    assert!((n - 243.4261).abs() < 1e-3, "{n}");
    assert!(text("fin.npv", &["10", "-1000", "500", "500", "500"]).contains("layak (NPV > 0)"));
    assert!(text("fin.npv", &["10", "-1000", "100"]).contains("tidak layak"));
    let r = num("fin.irr", &["-1000", "500", "500", "500"], "irr");
    assert!((r - 0.2338).abs() < 1e-4, "{r}");
    near(num("fin.irr", &["-100", "110"], "irr"), 0.10);
    assert!(is_input_err(go("fin.irr", &["100", "200"])));
    near(num("fin.roi", &["1000000", "250000"], "roi"), 0.25);
}

#[test]
fn score_wsum_saw_ahp() {
    near(
        num(
            "score.wsum",
            &["0.2", "3", "0.3", "4", "0.5", "2"],
            "total_score",
        ),
        2.8,
    );
    assert!(text("score.wsum", &["0.5", "3", "0.3", "4"]).contains("peringatan"));
    assert!(matches!(
        go("score.wsum", &["0.5", "3", "0.5"]),
        Err(CalcError::Usage(_))
    ));
    let s = go("score.saw", &["80 70; 60 90", "0.6 0.4", "b b"]).unwrap();
    near(
        s.json["scores"][0].as_f64().unwrap(),
        0.6 + 0.4 * 70.0 / 90.0,
    );
    near(s.json["scores"][1].as_f64().unwrap(), 0.6 * 0.75 + 0.4);
    assert_eq!(s.json["ranking"][0], 1);
    // kolom biaya: nilai terkecil terbaik -> 60 jadi 1, 80 jadi 0,75
    let c = go("score.saw", &["80 70; 60 90", "1 0", "c b"]).unwrap();
    assert_eq!(c.json["ranking"][0], 2);
    assert!(is_input_err(go(
        "score.saw",
        &["80 70; 60 90", "0.6", "b b"]
    )));
    assert!(is_input_err(go(
        "score.saw",
        &["80 70; 60", "0.6 0.4", "b b"]
    )));
    assert!(is_input_err(go(
        "score.saw",
        &["80 0; 60 90", "0.6 0.4", "b b"]
    )));
    assert!(is_input_err(go(
        "score.saw",
        &["80 70; 60 90", "0.6 0.4", "b q"]
    )));
    let a = go("score.ahp", &["1 3 5; 1/3 1 2; 1/5 1/2 1"]).unwrap();
    let w: Vec<f64> = a.json["weights"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect();
    assert!(
        (w[0] - 0.6483).abs() < 2e-3
            && (w[1] - 0.2297).abs() < 2e-3
            && (w[2] - 0.1220).abs() < 2e-3,
        "{w:?}"
    );
    assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-9);
    assert!(a.json["cr"].as_f64().unwrap() < 0.01 && a.json["consistent"] == true);
    let bad = go("score.ahp", &["1 9 1/9; 1/9 1 9; 9 1/9 1"]).unwrap();
    assert!(bad.json["consistent"] == false, "{:?}", bad.json);
    near(num("score.ahp", &["1 3; 1/3 1"], "cr"), 0.0);
    assert!(is_input_err(go("score.ahp", &["1 2; 2 1"])));
    assert!(is_input_err(go("score.ahp", &["2 3; 1/3 1"])));
    assert!(is_input_err(go("score.ahp", &["1 2 3; 1/2 1 2"])));
}
