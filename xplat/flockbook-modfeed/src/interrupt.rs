//! `interrupt`: stops the turn an agent is working on, with the one key the agent itself uses for it (Escape). Only on
//! the person's press, and only while the agent works: on a prompt Escape would answer it (deny), and at an idle box a
//! second Escape opens Claude Code's rewind.

use crate::cards::{self, Done};
use herdr_core::{keygate, AgentStatus, Pane, PaneScreen};
use std::path::Path;

/// The agents where one Escape stops the turn. Others use another key, or none we know: use their terminal.
pub fn stops(kind: &str) -> bool {
    matches!(kind, "claude" | "codex" | "pi" | "omp")
}

/// `expect_kind`, `expect_path`: what the chat showed (as `send`): another agent or conversation is not stopped.
pub fn run<S: PaneScreen + ?Sized>(pane: &Pane, screen: &S, log: Option<&Path>, expect_kind: Option<&str>, expect_path: Option<&str>) -> Done {
    let Some(agent) = &pane.agent else { return cards::agent_changed() };
    if expect_kind.is_some_and(|k| k != agent.kind) || expect_path.is_some_and(|p| Some(p.into()) != log.map(|l| l.to_string_lossy())) {
        return cards::agent_changed();
    }
    if !stops(&agent.kind) {
        return Done::new("unsupported", Some("Flockbook cannot stop this agent. Stop it in its terminal."));
    }
    let idle = || Done::new("not-working", Some("The agent is not working now, so there is nothing to stop."));
    if agent.status != AgentStatus::Working {
        return idle();
    }
    // Read again right before the key: still this agent, and still working (a prompt may have opened meanwhile).
    let gate = cards::gate(pane);
    if !keygate::passes(screen, Some(&gate), &pane.id, None, Some(&|a| a.status == AgentStatus::Working)) {
        // Which of the two it was: the same agent without the state check.
        return if keygate::passes(screen, Some(&gate), &pane.id, None, None) { idle() } else { cards::refused(pane) };
    }
    match screen.send_named_keys(&["Escape".to_string()], &pane.id) {
        Ok(()) => Done::new("sent", None),
        Err(herdr_core::HerdrError::Timeout(_)) => Done::new("unconfirmed", Some("no answer in time; the key may still arrive")),
        Err(_) => Done::new("failed", Some("herdr-core did not take the key")),
    }
}
