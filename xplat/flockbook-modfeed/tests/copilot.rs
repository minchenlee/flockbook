//! End-to-end Copilot CLI test on a fake herdr-core: locate -> feed -> status -> growth splice.
#![cfg(unix)]

mod common;
use chrono::{Duration, TimeZone, Utc};
use common::{terminal, FakeHc};
use herdr_core::hc::{HcClient, HcSession};
use herdr_core::resolver::{Proc, ProcessSource, SessionResolver};
use herdr_core::PaneScreen;
use modfeedkit::protocol::JsonLines;
use modfeedkit::{feed, locate, status};
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

struct FixedProcs(Vec<Proc>);
impl ProcessSource for FixedProcs {
    fn processes(&self) -> Vec<Proc> {
        self.0.clone()
    }
    fn open_files(&self, _: &[i32]) -> Vec<String> {
        vec![]
    }
}

fn ev(id: &str, ts: &str, ty: &str, data: Value, extra: Option<(&str, Value)>) -> String {
    let mut o = json!({
        "type": ty,
        "data": data,
        "id": id,
        "timestamp": ts,
        "parentId": null
    });
    if let Some((k, v)) = extra {
        o[k] = v;
    }
    o.to_string()
}

#[test]
fn copilot_end_to_end_feed_status_and_growth() {
    let fake = FakeHc::start();
    fake.set_terminals(vec![terminal("t1", &["node", "/opt/homebrew/bin/copilot"], Some(500), Some("idle"), None)]);
    let hc = HcClient::new(HcSession::new(&fake.path), 10, 60);
    let ws = hc.snapshot().unwrap();

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let sid = "00000000-0000-4000-8000-000000000099";
    let sess = home.join(".copilot/session-state").join(sid);
    std::fs::create_dir_all(&sess).unwrap();

    let t0 = Utc.with_ymd_and_hms(2026, 11, 5, 10, 0, 0).unwrap();
    let events_path = sess.join("events.jsonl");
    let initial = vec![
        ev("e1", "2026-11-05T10:00:00.000Z", "session.start", json!({"sessionId": sid}), None),
        ev("e2", "2026-11-05T10:00:01.000Z", "user.message", json!({"content": "memory entry", "source": "memory"}), None),
        ev("e3", "2026-11-05T10:00:02.000Z", "user.message", json!({"content": "Inspect main.rs"}), None),
        ev("e4", "2026-11-05T10:00:03.000Z", "assistant.message", json!({"messageId": "m-sub", "content": "sub-agent chatter"}), Some(("agentId", json!("sub-1")))),
        ev("e5", "2026-11-05T10:00:04.000Z", "assistant.message", json!({"messageId": "m1", "content": "Checking now.", "model": "gpt-test"}), None),
        ev("e6", "2026-11-05T10:00:05.000Z", "tool.execution_start", json!({"toolCallId": "c1", "toolName": "bash", "arguments": {"command": "ls"}}), None),
        ev("e7", "2026-11-05T10:00:06.000Z", "tool.execution_complete", json!({"toolCallId": "c1", "success": true, "result": {"content": "main.rs"}}), None),
        ev("e8", "2026-11-05T10:00:07.000Z", "tool.execution_start", json!({"toolCallId": "c2", "toolName": "view", "arguments": {"path": "/w/missing.rs"}}), None),
        ev("e9", "2026-11-05T10:00:08.000Z", "tool.execution_complete", json!({"toolCallId": "c2", "success": false, "result": {"content": "not found"}}), None),
        ev("e10", "2026-11-05T10:00:09.000Z", "assistant.message", json!({"messageId": "m2", "content": "Done."}), None),
        ev("e11", "2026-11-05T10:00:10.000Z", "assistant.turn_end", json!({"turnId": "0"}), None),
    ];
    std::fs::write(&events_path, initial.join("\n") + "\n").unwrap();

    let lock_path = sess.join("inuse.501.lock");
    std::fs::write(&lock_path, "").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&lock_path)
        .unwrap()
        .set_modified(SystemTime::from(t0 + Duration::seconds(1)))
        .unwrap();

    let procs = FixedProcs(vec![
        Proc { pid: 500, ppid: 1, start: t0, line: "node /opt/homebrew/bin/copilot".into(), argv: vec![] },
        Proc { pid: 501, ppid: 500, start: t0 + Duration::seconds(1), line: "/opt/copilot/copilot".into(), argv: vec![] },
    ]);
    let mut resolver = SessionResolver::new(&fake.path).with_source(Box::new(procs));
    resolver.home = home.to_string_lossy().into_owned();

    let cache_path = dir.path().join("cache.json");
    let now_s = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
    let found = locate::find("t1", &ws, &mut resolver, Some(&cache_path), now_s).unwrap();
    assert_eq!(found.pane.agent.as_ref().map(|a| a.kind.as_str()), Some("copilot"));
    assert_eq!(found.path.as_deref(), Some(events_path.to_string_lossy().as_ref()));

    let mut out = JsonLines::new();
    let now = Utc.timestamp_opt(1_793_900_000, 0).unwrap();
    let s1 = feed::run(found.path.as_deref().map(Path::new), "copilot", None, None, false, &mut out, &now, &Utc).unwrap();
    assert!(out.lines[0].contains(r#""agent":"copilot""#), "log line has agent copilot: {}", out.lines[0]);

    let rows: Vec<Value> = out.lines.iter().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|v| v["type"] == "row").collect();
    let kinds: Vec<&str> = rows.iter().filter_map(|r| r["k"].as_str()).collect();
    assert_eq!(kinds, ["user", "assistant", "tools", "assistant", "footer"], "copilot rows: {rows:?}");
    assert_eq!(rows[0]["text"], "Inspect main.rs");
    assert!(!out.lines.iter().any(|l| l.contains("sub-agent chatter") || l.contains("memory entry")), "ignored lines absent");

    let chips = rows[2]["chips"].as_array().unwrap();
    let calls: Vec<&Value> = chips.iter().flat_map(|c| c["calls"].as_array().unwrap().iter()).collect();
    assert_eq!(calls.len(), 2);
    assert_eq!((calls[0]["name"].as_str(), calls[0]["error"].as_bool(), calls[0]["output"].as_str()), (Some("Bash"), Some(false), Some("main.rs")));
    assert_eq!((calls[1]["name"].as_str(), calls[1]["error"].as_bool(), calls[1]["output"].as_str()), (Some("Read"), Some(true), Some("not found")));

    let mut st_out = JsonLines::new();
    status::run("copilot", Some(&events_path), Path::new("/nonexistent/settings.json"), &mut st_out, SystemTime::now());
    let st: Value = serde_json::from_str(&st_out.lines[0]).unwrap();
    assert_eq!(st["type"], "status");
    assert_eq!(st["agent"], "copilot");

    // Growth: append lines -> splice.
    let mut f = std::fs::OpenOptions::new().append(true).open(&events_path).unwrap();
    writeln!(f, "{}", ev("e12", "2026-11-05T10:00:20.000Z", "user.message", json!({"content": "Next question"}), None)).unwrap();
    writeln!(f, "{}", ev("e13", "2026-11-05T10:00:22.000Z", "assistant.message", json!({"messageId": "m3", "content": "Answer."}), None)).unwrap();
    drop(f);

    let c1 = s1.as_ref().unwrap().cursor();
    let mut out2 = JsonLines::new();
    let _s2 = feed::run(Some(&events_path), "copilot", Some(&c1), s1.as_ref(), false, &mut out2, &now, &Utc).unwrap();
    let splice = out2.lines.iter().find(|l| l.contains(r#""type":"splice""#)).unwrap();
    assert!(splice.contains(r#""at":5"#) && splice.contains(r#""count":8"#), "growth splices at new rows: {splice}");
    let new_rows: Vec<Value> = out2.lines.iter().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|v| v["type"] == "row").collect();
    assert_eq!(new_rows.len(), 3, "user + assistant + footer");
    assert_eq!(new_rows[0]["text"], "Next question");
    assert_eq!(new_rows[1]["text"], "Answer.");
}
