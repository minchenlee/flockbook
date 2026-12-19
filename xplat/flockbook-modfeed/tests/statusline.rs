//! `statusline on|off`: the built binary on a temp home. On puts the wrapper in Claude Code's settings and keeps the
//! person's own line; the wrapper then shows their line unchanged and saves what `quota` reads; Off puts it back.
#![cfg(unix)]

use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn helper(home: &Path, args: &[&str]) -> Vec<Value> {
    let app = home.join("app");
    let out = Command::new(env!("CARGO_BIN_EXE_flockbook-modfeed"))
        .args(args)
        .args(["--home", app.to_str().unwrap()])
        .env_clear()
        .env("HOME", home)
        .env("HC_SOCKET", "/nonexistent.sock")
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn line<'a>(v: &'a [Value], t: &str) -> &'a Value {
    v.iter().find(|l| l["type"] == t).unwrap_or_else(|| panic!("no {t} line in {v:?}"))
}

fn settings(home: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(home.join(".claude/settings.json")).unwrap()).unwrap()
}

#[test]
fn on_wrapper_quota_off() {
    let t = tempfile::tempdir().unwrap();
    let home = t.path();
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    std::fs::write(home.join(".claude/settings.json"), r#"{"model": "opus", "statusLine": {"type": "command", "command": "printf 'my line'", "padding": 1}}"#).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(home.join(".claude/settings.json"), std::fs::Permissions::from_mode(0o640)).unwrap();

    let v = helper(home, &["statusline", "state"]);
    assert_eq!(line(&v, "statusline")["state"], "off");
    let q = helper(home, &["quota"]);
    assert_eq!(line(&q, "quota")["why"], "statusline-off");

    let v = helper(home, &["statusline", "on"]);
    let s = line(&v, "statusline");
    assert_eq!(s["state"], "on", "{v:?}");
    let backup = s["backup"].as_str().expect("a backup of the old file");
    assert!(backup.contains("settings.json.flockbook-statusline-"), "{backup}");
    let now = settings(home);
    let cmd = now["statusLine"]["command"].as_str().unwrap().to_string();
    assert!(cmd.contains("/.config/flockbook/statusline/flockbook-statusline' --dir '"), "{cmd}");
    assert_eq!((now["statusLine"]["padding"].clone(), now["model"].clone()), (json!(1), json!("opus")), "their other keys stay");
    let mode = std::fs::metadata(home.join(".claude/settings.json")).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o640, "the file's mode is kept");
    let wrapper = home.join(".config/flockbook/statusline/flockbook-statusline");
    assert_eq!(std::fs::metadata(&wrapper).unwrap().permissions().mode() & 0o777, 0o700);
    // On again: nothing to change.
    assert_eq!(line(&helper(home, &["statusline", "on"]), "statusline")["backup"], Value::Null);

    // Claude Code runs it: their line shows unchanged, and the input is saved for `quota`.
    let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    let input = json!({"session_id": "abc-1", "rate_limits": {"five_hour": {"used_percentage": 40, "resets_at": n + 3600}, "seven_day": {"used_percentage": 10, "resets_at": n + 86_400}}});
    let mut child = Command::new("/bin/sh").arg("-c").arg(&cmd).env_clear().env("PATH", "/usr/bin:/bin").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input.to_string().as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "my line");
    let q = helper(home, &["quota"]);
    let c = line(&q, "quota");
    assert_eq!(c["source"], "statusline", "{q:?}");
    assert_eq!(c["windows"][0]["left"], 60);

    // Off: their line back, the kept copy gone.
    let v = helper(home, &["statusline", "off"]);
    assert_eq!(line(&v, "statusline")["state"], "off", "{v:?}");
    assert_eq!(settings(home)["statusLine"], json!({"type": "command", "command": "printf 'my line'", "padding": 1}));
    assert!(!home.join(".config/flockbook/statusline/lines/.original").exists());
}

#[test]
fn no_settings_file_and_the_mac_apps_wrapper() {
    let t = tempfile::tempdir().unwrap();
    let home = t.path();
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    let v = helper(home, &["statusline", "on"]);
    assert_eq!(line(&v, "statusline")["state"], "on", "{v:?}");
    assert_eq!(line(&v, "statusline")["backup"], Value::Null, "no file before: no backup");
    let v = helper(home, &["statusline", "off"]);
    assert_eq!(line(&v, "statusline")["state"], "off");
    assert!(settings(home).get("statusLine").is_none(), "none before: none after");

    // The Mac app's wrapper is in: left alone, and said so.
    std::fs::write(home.join(".claude/settings.json"), r#"{"statusLine": {"type": "command", "command": "'/Applications/Flockbook.app/Contents/MacOS/flockbook-statusline' --dir '/x'"}}"#).unwrap();
    assert_eq!(line(&helper(home, &["statusline", "state"]), "statusline")["state"], "elsewhere");
    let v = helper(home, &["statusline", "on"]);
    assert!(line(&v, "error")["message"].as_str().unwrap().contains("another copy of Flockbook"), "{v:?}");
}
