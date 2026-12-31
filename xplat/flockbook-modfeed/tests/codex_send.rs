//! A message to Codex that herdr-core pasted but Codex did not take: the Enter after a long paste became one more line
//! of the draft, and hc answers `started: false`. The send says "sent" only when a turn began. It presses Enter once
//! more when the same draft is still in the box, and never pastes twice.
#![cfg(unix)]

mod common;
use common::{terminal, FakeHc, State};
use herdr_core::hc::{HcClient, HcSession};
use herdr_core::*;
use modfeedkit::{cards, locate};
use serde_json::{json, Value};
use std::sync::Arc;

const TEXT: &str = "Is there any way you could try to reproduce that so we can fix it?";

fn codex(turn: u64, state: &str) -> Value {
    let mut t = terminal("t1", &["codex"], Some(4242), Some(state), None);
    t["status"]["app"] = json!("codex");
    t["turn"] = json!(turn);
    t
}

/// Codex's screen with `rows` in its box. The shortcuts row is hidden while a draft is there.
fn screen(rows: &str) -> String {
    format!("• Ran ls\n\n{rows}\n\n  GPT-6.3 medium · ~/src/app\n")
}

/// The draft as Codex wraps it, with the empty row the lost Enter left.
fn draft() -> String {
    screen("› Is there any way you could try to reproduce\n  that so we can fix it?\n")
}

struct Case {
    fake: FakeHc,
    hc: HcClient,
    pane: Pane,
}

impl Case {
    /// Codex idle at turn 3 with an empty box. `after` changes the terminal when the paste arrives and gives hc's reply.
    fn new(after: impl Fn(&mut State) -> Value + Send + Sync + 'static) -> Case {
        let fake = FakeHc::start();
        fake.set_terminals(vec![codex(3, "idle")]);
        fake.set_screen("t1", &screen("› Ask Codex to do anything"));
        fake.on_send(Arc::new(move |_, _, st| after(st)));
        let hc = HcClient::new(HcSession::new(&fake.path), 10, 60);
        let pane = locate::pane(&hc.snapshot().unwrap(), "t1").unwrap().clone();
        assert_eq!(pane.agent.as_ref().map(|a| a.kind.as_str()), Some("codex"));
        Case { fake, hc, pane }
    }

    /// The result, how many pastes, and the keys pressed.
    fn send(&self) -> (String, usize, Vec<Vec<String>>) {
        let d = cards::send(&self.pane, &self.hc, TEXT, &[], None, None, None, None);
        (d.result.to_string(), self.fake.calls("terminal.send").len(), self.fake.keys())
    }
}

fn enter() -> Vec<Vec<String>> {
    vec![vec!["enter".to_string()]]
}

fn stalled(st: &mut State) -> Value {
    st.screens.insert("t1".into(), draft());
    json!({"turn": 3, "status": "idle", "started": false})
}

#[test]
fn a_draft_left_in_the_box_gets_one_more_enter() {
    let c = Case::new(stalled);
    c.fake.on_keys(Some(Arc::new(|_, _, st| {
        st.terminals = vec![codex(4, "working")];
        st.screens.insert("t1".into(), screen("› Ask Codex to do anything"));
    })));
    assert_eq!(c.send(), ("sent".into(), 1, enter()));
}

#[test]
fn a_draft_that_stays_is_not_sent() {
    let c = Case::new(stalled);
    assert_eq!(c.send(), ("failed".into(), 1, enter()), "one Enter, no second paste");
    // The next try does not paste after the draft.
    assert_eq!(c.send(), ("box_not_empty".into(), 1, enter()));
}

#[test]
fn no_key_goes_to_another_screen() {
    // Another draft in the box, a question, and another agent in the terminal.
    let other = Case::new(|st| {
        st.screens.insert("t1".into(), screen("› Is there any way\n"));
        json!({"turn": 3, "status": "idle", "started": false})
    });
    assert_eq!(other.send(), ("failed".into(), 1, vec![]));
    let asks = Case::new(|st| {
        st.screens.insert("t1".into(), format!("{}\n  1. Yes\n  2. No\n", draft()));
        json!({"turn": 3, "status": "idle", "started": false})
    });
    assert_eq!(asks.send(), ("failed".into(), 1, vec![]));
    let gone = Case::new(|st| {
        st.terminals = vec![terminal("t1", &["claude"], Some(5151), Some("idle"), None)];
        stalled(st)
    });
    assert_eq!(gone.send(), ("failed".into(), 1, vec![]));
}

#[test]
fn a_turn_that_began_late_is_sent() {
    let c = Case::new(|st| {
        st.terminals = vec![codex(4, "working")];
        json!({"turn": 3, "status": "idle", "started": false})
    });
    assert_eq!(c.send(), ("sent".into(), 1, vec![]));
}

#[test]
fn a_message_queued_while_codex_works_is_sent() {
    let c = Case::new(|_| json!({"turn": 3, "status": "working", "started": false}));
    assert_eq!(c.send(), ("sent".into(), 1, vec![]));
}

#[test]
fn a_message_in_the_history_of_a_working_codex_is_sent_at_once() {
    let c = Case::new(|st| {
        st.screens.insert("t1".into(), format!("› Is there any way you could try to reproduce\n  that so we can fix it?\n\n{}", screen("› Ask Codex to do anything")));
        json!({"turn": 3, "status": "working", "started": true})
    });
    let at = std::time::Instant::now();
    assert_eq!(c.send(), ("sent".into(), 1, vec![]));
    assert!(at.elapsed().as_millis() < 1200, "{:?}", at.elapsed());
}

/// Codex works at turn 3 and `rows` are in its box after the paste. `takes`: the Enter empties the box.
fn busy(rows: &'static str, takes: bool) -> Case {
    let c = Case::new(move |st| {
        st.terminals = vec![codex(3, "working")];
        st.screens.insert("t1".into(), screen(rows));
        json!({"turn": 3, "status": "working", "started": true})
    });
    if takes {
        c.fake.on_keys(Some(Arc::new(|_, _, st| {
            st.screens.insert("t1".into(), screen("› Ask Codex to do anything"));
        })));
    }
    c
}

#[test]
fn a_draft_left_while_codex_works_gets_one_more_enter() {
    let rows = "› Is there any way you could try to reproduce\n  that so we can fix it?\n";
    assert_eq!(busy(rows, true).send(), ("sent".into(), 1, enter()));
    assert_eq!(busy(rows, false).send(), ("failed".into(), 1, enter()), "it stays: not sent, and no second paste");
    assert_eq!(busy("› Is there any way", false).send(), ("failed".into(), 1, vec![]), "another text: no key");
}

/// hc's answer for a terminal whose program just started: nothing was typed (Codex 0.180.0's first seconds).
fn starting() -> Value {
    json!({"error": {"code": -32000, "message": "t1 is still starting: its output has not settled",
                     "data": {"kind": "unavailable", "hint": "nothing was typed; check hc read t1, then retry"}}})
}

#[test]
fn a_session_still_starting_gets_the_text_once_it_is_ready() {
    // The first `n` tries are refused; `then` changes the terminal at the first one.
    let run = |n: usize, then: fn(&mut State)| {
        let tries = std::sync::atomic::AtomicUsize::new(0);
        let c = Case::new(move |st| {
            if tries.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= n {
                return json!({"turn": 3, "status": "idle", "started": true});
            }
            then(st);
            starting()
        });
        c.send()
    };
    assert_eq!(run(2, |_| {}), ("sent".into(), 3, vec![]));
    // While it waits: a text typed in the terminal, or another agent there. Nothing more goes.
    let typed = |st: &mut State| {
        st.screens.insert("t1".into(), screen("› mine"));
    };
    assert_eq!(run(9, typed), ("box_not_empty".into(), 1, vec![]));
    let other = |st: &mut State| st.terminals = vec![terminal("t1", &["claude"], Some(1), Some("idle"), None)];
    assert_eq!(run(9, other), ("changed".into(), 1, vec![]));
}

#[test]
fn a_menu_in_place_of_the_box_gets_no_text() {
    let c = Case::new(|_| json!({"turn": 3, "status": "idle", "started": true}));
    c.fake.set_screen("t1", "  Switch to gpt-6-luna for lower credit usage?\n\n› 1. Switch\n  2. Keep current model\n\n  enter select · esc back\n");
    let d = cards::send(&c.pane, &c.hc, TEXT, &[], None, None, None, None);
    assert_eq!((d.result.as_str(), d.message.as_deref()), ("box_not_empty", Some(cards::MENU_OPEN)));
    assert!(c.fake.calls("terminal.send").is_empty() && c.fake.keys().is_empty());
}

#[test]
fn another_refusal_is_not_tried_again() {
    let c = Case::new(|_| json!({"error": {"code": -32000, "message": "box is not connected", "data": {"kind": "unavailable"}}}));
    assert_eq!(c.send(), ("failed".into(), 1, vec![]));
}

#[test]
fn a_core_that_does_not_say_is_trusted_as_before() {
    let c = Case::new(|_| json!({"turn": 3, "status": "idle"}));
    assert_eq!(c.send(), ("sent".into(), 1, vec![]));
}

#[test]
fn a_command_that_starts_no_turn_is_sent() {
    // "/status" and "!ls" run in Codex without a turn, and "/quit" ends it: hc says `started: false` for each.
    let run = |text: &str, after: fn(&mut State)| {
        let c = Case::new(move |st| {
            after(st);
            json!({"turn": 3, "status": "idle", "started": false})
        });
        let d = cards::send(&c.pane, &c.hc, text, &[], None, None, None, None);
        (d.result.to_string(), c.fake.calls("terminal.send").len(), c.fake.keys())
    };
    assert_eq!(run("/status", |_| {}), ("sent".into(), 1, vec![]));
    assert_eq!(run("!ls", |_| {}), ("sent".into(), 1, vec![]));
    assert_eq!(run("/quit", |st| st.terminals.clear()), ("sent".into(), 1, vec![]));
    // Still in the box: not sent, and no Enter, which could pick another command from Codex's list.
    let left = |st: &mut State| {
        st.screens.insert("t1".into(), screen("› /status"));
    };
    assert_eq!(run("/status", left), ("failed".into(), 1, vec![]));
    // "/clear": a new session, with Codex's moving dots over its empty box.
    let dots = |st: &mut State| {
        st.screens.insert("t1".into(), "  ⠈     ⢀     ⠁\n›⠁Ask Codex to do anything⡀   ⠂\n     ⢀    ⠠\n  GPT-6.3 · Context 100% left\n".into());
    };
    assert_eq!(run("/clear", dots), ("sent".into(), 1, vec![]));
}
