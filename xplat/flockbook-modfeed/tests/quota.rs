//! `quota`: the built binary, on a home with Claude Code status line records and Codex rollout logs.
#![cfg(unix)]

use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn run(home: &Path, app: &Path, extra: &[(&str, &str)]) -> Vec<Value> {
    let mut c = Command::new(env!("CARGO_BIN_EXE_flockbook-modfeed"));
    c.args(["quota", "--home", app.to_str().unwrap()]).env_clear().env("HOME", home).env("HC_SOCKET", "/nonexistent.sock");
    for (k, v) in extra {
        c.env(k, v);
    }
    let out = c.output().unwrap();
    assert!(out.status.success(), "exit code 0 always");
    String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64
}

fn write(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn quota<'a>(v: &'a [Value], agent: &str) -> Option<&'a Value> {
    v.iter().find(|l| l["type"] == "quota" && l["agent"] == agent)
}

#[test]
fn nothing_installed_gives_no_lines() {
    let t = tempfile::tempdir().unwrap();
    let v = run(t.path(), &t.path().join("app"), &[]);
    assert_eq!(v[0]["cmd"], "quota");
    assert_eq!(v.len(), 2, "a header and an end: {v:?}");
    assert_eq!(v[1]["ok"], true);
}

#[test]
fn claude_code_without_and_with_the_wrapper() {
    let t = tempfile::tempdir().unwrap();
    let (home, app) = (t.path(), t.path().join("app"));
    write(&home.join(".claude/settings.json"), r#"{"statusLine":{"type":"command","command":"my-own-line"}}"#);
    let v = run(home, &app, &[]);
    assert_eq!(quota(&v, "claude").unwrap()["why"], "statusline-off", "{v:?}");
    assert!(quota(&v, "codex").is_none(), "no ~/.codex/sessions: Codex is not on this computer");

    let dir = home.join("lines");
    write(&home.join(".claude/settings.json"), &json!({"statusLine": {"type": "command", "command": format!("flockbook-statusline --dir '{}'", dir.display())}}).to_string());
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(quota(&run(home, &app, &[]), "claude").unwrap()["why"], "no-reading");

    let n = now();
    write(&dir.join("s1.json"), &json!({"session_id": "s1", "rate_limits": {"five_hour": {"used_percentage": 85.2, "resets_at": n + 2 * 3600 + 30}, "seven_day": {"used_percentage": 19, "resets_at": n + 4 * 86_400 + 30}}}).to_string());
    let v = run(home, &app, &[]);
    let q = quota(&v, "claude").unwrap();
    assert_eq!((q["source"].as_str(), q["tightest"].as_i64()), (Some("statusline"), Some(300)), "{q}");
    let w = q["windows"].as_array().unwrap();
    assert_eq!(w.len(), 2);
    assert_eq!((w[0]["label"].as_str(), w[0]["left"].as_i64(), w[0]["level"].as_i64(), w[0]["resets_in"].as_str()), (Some("5h"), Some(15), Some(20), Some("2h")), "{q}");
    assert_eq!((w[1]["label"].as_str(), w[1]["left"].as_i64(), w[1]["level"].as_i64(), w[1]["resets_in"].as_str()), (Some("7d"), Some(81), None, Some("4d")), "{q}");
    assert!(q["age"].as_i64().unwrap() <= 5);

    // Another config folder is another account: its own settings, its own records.
    let other = home.join("work");
    write(&other.join("settings.json"), "{}");
    assert_eq!(quota(&run(home, &app, &[("CLAUDE_CONFIG_DIR", other.to_str().unwrap())]), "claude").unwrap()["why"], "statusline-off");
}

#[test]
fn codex_from_its_rollout_logs() {
    let t = tempfile::tempdir().unwrap();
    let (home, app) = (t.path(), t.path().join("app"));
    std::fs::create_dir_all(home.join(".codex/sessions")).unwrap();
    assert_eq!(quota(&run(home, &app, &[]), "codex").unwrap()["why"], "no-reading");
    let n = now();
    let line = json!({"timestamp": "2020-01-01T00:00:00Z", "type": "event_msg", "payload": {"type": "token_count", "rate_limits": {"limit_id": "codex",
        "primary": {"used_percent": 96.0, "window_minutes": 300, "resets_at": n + 600}, "secondary": {"used_percent": 30.0, "window_minutes": 10080, "resets_at": n + 86_400 + 60}}}});
    write(&home.join(".codex/sessions/2026/12/12/rollout-x.jsonl"), &format!("{{\"type\":\"session_meta\"}}\n{line}\n"));
    let v = run(home, &app, &[]);
    let q = quota(&v, "codex").unwrap();
    let w = q["windows"].as_array().unwrap();
    assert_eq!((q["source"].as_str(), w[0]["left"].as_i64(), w[0]["level"].as_i64(), w[1]["left"].as_i64(), w[1]["resets_in"].as_str()), (Some("rollout"), Some(4), Some(5), Some(70), Some("1d")), "{q}");
    assert!(quota(&v, "claude").is_none(), "no ~/.claude: Claude Code is not on this computer");
}

#[test]
fn off_in_the_settings_reads_nothing() {
    let t = tempfile::tempdir().unwrap();
    let (home, app) = (t.path(), t.path().join("app"));
    std::fs::create_dir_all(home.join(".codex/sessions")).unwrap();
    write(&app.join("flockbook/config.json"), r#"{"quota": "off"}"#);
    let v = run(home, &app, &[]);
    assert_eq!((v[1]["type"].as_str(), v[1]["code"].as_str()), (Some("error"), Some("quota-off")), "{v:?}");
    assert!(quota(&v, "codex").is_none());
}
