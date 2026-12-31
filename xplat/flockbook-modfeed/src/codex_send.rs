//! The composer's send to Codex, checked. herdr-core pastes the text and presses Enter; after a long paste Codex can
//! take that Enter as one more line of the draft. hc then says `started: false`. When the same draft is still in the
//! box, Enter goes once more. The text is never pasted twice, and "sent" means a turn began (a command starts none: it must have left the box). A working Codex loses the
//! Enter the same way, and there hc cannot tell (`started: true` or nothing): the box is watched instead.

use crate::cards::{gate, Done};
use herdr_core::{hc::HcClient, keygate, AgentStatus, HerdrError, Pane, PaneScreen};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// Codex says idle again a moment after the paste.
const SETTLE: Duration = Duration::from_millis(150);
/// Between the two looks at the draft: Codex still drawing, or somebody typing, shows here.
const LOOK_AGAIN: Duration = Duration::from_millis(180);
/// A working Codex draws a paste late, about 1.4 ms per character: its box is watched this long for the draft. The
/// caller waits 30 s at most.
fn busy_limit(text: &str) -> Duration {
    Duration::from_millis((1500 + text.chars().count() as u64 * 5 / 2).min(18_000))
}
/// How long a turn may take to show after the second Enter.
const TURN_POLLS: u32 = 8;
const TURN_POLL: Duration = Duration::from_millis(100);

pub fn send(client: &HcClient, pane: &Pane, text: &str) -> Done {
    let sent = || Done::new("sent", None);
    let before = client.visible_text(&pane.id).map_or(0, |s| in_history(&s, text));
    let reply = match client.send_report(text, &pane.id) {
        Ok(r) => r,
        Err(HerdrError::Timeout(_)) => return Done::new("unconfirmed", Some("no answer in time; the text may still arrive")),
        Err(e) if e.still_starting() => return crate::cards::starting(),
        Err(_) => return Done::new("failed", Some("herdr-core did not take the text")),
    };
    if reply["status"] == "working" {
        return busy(client, pane, text, before);
    }
    // An older core does not say.
    if reply["started"] != false {
        return sent();
    }
    let Some(turn) = reply["turn"].as_u64() else { return doubt("herdr-core gave no turn") };
    std::thread::sleep(SETTLE);
    let now = codex(client, pane);
    // Codex's commands ("/status") and shell commands ("!ls") start no turn, and "/quit" ends it. Only one that is
    // still in the box was not taken. No Enter for it: on "/…" that picks from Codex's list.
    if text.trim_start().starts_with(['/', '!']) {
        let stays = now.is_some() && client.visible_text(&pane.id).is_ok_and(|s| crate::queue::box_has_text("codex", &s) == Some(true));
        return if stays { doubt("the text is still in its box") } else { sent() };
    }
    let Some(now) = now else { return doubt("the terminal changed") };
    if began(&now, turn) {
        return sent();
    }
    if !idle(&now, turn) || !matches!(reply["status"].as_str(), Some("idle" | "done" | "error")) {
        return doubt("Codex is not idle");
    }
    let left = |screen: &str| left_in_box(screen, text);
    if !client.visible_text(&pane.id).is_ok_and(|s| left(&s)) {
        return doubt("the text was not found in its box");
    }
    std::thread::sleep(LOOK_AGAIN);
    // Everything again right before the key: the turn, the agent, and the draft.
    let still = codex(client, pane).is_some_and(|t| idle(&t, turn))
        && keygate::passes(client, Some(&gate(pane)), &pane.id, Some(&left), Some(&|a| a.status == AgentStatus::Idle));
    if !still {
        return doubt("the terminal changed");
    }
    if client.send_named_keys(&["Enter".into()], &pane.id).is_err() {
        return doubt("Enter was not confirmed");
    }
    for _ in 0..TURN_POLLS {
        std::thread::sleep(TURN_POLL);
        let Some(t) = codex(client, pane) else { break };
        if began(&t, turn) || t["status"]["state"] == "working" {
            return sent();
        }
    }
    doubt("no turn began")
}

/// Codex works: it takes the text into the running turn and no new turn tells. The screen tells: the text is one more
/// row of its history (`before`: how many there were). The same draft in two looks lost its Enter and gets one more.
/// Any text still in the box at the end was not taken.
fn busy(client: &HcClient, pane: &Pane, text: &str, before: usize) -> Done {
    let left = |screen: &str| left_in_box(screen, text);
    let mut until = Instant::now() + busy_limit(text);
    let (mut seen, mut pressed) = (false, false);
    let mut in_box = None;
    while Instant::now() < until {
        std::thread::sleep(LOOK_AGAIN);
        let Ok(s) = client.visible_text(&pane.id) else { continue };
        in_box = crate::queue::box_has_text("codex", &s);
        if in_box == Some(false) && (pressed || in_history(&s, text) > before) {
            return Done::new("sent", None);
        }
        if pressed || !left(&s) {
            seen = false;
        } else if !seen {
            seen = true;
        } else {
            let awake = |a: &herdr_core::Agent| matches!(a.status, AgentStatus::Working | AgentStatus::Idle);
            if !keygate::passes(client, Some(&gate(pane)), &pane.id, Some(&left), Some(&awake)) {
                return doubt("the terminal changed");
            }
            if client.send_named_keys(&["Enter".into()], &pane.id).is_err() {
                return doubt("Enter was not confirmed");
            }
            pressed = true;
            until = Instant::now() + Duration::from_secs(2);
        }
    }
    if in_box == Some(true) {
        doubt("the text is still in its box")
    } else {
        Done::new("sent", None)
    }
}

/// Rows of Codex's history that begin as `text` does. The last "› " row is the box.
fn in_history(screen: &str, text: &str) -> usize {
    let screen = &still(screen, text);
    let head: String = text.trim_start().lines().next().unwrap_or("").chars().take(20).collect();
    let rows: Vec<&str> = screen.lines().filter_map(|l| l.strip_prefix("› ")).collect();
    let old = rows.split_last().map_or(&[][..], |(_, old)| old);
    if head.trim().is_empty() { 0 } else { old.iter().filter(|r| r.starts_with(head.trim_end())).count() }
}

/// The screen without Codex's moving dots, unless the message has such characters itself.
fn still(screen: &str, text: &str) -> String {
    let clean = crate::queue::without_dots(text);
    if clean == text { crate::queue::without_dots(screen) } else { screen.to_string() }
}

/// Not "unconfirmed": the clients take that as sent and drop the text.
fn doubt(why: &str) -> Done {
    Done::new("failed", Some(&format!("Codex may not have taken the message ({why}). Look at its terminal before you send it again.")))
}

/// The terminal now, while Codex still runs in it.
fn codex(client: &HcClient, pane: &Pane) -> Option<Value> {
    let t = client.call("terminal.get", json!({"terminal": pane.terminal_id}), None).ok()?;
    (t["address"] == pane.terminal_id && t["state"] == "live" && t["status"]["app"] == "codex").then_some(t)
}

fn began(t: &Value, turn: u64) -> bool {
    t["turn"].as_u64().is_some_and(|n| n > turn)
}

fn idle(t: &Value, turn: u64) -> bool {
    t["turn"] == turn && t["status"]["state"] == "idle"
}

/// All of `text` in Codex's box, then the empty row the lost Enter made, then the status row (model · folder). Codex
/// hides its shortcuts row while a draft is there. Part of the text, other spacing, or anything under it: false.
fn left_in_box(screen: &str, text: &str) -> bool {
    // An Enter on "/…" picks from Codex's command list.
    if text.trim().is_empty() || text.starts_with('/') || text == crate::queue::CODEX_PLACEHOLDER {
        return false;
    }
    let screen = still(screen, text);
    let lines: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let Some(top) = lines.iter().rposition(|l| l.starts_with("› ")) else { return false };
    // A long paste is one short row. Its count has the lost Enter too (CRLF or LF).
    if let Some(n) = lines[top].strip_prefix("› [Pasted Content ").and_then(|l| l.strip_suffix(" chars]")).and_then(|n| n.parse::<usize>().ok()) {
        let len = text.chars().count();
        return (len..=len + 2).contains(&n) && matches!(&lines[top + 1..], [gap @ .., status] | [gap @ .., status, _]
            if !gap.is_empty() && gap.len() <= 2 && gap.iter().all(|l| l.is_empty()) && status.starts_with("  ") && status.contains(" · "));
    }
    let mut rest = text;
    for (i, line) in lines[top..].iter().enumerate() {
        let row = match line.strip_prefix(if i == 0 { "› " } else { "  " }) {
            Some(r) => r,
            None if line.is_empty() => "",
            None => return false,
        };
        let Some(next) = rest.strip_prefix(row) else { return false };
        if next.is_empty() {
            return matches!(&lines[top + i + 1..], ["", "", status, under @ ..]
                if status.starts_with("  ") && status.contains(" · ") && under.len() <= 1);
        }
        // A row ends at a line break of the text, or where Codex wrapped it (one space goes, or none in a long word).
        rest = ["\r\n", "\n", " "].iter().find_map(|s| next.strip_prefix(s)).unwrap_or(next);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::left_in_box;

    #[test]
    fn history_rows_without_the_box() {
        assert_eq!(super::in_history("› Fix it\n• Working\n› Fix it\n", "Fix it"), 1);
        assert_eq!(super::in_history("› Fix it\n• Ok\n› Fix it\n• Working\n› Ask Codex to do anything\n", "Fix it\nnow"), 2);
        assert_eq!(super::in_history("› Ask Codex to do anything\n", "Fix it"), 0);
    }

    #[test]
    fn a_long_paste_is_told_by_its_size() {
        let text = "x".repeat(1500);
        let screen = |n: usize, under: &str| format!("history\n› [Pasted Content {n} chars]\n\n  gpt-5 · project\n{under}");
        assert!(left_in_box(&screen(1501, "  tab to queue message\n"), &text));
        assert!(left_in_box(&screen(1500, ""), &text));
        assert!(!left_in_box(&screen(1799, ""), &text), "another message went after it");
        assert!(!left_in_box(&screen(900, ""), &text));
        assert!(!left_in_box(&screen(1501, "  1. Yes\n  2. No\n"), &text), "a dialog under it");
    }

    #[test]
    fn only_the_whole_draft_with_the_extra_row() {
        let screen = "history\n› Could we\n  fix it?\n\n\n  gpt-5 · project\n";
        assert!(left_in_box(screen, "Could we fix it?"), "wrapped at a space");
        assert!(left_in_box(screen, "Could we\nfix it?"), "a line break of the text");
        assert!(left_in_box("› Could we\n\n  fix it?\n\n\n  gpt-5 · project\n", "Could we\n\nfix it?"), "an empty line in the text");
        assert!(!left_in_box(screen, "Could we"), "more in the box than the text");
        assert!(!left_in_box(screen, "Could we fix it? Now"), "less in the box than the text");
        assert!(!left_in_box(screen, "Could we fix it!"));
        assert!(!left_in_box(&screen.replace("fix it?", "fix  it?"), "Could we fix it?"), "other spacing");
        assert!(!left_in_box(&screen.replace("\n\n\n", "\n\n"), "Could we fix it?"), "no extra row");
        assert!(!left_in_box(&format!("{screen}  1. Yes\n  2. No"), "Could we fix it?"), "a dialog under it");
        assert!(!left_in_box(&screen.replace("Could we", "/model"), "/model fix it?"));
        assert!(!left_in_box("no box", "Could we fix it?"));
        assert!(left_in_box("  ⠈  ⢀\n›⠁Could we fix it?   ⠂\n  ⠁\n\n  gpt-5 · project\n", "Could we fix it?"), "Codex's moving dots");
    }
}
