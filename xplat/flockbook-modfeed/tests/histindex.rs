//! `history` with its index (`src/histindex.rs`) answers as it does without one, whatever happened to the logs since.
#![cfg(unix)]

use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

/// The built binary's answer without its last line (it holds how long it took). `app`: the Herdr home, where the
/// index is when it has a `flockbook` folder.
fn run(home: &Path, app: &str, args: &[&str]) -> Vec<Value> {
    let mut c = Command::new(env!("CARGO_BIN_EXE_flockbook-modfeed"));
    c.args(args).args(["--home", home.join(app).to_str().unwrap()]).env_clear().env("HOME", home).env("HC_SOCKET", "/nonexistent.sock");
    let out = c.output().unwrap();
    assert!(out.status.success(), "{args:?}: {} {}", out.status, String::from_utf8_lossy(&out.stderr));
    let mut v: Vec<Value> = String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(v.pop().unwrap()["type"], "end");
    v
}

fn index(home: &Path) {
    run(home, "app", &["history", "--index"]);
}

fn index_path(home: &Path) -> PathBuf {
    home.join("app/flockbook/history.idx")
}

/// The same answers with the index and without, for lists, searches and each log.
fn same(home: &Path, when: &str) {
    let mut asks: Vec<Vec<String>> = vec![vec![], vec!["--limit".into(), "3".into()], vec!["--folder".into(), "/w/p1".into()], vec!["--agent".into(), "codex".into()]];
    let queries = ["parser", "ÉCOLE", "搜尋", "搜", "i̇stanbul", "x", "zebra parser", "\"quoted\" word", "late-word", "/w/p2", "nowher", "pad pad", "out-only", "title-word"];
    asks.extend(queries.iter().map(|q| vec!["--query".to_string(), q.to_string()]));
    for a in &asks {
        let args: Vec<&str> = std::iter::once("history").chain(a.iter().map(String::as_str)).collect();
        assert_eq!(run(home, "app", &args), run(home, "none", &args), "{when}: {a:?}");
    }
    for log in logs(home) {
        for q in ["", "parser", "late-word", "搜尋"] {
            let args = ["history-show", "--path", log.to_str().unwrap(), "--query", q];
            assert_eq!(run(home, "app", &args), run(home, "none", &args), "{when}: {log:?} {q}");
        }
    }
}

fn logs(home: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(home.join(".claude/projects/-w")).unwrap().map(|e| e.unwrap().path()).collect();
    v.extend(std::fs::read_dir(home.join(".codex/sessions/2027/01/14")).unwrap().map(|e| e.unwrap().path()));
    v.sort();
    v
}

const WORDS: [&str; 8] = ["Parser", "école", "搜尋文字", "İstanbul", "a \"quoted\" word", "zebra", "x", "Привет"];

fn claude(i: usize, n: usize) -> Vec<Value> {
    let mut v = vec![];
    for k in 0..n {
        let (w, z) = (WORDS[(i + k) % 8], WORDS[(i * 3 + k * 5) % 8]);
        v.push(json!({"type": "user", "cwd": format!("/w/p{}", i % 4), "gitBranch": "main", "timestamp": "2027-01-15T08:00:00Z", "uuid": format!("u{k}"), "message": {"role": "user", "content": format!("{w} number {k} {}", "pad ".repeat(k % 7))}}));
        v.push(json!({"type": "assistant", "uuid": format!("a{k}"), "message": {"role": "assistant", "content": [{"type": "text", "text": format!("Look at {z}")}, {"type": "tool_use", "id": format!("c{k}"), "name": if k % 2 == 0 { "Bash" } else { "Edit" }, "input": {"command": "ls", "file_path": format!("/w/f{}", k % 3)}}]}}));
        v.push(json!({"type": "user", "uuid": format!("r{k}"), "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": format!("c{k}"), "content": "out-only text"}]}}));
    }
    v
}

fn codex(i: usize) -> Vec<Value> {
    vec![
        json!({"timestamp": "2027-01-14T08:00:00Z", "type": "session_meta", "payload": {"id": format!("0199aaaa-{i}"), "cwd": "/w/p1"}}),
        json!({"timestamp": "2027-01-14T08:00:02Z", "type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": format!("Write {}", WORDS[i % 8])}]}}),
        json!({"timestamp": "2027-01-14T08:00:03Z", "type": "response_item", "payload": {"type": "function_call", "name": "shell", "arguments": "{\"command\":[\"ls\"]}"}}),
        json!({"timestamp": "2027-01-14T08:00:04Z", "type": "response_item", "payload": {"type": "custom_tool_call", "name": "apply_patch", "input": "*** Update File: src/a.rs\n+x"}}),
    ]
}

/// Writes a log and gives it a change time of its own (`age` minutes ago), so the order of a list is one order.
fn write(p: &Path, text: &str, age: u64) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
    set_age(p, age);
}
fn set_age(p: &Path, age: u64) {
    std::fs::File::options().append(true).open(p).unwrap().set_modified(SystemTime::now() - Duration::from_secs(age * 60)).unwrap();
}
fn text(lines: &[Value]) -> String {
    lines.iter().map(|l| l.to_string() + "\n").collect()
}
fn log(home: &Path, i: usize) -> PathBuf {
    home.join(format!(".claude/projects/-w/{i:08}-aaaa.jsonl"))
}

fn home() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(t.path().join("app/flockbook")).unwrap();
    for i in 0..12 {
        write(&log(t.path(), i), &text(&claude(i, 1 + i * 2)), 100 + i as u64);
        write(&t.path().join(format!(".codex/sessions/2027/01/14/rollout-2027-01-14T08-00-00-0199aaaa-{i}.jsonl")), &text(&codex(i)), 200 + i as u64);
    }
    write(&log(t.path(), 90), &text(&[json!({"type": "user", "isSidechain": true, "cwd": "/w/p1", "message": {"role": "user", "content": "a side agent's parser"}})]), 5);
    t
}

#[test]
fn answers_are_the_same_with_and_without_the_index() {
    let t = home();
    let h = t.path();
    same(h, "no index yet");
    index(h);
    assert!(index_path(h).exists());
    same(h, "nothing changed");

    let add = |p: &Path, s: &str| std::fs::File::options().append(true).open(p).unwrap().write_all(s.as_bytes()).unwrap();
    let said = |s: &str| json!({"type": "assistant", "uuid": "z", "message": {"role": "assistant", "content": [{"type": "text", "text": s}]}}).to_string();
    // Grew; grew with a last line still being written; a last line with no newline; a new name.
    add(&log(h, 1), &(said("a late-word") + "\n"));
    add(&log(h, 2), "{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"late-wo");
    add(&log(h, 3), &said("a late-word at the end"));
    add(&log(h, 4), "{\"type\":\"custom-title\",\"customTitle\":\"title-word\"}\n");
    // Written anew: longer, shorter, and one of the same length.
    write(&log(h, 5), &text(&claude(2, 40)), 7);
    write(&log(h, 6), &text(&claude(7, 1)), 8);
    let was = std::fs::read_to_string(log(h, 7)).unwrap();
    write(&log(h, 7), &was.replace("zebra", "parse"), 9);
    // Only the middle written anew, the size as it was.
    let was = std::fs::read_to_string(log(h, 10)).unwrap();
    let mid = was.len() / 2 + was[was.len() / 2..].find("number").unwrap();
    write(&log(h, 10), &format!("{}nowher{}", &was[..mid], &was[mid + 6..]), 16);
    // New, gone, and empty.
    write(&log(h, 20), &text(&claude(3, 5)), 10);
    std::fs::remove_file(log(h, 8)).unwrap();
    write(&log(h, 9), "", 11);
    for (age, i) in [(12, 1), (13, 2), (14, 3), (15, 4)] {
        set_age(&log(h, i), age);
    }
    same(h, "logs changed, old index");
    index(h);
    same(h, "logs changed, new index");

    // The unfinished line ends.
    add(&log(h, 2), "rd late-word\"}]}}\n");
    set_age(&log(h, 2), 13);
    same(h, "a line ended");
}

#[test]
fn a_broken_index_is_not_used() {
    let t = home();
    let h = t.path();
    index(h);
    let whole = std::fs::read(index_path(h)).unwrap();
    // Held, so no new index is made while the broken one is looked at.
    let lock = std::fs::File::create(h.join("app/flockbook/history.lock")).unwrap();
    lock.lock().unwrap();
    for n in [0, 5, 31, 40, whole.len() - 1] {
        std::fs::write(index_path(h), &whole[..n]).unwrap();
        assert_eq!(run(h, "app", &["history", "--query", "zebra"]), run(h, "none", &["history", "--query", "zebra"]), "cut at {n}");
    }
    for at in [0, 9, 20, 100, 900] {
        let mut d = whole.clone();
        d[at] ^= 0x55;
        std::fs::write(index_path(h), &d).unwrap();
        assert_eq!(run(h, "app", &["history"]), run(h, "none", &["history"]), "byte {at}");
    }
}

#[test]
fn a_first_history_makes_the_index_by_itself() {
    let t = home();
    run(t.path(), "app", &["history"]);
    let made = (0..200).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        index_path(t.path()).exists()
    });
    assert!(made);
}

#[test]
fn the_index_holds_no_message_and_goes_when_history_is_off() {
    use std::os::unix::fs::PermissionsExt;
    let t = home();
    let h = t.path();
    index(h);
    let d = std::fs::read(index_path(h)).unwrap();
    assert!(!d.windows(7).any(|w| w == b"Look at"), "what the agent said is not in it");
    assert_eq!(std::fs::metadata(index_path(h)).unwrap().permissions().mode() & 0o777, 0o600);
    std::fs::write(h.join("app/flockbook/config.json"), "{\"history\":\"off\"}").unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_flockbook-modfeed"));
    let out = c.args(["history", "--home", h.join("app").to_str().unwrap()]).env_clear().env("HOME", h).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("history-off"), "{out:?}");
    assert!(!index_path(h).exists());
}

/// A search in parts (`--from`, `--scan`), as the mod asks: the parts together give the whole search.
#[test]
fn parts_with_the_index_give_the_whole_search() {
    let t = home();
    let h = t.path();
    let ids = |v: &[Value]| v.iter().filter(|l| l["type"] == "session").map(|l| l["path"].to_string()).collect::<Vec<_>>();
    let whole = ids(&run(h, "none", &["history", "--query", "parser", "--limit", "1000"]));
    assert!(whole.len() > 3);
    for app in ["none", "app"] {
        if app == "app" {
            index(h);
            // Some logs the index does not know: only these are counted by `--scan`.
            for i in 30..35 {
                write(&log(h, i), &text(&claude(i, 3)), 300 + i as u64);
            }
        }
        let whole = ids(&run(h, "none", &["history", "--query", "parser", "--limit", "1000"]));
        let (mut from, mut got, mut asks) = (0u64, vec![], 0);
        loop {
            let v = run(h, app, &["history", "--query", "parser", "--limit", "1000", "--from", &from.to_string(), "--scan", "3"]);
            got.extend(ids(&v));
            let end = v.last().unwrap();
            assert_eq!(end["type"], "scanned");
            asks += 1;
            let next = end["next"].as_u64().unwrap();
            if next >= end["total"].as_u64().unwrap() {
                break;
            }
            assert!(next > from);
            from = next;
        }
        assert_eq!(got, whole, "{app}");
        assert!(app == "none" || asks <= 3, "{asks} asks with the index");
    }
}
