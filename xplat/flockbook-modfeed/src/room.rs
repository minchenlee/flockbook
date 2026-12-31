//! Room for a chat message in Claude Code's input box (seen live: Claude Code 2.1.358, herdr-core 0.1).
//!
//! `terminal.send` types after what is in the box, and waits for a person's unsent text first: up to a minute after
//! their last key, then it types behind it, so both went out as one message. herdr-core goes by the keys it saw, not by
//! the box: text that was set aside, or a digit pressed in a dialog, holds a send as well.
//!
//! - Text in Claude Code's box: Ctrl+S sets it aside ("draft stashed"), and Claude Code puts it back by itself once the
//!   next message is in; from shell mode it does not, so that is done here (`give_back`). It keeps one such text only: a
//!   second Ctrl+S would lose the first, so then nothing is pressed.
//! - A box that looks empty can hold text Claude Code has not drawn yet (it starts, or the computer is busy): the
//!   message went before that text, as one. So Ctrl+S goes there too: keys are taken in order, and with nothing in the
//!   box and nothing set aside it does nothing.
//! - An empty box: Ctrl+U, which tells herdr-core that nothing waits there. Only before the send: during one, the key
//!   comes after the text that was put back and deletes it.
//!
//! Keys wait until the person has been quiet for about 3 s, so the box is read again after each.

use crate::cards;
use crate::queue::{box_has_text, claude_shell};
use herdr_core::hc::HcClient;
use herdr_core::{keygate, Pane, PaneScreen};
use std::time::{Duration, Instant};

const LOOK: Duration = Duration::from_millis(150);
/// How long the box may take to show what a key did.
const SHOWN: Duration = Duration::from_millis(1500);
/// How long Claude Code may take to put the text back after a message.
const BACK: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    /// Nothing was in the box.
    Free,
    /// The person's text is set aside.
    Kept,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    /// Text is in the box and stays there.
    Text,
    /// Another agent is there now, or it cannot be told.
    Agent,
}

/// Whether Claude Code says that a text is set aside: at the end of the row over its box, or of one under it (a low
/// terminal). Only there: the conversation can hold the same words.
pub fn set_aside(screen: &str) -> bool {
    let lines: Vec<&str> = screen.lines().map(str::trim).collect();
    let rule = |l: &&str| l.chars().count() >= 10 && l.chars().all(|c| c == '─');
    let at: Vec<usize> = (0..lines.len()).filter(|&i| rule(&lines[i])).collect();
    let [.., top, bottom] = at[..] else { return false };
    let says = |l: &&str| l.ends_with("draft stashed") || l.contains("Stashed (auto-restores");
    lines[..top].iter().rev().find(|l| !l.is_empty()).is_some_and(says) || lines[bottom..].iter().any(says)
}

/// `typed(screen)`: whether text a person typed is in the box (`None`: the box is not found).
pub fn make(client: &HcClient, pane: &Pane, typed: &dyn Fn(&str) -> Option<bool>) -> Result<Room, No> {
    let kind = pane.agent.as_ref().map(|a| a.kind.as_str()).unwrap_or("");
    let read = || client.visible_text(&pane.id).ok();
    let press = |key: &str| {
        if !keygate::passes(client, Some(&cards::gate(pane)), &pane.id, None, None) {
            return Err(No::Agent);
        }
        Ok(client.send_named_keys(&[key.to_string()], &pane.id).is_ok())
    };
    // A box not found, an agent not read, or no screen: the send goes as before.
    let Some(mut now) = read() else { return Ok(Room::Free) };
    let mut text = typed(&now);
    match text {
        None => return Ok(Room::Free),
        // Other agents: as before, text in the box refuses the send and nothing is pressed.
        Some(true) if kind != "claude" => return Err(No::Text),
        Some(false) if kind != "claude" => return Ok(Room::Free),
        Some(false) => {
            // To the start of the line: changes nothing, and comes back once nobody types.
            press("ctrl+a")?;
            now = read().unwrap_or_default();
            text = typed(&now);
        }
        Some(true) => {}
    }
    let mut room = Room::Free;
    let mut pressed = false;
    if text == Some(true) {
        if set_aside(&now) {
            return Err(No::Text);
        }
        if !press("ctrl+s")? {
            return Err(No::Text);
        }
        pressed = true;
        let end = Instant::now() + SHOWN;
        loop {
            now = read().unwrap_or_default();
            if set_aside(&now) {
                room = Room::Kept;
                break;
            }
            // Sent by the person meanwhile. (`box_has_text`: `typed` may look at the terminal's paint, once is enough.)
            if box_has_text(kind, &now) == Some(false) {
                break;
            }
            if Instant::now() >= end {
                return Err(No::Text);
            }
            std::thread::sleep(LOOK);
        }
        text = typed(&now);
        if text == Some(true) {
            return Err(No::Text);
        }
    }
    if text == Some(false) {
        // Not after the Ctrl+S above: a second one would bring that text back.
        if !set_aside(&now) && !pressed {
            press("ctrl+s")?;
            room = Room::Kept;
        }
        press("ctrl+u")?;
    }
    Ok(room)
}

/// After a send that had set a text aside: back into the box, when Claude Code did not do it.
pub fn give_back(client: &HcClient, pane: &Pane) {
    let end = Instant::now() + BACK;
    loop {
        let Ok(s) = client.visible_text(&pane.id) else { return };
        if !set_aside(&s) {
            return;
        }
        if Instant::now() >= end {
            break;
        }
        std::thread::sleep(LOOK);
    }
    // Ctrl+S on an empty box brings it back; with text in the box it would replace it.
    let empty = |s: &str| set_aside(s) && box_has_text("claude", s) == Some(false) && !claude_shell(s);
    if keygate::passes(client, Some(&cards::gate(pane)), &pane.id, Some(&empty), None) {
        let _ = client.send_named_keys(&["ctrl+s".to_string()], &pane.id);
    }
}

#[cfg(test)]
mod tests {
    use super::set_aside;

    #[test]
    fn set_aside_is_read_at_the_box_only() {
        let rule = "─".repeat(40);
        let s = |over: &str, under: &str| format!("● The box said draft stashed\n● Done.\n{over}\n{rule}\n❯\u{a0}Try \"x\"\n{rule}\n{under}\n");
        assert!(set_aside(&s("      ◐ medium · /effort · draft stashed", "  Haiku")));
        assert!(set_aside(&s("", "  Haiku 5.5      ◐ medium · draft stashed")), "a low terminal");
        assert!(!set_aside(&s("", "  Haiku")), "only the conversation says it");
        assert!(!set_aside(&s("             draft restored", "  Haiku")));
        assert!(!set_aside("draft stashed"), "no box");
        // The companion of a wide terminal beside all of it.
        let art = |over: &str| format!("{over}\n{rule}    [___]\n{:<42}n  ____  n\n{rule}  | |✦  ✦| |\n", "❯\u{a0}Try \"x\"");
        assert!(set_aside(&art(&format!("{:>38}", "draft stashed"))));
        assert!(set_aside(&art(&format!("{:>38}    \\o/", "draft stashed"))), "it stands higher");
        assert!(!set_aside(&art("")));
    }
}
