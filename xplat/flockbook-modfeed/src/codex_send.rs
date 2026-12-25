//! The composer's send to Codex, checked. herdr-core pastes the text and presses Enter; after a long paste Codex can
//! take that Enter as one more line of the draft. hc then says `started: false`. When the same draft is still in the
//! box, Enter goes once more. The text is never pasted twice, and "sent" means a turn began.

use crate::cards::{gate, Done};
use herdr_core::{hc::HcClient, keygate, AgentStatus, HerdrError, Pane, PaneScreen};
use serde_json::{json, Value};
use std::time::Duration;

/// Codex says idle again a moment after the paste.
const SETTLE: Duration = Duration::from_millis(150);
/// Between the two looks at the draft: Codex still drawing, or somebody typing, shows here.
const LOOK_AGAIN: Duration = Duration::from_millis(180);
/// How long a turn may take to show after the second Enter.
const TURN_POLLS: u32 = 8;
const TURN_POLL: Duration = Duration::from_millis(100);

pub fn send(client: &HcClient, pane: &Pane, text: &str) -> Done {
    let sent = || Done::new("sent", None);
    let reply = match client.send_report(text, &pane.id) {
        Ok(r) => r,
        Err(HerdrError::Timeout(_)) => return Done::new("unconfirmed", Some("no answer in time; the text may still arrive")),
        Err(_) => return Done::new("failed", Some("herdr-core did not take the text")),
    };
    // An older core does not say. A working Codex queues the text and starts no turn.
    if reply["started"] != false || reply["status"] == "working" {
        return sent();
    }
    let Some(turn) = reply["turn"].as_u64() else { return doubt("herdr-core gave no turn") };
    std::thread::sleep(SETTLE);
    let Some(now) = codex(client, pane) else { return doubt("the terminal changed") };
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
    let lines: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let Some(top) = lines.iter().rposition(|l| l.starts_with("› ")) else { return false };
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
    }
}
