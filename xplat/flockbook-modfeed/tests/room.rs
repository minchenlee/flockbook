//! A chat message while something is typed in the agent's terminal: the text there is set aside, the message goes alone,
//! and the text comes back (`room`). Screens as Claude Code 2.1.358 draws them.
#![cfg(unix)]

mod common;
use common::{claude, FakeHc, State};
use serde_json::{json, Value};
use std::process::Command;
use std::sync::Arc;

/// Claude Code's box: its mark ("❯", or "!" in shell mode), its text, and the one it has set aside.
fn draw(g: &mut State, mark: &str, text: &str, aside: Option<&str>) {
    let rule = "─".repeat(60);
    let note = if aside.is_some() { "◐ medium · /effort · draft stashed" } else { "◐ medium · /effort" };
    g.screens.insert("t1".into(), format!("● Done.\n\n                    {note}\n{rule}\n{mark}\u{a0}{text}\n{rule}\n  Haiku 5.5\n"));
    g.docs.insert("box".into(), json!({"mark": mark, "text": text, "aside": aside}));
}
fn now(g: &State) -> (String, String, Option<String>) {
    let b = &g.docs["box"];
    let s = |k: &str| b[k].as_str().map(String::from);
    (s("mark").unwrap(), s("text").unwrap(), s("aside"))
}

/// A Claude Code whose keys do what they did there. Returns the core; `went`: each message as the agent got it.
fn start(mark: &str, text: &str, aside: Option<&str>) -> FakeHc {
    let fake = FakeHc::start();
    fake.set_terminals(vec![claude("t1", "idle", "idle")]);
    let mut g = fake.state.lock().unwrap();
    draw(&mut g, mark, text, aside);
    g.on_keys = Some(Arc::new(|_, keys, g| {
        let (mark, text, aside) = now(g);
        match (keys[0].as_str(), text.is_empty(), aside) {
            ("ctrl+s", false, _) => draw(g, "❯", "", Some(&format!("{mark} {text}"))),
            ("ctrl+s", true, Some(a)) => draw(g, &a[..a.find(' ').unwrap()], &a[a.find(' ').unwrap() + 1..], None),
            ("ctrl+u", _, a) => draw(g, &mark, "", a.as_deref()),
            _ => {}
        }
    }));
    g.on_send = Some(Arc::new(|_, sent, g| {
        let (mark, text, aside) = now(g);
        g.docs.insert("got".into(), json!(format!("{}{text}{sent}", if mark == "!" { "!" } else { "" })));
        // A text from shell mode stays set aside.
        match aside.as_deref() {
            Some(a) if a.starts_with("❯ ") => draw(g, "❯", &a["❯ ".len()..], None),
            a => draw(g, "❯", "", a),
        }
        json!({"turn": 0, "status": "idle", "started": true})
    }));
    drop(g);
    fake
}
fn send(fake: &FakeHc) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_flockbook-modfeed"))
        .args(["send", "--terminal", "t1", "--text", "hello"])
        .env_clear()
        .env("HC_SOCKET", &fake.path)
        .env("HOME", "/nonexistent-home")
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str::<Value>(l).unwrap()).find(|l| l["type"] == "done").unwrap()
}
fn keys(fake: &FakeHc) -> Vec<String> {
    fake.calls("terminal.keys").iter().map(|k| k["keys"][0].as_str().unwrap().to_string()).collect()
}
fn end(fake: &FakeHc) -> (Value, (String, String, Option<String>)) {
    let g = fake.state.lock().unwrap();
    (g.docs.get("got").cloned().unwrap_or(Value::Null), now(&g))
}
fn holds(mark: &str, text: &str, aside: Option<&str>) -> (String, String, Option<String>) {
    (mark.into(), text.into(), aside.map(String::from))
}

#[test]
fn a_draft_is_set_aside_and_comes_back() {
    let fake = start("❯", "my own draft", None);
    assert_eq!(send(&fake)["result"], "sent");
    assert_eq!(end(&fake), (json!("hello"), holds("❯", "my own draft", None)));
    assert_eq!(keys(&fake), ["ctrl+s", "ctrl+u"], "Claude Code put it back itself");
}

#[test]
fn a_shell_draft_is_put_back_here() {
    let fake = start("!", "echo hi", None);
    assert_eq!(send(&fake)["result"], "sent");
    assert_eq!(end(&fake), (json!("hello"), holds("!", "echo hi", None)), "the message did not run in the shell");
    assert_eq!(keys(&fake), ["ctrl+s", "ctrl+u", "ctrl+s"]);
}

#[test]
fn a_second_draft_never_replaces_the_first() {
    let fake = start("❯", "draft B", Some("❯ draft A"));
    let d = send(&fake);
    assert_eq!(d["result"], "box_not_empty");
    assert!(d["message"].as_str().unwrap().contains("another text set aside"), "{d}");
    assert_eq!(end(&fake), (Value::Null, holds("❯", "draft B", Some("❯ draft A"))));
    assert!(keys(&fake).is_empty());
}

#[test]
fn an_empty_box_is_told_to_the_core_first() {
    let fake = start("❯", "", None);
    assert_eq!(send(&fake)["result"], "sent");
    assert_eq!(keys(&fake), ["ctrl+a", "ctrl+s", "ctrl+u"]);
    // One the person set aside themselves: Claude Code gives it back with this message.
    let fake = start("❯", "", Some("❯ mine"));
    assert_eq!(send(&fake)["result"], "sent");
    assert_eq!(end(&fake), (json!("hello"), holds("❯", "mine", None)));
    assert_eq!(keys(&fake), ["ctrl+a", "ctrl+u"], "a Ctrl+S would bring it into the box");
}

#[test]
fn a_draft_not_drawn_yet_is_set_aside_too() {
    let fake = start("❯", "my own draft", None);
    {
        // Claude Code has the keys, the screen does not show them.
        let mut g = fake.state.lock().unwrap();
        let shown = g.screens["t1"].replace("my own draft", "");
        g.screens.insert("t1".into(), shown);
    }
    assert_eq!(send(&fake)["result"], "sent");
    assert_eq!(end(&fake), (json!("hello"), holds("❯", "my own draft", None)));
    assert_eq!(keys(&fake), ["ctrl+a", "ctrl+s", "ctrl+u"]);
}

#[test]
fn typing_that_starts_meanwhile_is_set_aside_too() {
    let fake = start("❯", "", None);
    {
        let mut g = fake.state.lock().unwrap();
        let old = g.on_keys.clone().unwrap();
        g.on_keys = Some(Arc::new(move |a, k, g| if k[0] == "ctrl+a" { draw(g, "❯", "just typed", None) } else { old(a, k, g) }));
    }
    assert_eq!(send(&fake)["result"], "sent");
    assert_eq!(end(&fake), (json!("hello"), holds("❯", "just typed", None)));
}

#[test]
fn a_send_that_fails_gives_the_draft_back() {
    let fake = start("❯", "my own draft", None);
    fake.state.lock().unwrap().on_send = Some(Arc::new(|_, _, _| Value::Null));
    // The reply has no turn: taken as sent, but Claude Code got nothing.
    send(&fake);
    assert_eq!(end(&fake).1, holds("❯", "my own draft", None));
}

/// A wide terminal: Claude Code's companion stands beside the box, on its rules and its row.
#[test]
fn a_companion_beside_the_box() {
    fn beside(g: &mut State) {
        let (mark, text, aside) = now(g);
        let (rule, note) = ("─".repeat(60), if aside.is_some() { "draft stashed" } else { "" });
        let row = format!("{mark}\u{a0}{}", if text.is_empty() { "Try \"fix it\"" } else { &text });
        g.screens.insert("t1".into(), format!("● Done.\n\n{note:>58}\n{rule}    [___]\n{row:<62}n  ____  n\n{rule}  | |✦  ✦| |\n{:<62}|_|    |_|\n", "  Haiku 5.5"));
    }
    for text in ["my own draft", ""] {
        let fake = start("❯", text, None);
        {
            let mut g = fake.state.lock().unwrap();
            beside(&mut g);
            let old = g.on_keys.clone().unwrap();
            g.on_keys = Some(Arc::new(move |a, k, g| {
                old(a, k, g);
                beside(g);
            }));
        }
        assert_eq!(send(&fake)["result"], "sent");
        assert_eq!(end(&fake), (json!("hello"), holds("❯", text, None)));
        assert_eq!(keys(&fake).last().unwrap(), "ctrl+u", "the box was found");
    }
}
