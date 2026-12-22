//! `interrupt`: one Escape, only to the agent the chat showed, and only while it works.
#![cfg(unix)]

mod common;
use common::{claude, terminal, FakeHc};
use herdr_core::hc::{HcClient, HcSession};
use herdr_core::PaneScreen;
use modfeedkit::{interrupt, locate};
use std::path::Path;

fn stop(fake: &FakeHc, seen: Vec<serde_json::Value>, now: Vec<serde_json::Value>, kind: Option<&str>, path: Option<&str>) -> String {
    let hc = HcClient::new(HcSession::new(&fake.path), 10, 60);
    fake.set_terminals(seen);
    let pane = locate::pane(&hc.snapshot().unwrap(), "t1").unwrap().clone();
    fake.set_terminals(now);
    interrupt::run(&pane, &hc, Some(Path::new("/l/a.jsonl")), kind, path).result
}

#[test]
fn a_working_agent_gets_one_escape() {
    let fake = FakeHc::start();
    let t = || vec![claude("t1", "working", "")];
    assert_eq!(stop(&fake, t(), t(), Some("claude"), Some("/l/a.jsonl")), "sent");
    assert_eq!(fake.keys(), vec![vec!["esc".to_string()]]);
}

#[test]
fn nothing_goes_out_otherwise() {
    let fake = FakeHc::start();
    let on = |s: &str| vec![claude("t1", s, "permission")];
    assert_eq!(stop(&fake, on("idle"), on("idle"), None, None), "not-working");
    assert_eq!(stop(&fake, on("blocked"), on("blocked"), None, None), "not-working", "Escape would deny the prompt");
    assert_eq!(stop(&fake, on("working"), on("blocked"), None, None), "not-working", "a prompt opened since the look");
    assert_eq!(stop(&fake, on("working"), on("working"), Some("codex"), None), "changed");
    assert_eq!(stop(&fake, on("working"), on("working"), Some("claude"), Some("/l/b.jsonl")), "changed", "another conversation");
    let other = vec![terminal("t1", &["claude"], Some(9), Some("working"), None)];
    assert_eq!(stop(&fake, on("working"), other, None, None), "changed", "another process");
    let grok = || vec![terminal("t1", &["grok"], Some(7), Some("working"), None)];
    assert_eq!(stop(&fake, grok(), grok(), None, None), "unsupported");
    assert!(fake.keys().is_empty(), "{:?}", fake.keys());
}
