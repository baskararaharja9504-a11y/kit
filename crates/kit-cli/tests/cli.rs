use std::process::{Command, Output};

fn kit(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kit"))
        .args(args)
        .current_dir(std::env::temp_dir())
        .output()
        .expect("run kit")
}

fn stdout_lines(o: &Output) -> usize {
    String::from_utf8_lossy(&o.stdout).lines().count()
}

#[test]
fn doctor_is_within_budget() {
    let o = kit(&["doctor"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(stdout_lines(&o) <= 20);
    let s = String::from_utf8_lossy(&o.stdout);
    assert!(s.starts_with(&format!("kit {}", env!("CARGO_PKG_VERSION"))));
}

#[test]
fn doctor_json_is_valid() {
    let o = kit(&["doctor", "--json"]);
    assert_eq!(o.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("valid json");
    assert!(v["tools"].as_array().is_some_and(|a| a.len() >= 10));
    assert!(v["kit"].is_string());
}

#[test]
fn guide_is_within_budget() {
    let o = kit(&["guide"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(stdout_lines(&o) <= 40);
}

#[test]
fn no_args_prints_guide() {
    assert_eq!(kit(&[]).stdout, kit(&["guide"]).stdout);
}

#[test]
fn unknown_flag_exits_1() {
    assert_eq!(kit(&["--bogus"]).status.code(), Some(1));
}

#[test]
fn unknown_topic_exits_1() {
    assert_eq!(kit(&["guide", "nope"]).status.code(), Some(1));
}

#[test]
fn version_flag_works() {
    let o = kit(&["--version"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&o.stdout).starts_with("kit "));
}
