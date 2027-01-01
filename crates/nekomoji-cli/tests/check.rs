//! `nekomoji check` の `--font`(書体の名前の検査)。

use std::process::Command;

fn check(src: &str, extra: &[&str]) -> (i32, String) {
    let dir = std::env::temp_dir().join(format!("nekomoji-check-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{}.neko", extra.join("_").replace('-', "")));
    std::fs::write(&path, src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_nekomoji"))
        .arg("check")
        .arg(&path)
        .arg("--json")
        .args(extra)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8(out.stdout).unwrap(),
    )
}

#[test]
fn font_を渡さなければどの書体の名前も通す() {
    let (code, out) = check("[font maru]あ[/font]", &[]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn font_を渡すと一覧に無い書体の名前を位置つきのエラーにする() {
    let src = "あ\n[font hand]い[/font][font maru]う[/font]";
    let (code, out) = check(src, &["--font", "hand", "--font", "mono"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains(r#""code":"unknown_font""#), "{out}");
    assert!(out.contains(r#""line":2,"col":20"#), "{out}");
    assert!(out.contains(r#""error_count":1"#), "{out}");
}

#[test]
fn font_の後に名前が無ければ使い方の誤り() {
    let out = Command::new(env!("CARGO_BIN_EXE_nekomoji"))
        .args(["check", "x.neko", "--font"])
        .output()
        .unwrap();
    assert!(!out.status.success());
}
