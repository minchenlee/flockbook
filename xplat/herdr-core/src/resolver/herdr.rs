//! The Herdr TUI locator: step 1 of the resolver for panes that come without pids (Swift: `HerdrEnvLocator`).
//! This is the only part of the resolver that knows Herdr. Everything after it needs only the agent's pid, cwd and
//! kind; a host that gives pids (herdr's hc panes, or any other terminal) skips it.

use super::{max_by_first, PaneLocator, Proc};
use std::collections::HashSet;

/// Finds a TUI pane's agent by the env herdr gives every pane: `HERDR_PANE_ID` and `HERDR_SOCKET_PATH`. The socket
/// path names the herdr session, so panes of other sessions never match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HerdrEnvLocator {
    pub socket_path: String,
}

impl HerdrEnvLocator {
    pub fn new(socket_path: &str) -> HerdrEnvLocator {
        HerdrEnvLocator { socket_path: socket_path.into() }
    }
}

impl PaneLocator for HerdrEnvLocator {
    fn agent_process(&self, pane_id: &str, procs: &[Proc]) -> Option<Proc> {
        agent_process(pane_id, &self.socket_path, procs)
    }
}

/// The agent process of a pane: the newest direct child of the pane's shell (the topmost process that carries the
/// pane's env). Without a child, the topmost process itself.
pub fn agent_process(pane_id: &str, socket_path: &str, procs: &[Proc]) -> Option<Proc> {
    let pane = format!(" HERDR_PANE_ID={pane_id} ");
    let sock = format!(" HERDR_SOCKET_PATH={socket_path} ");
    let mine: Vec<&Proc> = procs
        .iter()
        .filter(|p| {
            let l = format!("{} ", p.line);
            l.contains(&pane) && l.contains(&sock)
        })
        .collect();
    let pids: HashSet<i32> = mine.iter().map(|p| p.pid).collect();
    let roots: Vec<&Proc> = mine.iter().copied().filter(|p| !pids.contains(&p.ppid)).collect();
    let root_pids: HashSet<i32> = roots.iter().map(|p| p.pid).collect();
    let kids: Vec<&Proc> = mine.iter().copied().filter(|p| root_pids.contains(&p.ppid)).collect();
    let pool = if kids.is_empty() { roots } else { kids };
    max_by_first(pool, |a, b| a.start < b.start).cloned()
}
