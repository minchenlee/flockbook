//! Pure session selection for OpenCode panes: tool-process evidence (a), sticky (b) with `/new` override,
//! argv `-s/--session` seed, and narrow single-pane heuristic (c). Fails closed rather than guessing.

use crate::opencode::db::{valid_session_id, SessionRow};
use crate::opencode::env_value_last;
use chrono::{DateTime, Duration, Utc};
use herdr_core::resolver::Proc;
use herdr_core::session_log::standardize_path;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const AMBIGUOUS_NOTE: &str =
    "several OpenCode sessions here; cannot tell which one is this pane's";
pub const UNKNOWN_DIR_NOTE: &str = "cannot tell this pane's OpenCode directory";
pub const NO_PROCESS_NOTE: &str = "cannot find OpenCode's process";

#[derive(Debug, Clone)]
pub struct PaneInput {
    pub terminal_id: String,
    pub cwd: String,
    pub agent_proc: Option<Proc>,
    /// Previous session id only when `same_agent` holds on the previous cache Entry (`was.path.is_some()`).
    pub prev_session: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickResult {
    pub terminal_id: String,
    pub session_id: Option<String>,
    pub note: Option<String>,
}

/// Normalises a folder path: canonicalize if on disk, strip `/private` prefix, strip trailing slash.
pub fn norm_dir(raw: &str) -> String {
    let mut s = match std::fs::canonicalize(raw) {
        Ok(p) => p.to_string_lossy().into_owned(),
        Err(_) => standardize_path(raw),
    };
    if s == "/private" {
        s = "/".into();
    } else if let Some(rest) = s.strip_prefix("/private/") {
        s = format!("/{rest}");
    }
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

fn word_name(w: &str) -> String {
    let last = w.rsplit(['/', '\\']).next().unwrap_or(w);
    if let Some(stem) = last
        .strip_suffix(".exe")
        .or_else(|| last.strip_suffix(".EXE"))
    {
        stem.to_string()
    } else {
        last.to_string()
    }
}

fn is_interpreter(name: &str) -> bool {
    matches!(name, "node" | "bun" | "deno" | "python" | "python3")
}

fn is_env_token(tok: &str) -> bool {
    let Some((k, _)) = tok.split_once('=') else {
        return false;
    };
    let mut b = k.bytes();
    b.next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && b.all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn command_tokens(p: &Proc) -> Vec<&str> {
    if !p.argv.is_empty() {
        p.argv
            .iter()
            .map(String::as_str)
            .filter(|w| !w.is_empty())
            .collect()
    } else {
        p.line
            .split(' ')
            .filter(|w| !w.is_empty())
            .take_while(|w| !is_env_token(w))
            .collect()
    }
}

fn opencode_args(p: &Proc) -> Option<Vec<&str>> {
    let tokens = command_tokens(p);
    let first = tokens.first()?;
    let first_name = word_name(first);
    let start = if is_interpreter(&first_name) {
        let second = tokens.get(1)?;
        if word_name(second) != "opencode" {
            return None;
        }
        2usize
    } else {
        if first_name != "opencode" {
            return None;
        }
        1usize
    };
    Some(tokens[start..].to_vec())
}

/// True when `p` runs `opencode` (not `opencode-pty`, and not the `serve` subcommand).
fn is_non_serve_opencode(p: &Proc) -> bool {
    opencode_args(p).is_some_and(|args| args.first().is_none_or(|sub| *sub != "serve"))
}

fn is_value_flag(flag: &str) -> bool {
    matches!(
        flag,
        "-s" | "--session"
            | "-p"
            | "--prompt"
            | "-m"
            | "--model"
            | "--agent"
            | "--server"
            | "--completions"
            | "--log-level"
            | "--replay-limit"
            | "--format"
            | "-f"
            | "--file"
            | "--title"
    )
}

fn is_boolean_flag(flag: &str) -> bool {
    matches!(
        flag,
        "--standalone"
            | "--auto"
            | "-c"
            | "--continue"
            | "-h"
            | "--help"
            | "-v"
            | "--version"
            | "--wizard"
            | "--print-logs"
            | "--fork"
            | "--replay"
            | "--no-replay"
            | "--archived"
            | "--thinking"
            | "--mini"
            | "--yolo"
            | "--dangerously-skip-permissions"
            | "--demo"
    )
}

fn is_known_subcommand(word: &str) -> bool {
    matches!(
        word,
        "upgrade"
            | "update"
            | "uninstall"
            | "acp"
            | "api"
            | "debug"
            | "auth"
            | "mcp"
            | "plugin"
            | "models"
            | "stats"
            | "mini"
            | "run"
            | "session"
            | "service"
            | "reload"
            | "machine"
            | "pair"
            | "serve"
            | "attach"
            | "web"
    )
}

/// Computes the effective normalized directory of an OpenCode pane (`opencode [flags] [<directory>]`),
/// resolving any positional directory against `pane_cwd`. Returns `None` when conservative parsing is unsure.
fn effective_dir(pane_cwd: &str, ap: &Proc) -> Option<String> {
    let args = opencode_args(ap)?;
    let mut i = 0usize;
    let mut after_double_dash = false;
    let mut dir_arg: Option<&str> = None;
    let mut seen_mini = false;
    while i < args.len() {
        let t = args[i];
        if !after_double_dash {
            if t == "--" {
                after_double_dash = true;
                i += 1;
                continue;
            }
            if t.starts_with('-') {
                if is_value_flag(t) {
                    if i + 1 >= args.len() {
                        return None;
                    }
                    i += 2;
                    continue;
                }
                if let Some((flag, _)) = t.split_once('=') {
                    if is_value_flag(flag) || flag == "--worktree" {
                        i += 1;
                        continue;
                    }
                    return None;
                }
                if is_boolean_flag(t) {
                    i += 1;
                    continue;
                }
                return None;
            }
            if dir_arg.is_none() && !seen_mini {
                if t == "mini" {
                    seen_mini = true;
                    i += 1;
                    continue;
                }
                if is_known_subcommand(t) {
                    return None;
                }
            }
        }
        if seen_mini || dir_arg.is_some() {
            return None;
        }
        dir_arg = Some(t);
        i += 1;
    }
    match dir_arg {
        Some(d) => {
            // OpenCode calls `process.chdir` on its positional directory and herdr's `pane.cwd` is the
            // live foreground cwd, so never re-join relative paths. Only accept an absolute positional
            // directory that normalises to `pane_cwd` (and is not an existing non-directory file).
            let live = norm_dir(pane_cwd);
            if d == "." || d == "./" {
                // `chdir(".")` cannot change the directory: as known as no positional at all.
                Some(live)
            } else if Path::new(d).is_absolute()
                && norm_dir(d) == live
                && !(Path::new(d).exists() && !Path::new(d).is_dir())
            {
                // Compared before touching the file system (an automount or NFS path could block a stat).
                Some(live)
            } else {
                None
            }
        }
        None => Some(norm_dir(pane_cwd)),
    }
}

/// Extracts `-s <id>` / `--session <id>` / `--session=<id>` from the agent process's argv.
fn argv_session_seed(p: &Proc) -> Option<String> {
    let tokens = command_tokens(p);
    let mut i = 0;
    while i < tokens.len() {
        let t = tokens[i];
        if t == "-s" || t == "--session" {
            if let Some(val) = tokens.get(i + 1) {
                if valid_session_id(val) {
                    return Some((*val).to_string());
                }
            }
            i += 2;
            continue;
        }
        if let Some(val) = t.strip_prefix("--session=") {
            if valid_session_id(val) {
                return Some(val.to_string());
            }
        }
        i += 1;
    }
    None
}

fn resolve_root<'a>(sid: &str, by_id: &'a HashMap<&str, &'a SessionRow>) -> Option<&'a SessionRow> {
    let mut cur = *by_id.get(sid)?;
    let mut seen: HashSet<&str> = HashSet::new();
    seen.insert(cur.id.as_str());
    for _ in 0..32 {
        match cur.parent_id.as_deref().filter(|p| !p.is_empty()) {
            None => return Some(cur),
            Some(parent) => {
                if !seen.insert(parent) {
                    return None;
                }
                cur = *by_id.get(parent)?;
            }
        }
    }
    None
}

fn valid_root_for_cwd(root: &SessionRow, pane_cwd_norm: &str) -> bool {
    root.parent_id.as_deref().is_none_or(str::is_empty)
        && root.time_archived.is_none()
        && norm_dir(&root.directory) == pane_cwd_norm
}

fn evidence_root<'a>(
    ap: &Proc,
    pane_dir_norm: Option<&str>,
    procs: &[Proc],
    agent_pids: &HashSet<i32>,
    by_id: &'a HashMap<&str, &'a SessionRow>,
) -> Option<&'a SessionRow> {
    let tid = env_value_last(&ap.line, "HC_TERMINAL_ID")?;
    let sock = env_value_last(&ap.line, "HC_TERMINAL_SOCKET")?;
    let earliest = ap
        .start
        .checked_sub_signed(Duration::seconds(1))
        .unwrap_or(ap.start);

    let mut matches: Vec<(&Proc, String)> = Vec::new();
    for p in procs {
        if agent_pids.contains(&p.pid) || p.start < earliest {
            continue;
        }
        if env_value_last(&p.line, "HC_TERMINAL_ID").as_deref() != Some(tid.as_str()) {
            continue;
        }
        if env_value_last(&p.line, "HC_TERMINAL_SOCKET").as_deref() != Some(sock.as_str()) {
            continue;
        }
        if let Some(sid) = env_value_last(&p.line, "OPENCODE_SESSION_ID") {
            matches.push((p, sid));
        }
    }
    if matches.is_empty() {
        return None;
    }
    let max_sec = matches.iter().map(|(p, _)| p.start.timestamp()).max()?;
    let mut chosen: Option<&SessionRow> = None;
    for (p, sid) in matches {
        if p.start.timestamp() != max_sec {
            continue;
        }
        let root = resolve_root(&sid, by_id).filter(|r| match pane_dir_norm {
            Some(dir) => valid_root_for_cwd(r, dir),
            None => r.parent_id.as_deref().is_none_or(str::is_empty) && r.time_archived.is_none(),
        })?;
        match chosen {
            None => chosen = Some(root),
            Some(prev) if prev.id == root.id => {}
            Some(_) => return None,
        }
    }
    chosen
}

pub fn pick_all(
    panes: &[PaneInput],
    procs: &[Proc],
    sessions: &[SessionRow],
    claimed: &HashSet<String>,
) -> Vec<PickResult> {
    let mut by_id: HashMap<&str, &SessionRow> = HashMap::with_capacity(sessions.len());
    for s in sessions {
        by_id.insert(s.id.as_str(), s);
    }

    let eff_dirs: Vec<Option<String>> = panes
        .iter()
        .map(|p| match p.agent_proc.as_ref() {
            Some(ap) => effective_dir(&p.cwd, ap),
            None => Some(norm_dir(&p.cwd)),
        })
        .collect();
    let any_unknown_dir = eff_dirs.iter().any(Option::is_none);
    let mut cwd_counts: HashMap<&str, usize> = HashMap::new();
    for c in eff_dirs.iter().flatten() {
        *cwd_counts.entry(c.as_str()).or_insert(0) += 1;
    }

    let agent_pids: HashSet<i32> = panes
        .iter()
        .filter_map(|p| p.agent_proc.as_ref().map(|a| a.pid))
        .collect();
    let no_outside_opencode = procs
        .iter()
        .filter(|p| is_non_serve_opencode(p))
        .all(|p| agent_pids.contains(&p.pid));

    let far = DateTime::<Utc>::MAX_UTC;
    let mut order: Vec<usize> = (0..panes.len()).collect();
    order.sort_by(|&a, &b| {
        let ka = (
            panes[a].agent_proc.as_ref().map(|p| p.start).unwrap_or(far),
            &panes[a].terminal_id,
        );
        let kb = (
            panes[b].agent_proc.as_ref().map(|p| p.start).unwrap_or(far),
            &panes[b].terminal_id,
        );
        ka.cmp(&kb)
    });

    let mut taken: HashSet<String> = claimed.clone();
    let mut picks: Vec<Option<String>> = vec![None; panes.len()];
    let mut notes: Vec<Option<String>> = vec![None; panes.len()];
    let mut c6_conflict = vec![false; panes.len()];

    // Pass 1: tool-process evidence (a) for ALL panes first.
    for &idx in &order {
        let Some(ap) = panes[idx].agent_proc.as_ref() else {
            notes[idx] = Some(NO_PROCESS_NOTE.into());
            continue;
        };
        if let Some(root) = evidence_root(ap, eff_dirs[idx].as_deref(), procs, &agent_pids, &by_id)
        {
            if taken.contains(&root.id) {
                c6_conflict[idx] = true;
                notes[idx] = Some(AMBIGUOUS_NOTE.into());
            } else {
                taken.insert(root.id.clone());
                picks[idx] = Some(root.id.clone());
            }
        }
    }

    // Pass 2: sticky (b) [with /new override] > argv seed > heuristic (c).
    for &idx in &order {
        if picks[idx].is_some() || c6_conflict[idx] {
            continue;
        }
        let Some(ap) = panes[idx].agent_proc.as_ref() else {
            continue;
        };
        let Some(cwd) = eff_dirs[idx].as_deref() else {
            notes[idx] = Some(UNKNOWN_DIR_NOTE.into());
            continue;
        };
        let single_pane_here = cwd_counts.get(cwd).copied().unwrap_or(0) == 1;
        let guards_hold = no_outside_opencode && single_pane_here && !any_unknown_dir;
        let agent_start_ms = ap.start.timestamp_millis();

        // (b) Sticky (with /new override when guards hold).
        if let Some(prev_sid) = panes[idx].prev_session.as_deref() {
            if let Some(x_row) = by_id
                .get(prev_sid)
                .copied()
                .filter(|s| valid_root_for_cwd(s, cwd))
            {
                if guards_hold {
                    let threshold = agent_start_ms.max(x_row.time_updated);
                    let newer: Vec<&SessionRow> = sessions
                        .iter()
                        .filter(|s| {
                            s.id != prev_sid
                                && valid_root_for_cwd(s, cwd)
                                && !taken.contains(&s.id)
                                && s.time_created >= threshold
                        })
                        .collect();
                    if newer.len() == 1 {
                        let z = newer[0].id.clone();
                        taken.insert(z.clone());
                        picks[idx] = Some(z);
                        continue;
                    }
                }
                if !taken.contains(prev_sid) {
                    taken.insert(prev_sid.to_string());
                    picks[idx] = Some(prev_sid.to_string());
                    continue;
                }
                notes[idx] = Some(AMBIGUOUS_NOTE.into());
                continue;
            }
        } else if let Some(seed) = argv_session_seed(ap) {
            // Argv seed: ONLY when no same_agent previous session exists.
            if !taken.contains(&seed)
                && by_id
                    .get(seed.as_str())
                    .is_some_and(|s| valid_root_for_cwd(s, cwd))
            {
                taken.insert(seed.clone());
                picks[idx] = Some(seed);
                continue;
            }
        }

        // (c) Narrow heuristic.
        if guards_hold {
            let cutoff = agent_start_ms.saturating_sub(2000);
            let cands: Vec<&SessionRow> = sessions
                .iter()
                .filter(|s| {
                    valid_root_for_cwd(s, cwd) && !taken.contains(&s.id) && s.time_updated >= cutoff
                })
                .collect();
            if cands.len() == 1 {
                let sid = cands[0].id.clone();
                taken.insert(sid.clone());
                picks[idx] = Some(sid);
                continue;
            }
            let any_in_cwd = sessions.iter().any(|s| valid_root_for_cwd(s, cwd));
            if any_in_cwd || cands.len() > 1 {
                notes[idx] = Some(AMBIGUOUS_NOTE.into());
            }
        } else {
            notes[idx] = Some(AMBIGUOUS_NOTE.into());
        }
    }

    (0..panes.len())
        .map(|i| PickResult {
            terminal_id: panes[i].terminal_id.clone(),
            session_id: picks[i].clone(),
            note: notes[i].clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    fn ts(s: i64) -> chrono::DateTime<Utc> {
        Utc.timestamp_opt(s, 0).unwrap()
    }

    fn proc(pid: i32, ppid: i32, start_s: i64, line: &str) -> Proc {
        Proc {
            pid,
            ppid,
            start: ts(start_s),
            line: line.into(),
            argv: vec![],
        }
    }

    fn sess(
        id: &str,
        parent_id: Option<&str>,
        dir: &str,
        created_s: i64,
        updated_s: i64,
    ) -> SessionRow {
        SessionRow {
            id: id.into(),
            parent_id: parent_id.map(str::to_string),
            directory: dir.into(),
            time_created: created_s * 1000,
            time_updated: updated_s * 1000,
            time_archived: None,
            time_busy: None,
            time_idle: None,
            revert: None,
        }
    }

    fn pane(tid: &str, cwd: &str, ap: Option<Proc>, prev: Option<&str>) -> PaneInput {
        PaneInput {
            terminal_id: tid.into(),
            cwd: cwd.into(),
            agent_proc: ap,
            prev_session: prev.map(str::to_string),
        }
    }

    #[test]
    fn newest_evidence_wins() {
        let ap = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let procs = vec![
            ap.clone(),
            proc(201, 100, 1010, "sh -c old HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_old"),
            proc(202, 100, 1020, "sh -c new HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_new"),
        ];
        let sessions = vec![
            sess("ses_old", None, "/w/repo", 900, 1010),
            sess("ses_new", None, "/w/repo", 950, 1020),
        ];
        let res = pick_all(
            &[pane("t1", "/w/repo", Some(ap), None)],
            &procs,
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(res[0].session_id.as_deref(), Some("ses_new"));
    }

    #[test]
    fn subagent_tool_env_maps_to_root_session() {
        let ap = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let procs = vec![
            ap.clone(),
            proc(
                201,
                100,
                1020,
                "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_sub2",
            ),
        ];
        let sessions = vec![
            sess("ses_root", None, "/w/repo", 900, 1020),
            sess("ses_sub1", Some("ses_root"), "/w/repo", 950, 1020),
            sess("ses_sub2", Some("ses_sub1"), "/w/repo", 960, 1020),
        ];
        let res = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), None)],
            &procs,
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(res[0].session_id.as_deref(), Some("ses_root"));

        let bad_sessions = vec![
            sess("ses_a", Some("ses_b"), "/w/repo", 900, 1020),
            sess("ses_b", Some("ses_a"), "/w/repo", 900, 1020),
        ];
        let p2 = proc(
            201,
            100,
            1020,
            "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_a",
        );
        let res_cycle = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), None)],
            &[ap, p2],
            &bad_sessions,
            &HashSet::new(),
        );
        assert_eq!(res_cycle[0].session_id, None);
    }

    #[test]
    fn two_panes_same_cwd_with_evidence_for_each() {
        let a1 = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let a2 = proc(
            101,
            1,
            1005,
            "opencode HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock",
        );
        let procs = vec![
            a1.clone(),
            a2.clone(),
            proc(
                201,
                100,
                1010,
                "bash HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_A",
            ),
            proc(
                202,
                101,
                1015,
                "bash HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_B",
            ),
        ];
        let sessions = vec![
            sess("ses_A", None, "/w/repo", 900, 1010),
            sess("ses_B", None, "/w/repo", 905, 1015),
        ];
        let res = pick_all(
            &[
                pane("t1", "/w/repo", Some(a1), None),
                pane("t2", "/w/repo", Some(a2), None),
            ],
            &procs,
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(res[0].session_id.as_deref(), Some("ses_A"));
        assert_eq!(res[1].session_id.as_deref(), Some("ses_B"));
    }

    #[test]
    fn terminal_id_equal_but_socket_different_no_evidence() {
        let ap = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/sock1",
        );
        let other = proc(101, 1, 1005, "opencode --mini");
        let tool = proc(
            201,
            100,
            1010,
            "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/sock2 OPENCODE_SESSION_ID=ses_1",
        );
        let sessions = vec![sess("ses_1", None, "/w/repo", 1000, 1010)];
        let res = pick_all(
            &[pane("t1", "/w/repo", Some(ap), None)],
            &[other, tool],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(res[0].session_id, None);
    }

    #[test]
    fn env_text_inside_argv_uses_last_match() {
        let ap = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t_fake HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let tool = proc(
            201,
            100,
            1010,
            "echo OPENCODE_SESSION_ID=ses_wrong HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_right",
        );
        let sessions = vec![
            sess("ses_wrong", None, "/w/repo", 900, 1000),
            sess("ses_right", None, "/w/repo", 900, 1010),
        ];
        let res = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), None)],
            &[ap, tool],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(res[0].session_id.as_deref(), Some("ses_right"));
    }

    #[test]
    fn same_start_conflicting_roots_gives_none() {
        let ap = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let procs = vec![
            ap.clone(),
            proc(
                201,
                100,
                1010,
                "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_1",
            ),
            proc(
                202,
                100,
                1010,
                "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_2",
            ),
            proc(300, 1, 1001, "opencode mini"),
        ];
        let sessions = vec![
            sess("ses_1", None, "/w/repo", 900, 1010),
            sess("ses_2", None, "/w/repo", 900, 1010),
        ];
        let res = pick_all(
            &[pane("t1", "/w/repo", Some(ap), None)],
            &procs,
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(res[0].session_id, None);
    }

    #[test]
    fn sticky_across_rechecks_and_evidence_replaces_sticky() {
        let ap = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let outside = proc(300, 1, 900, "opencode mini");
        let sessions = vec![
            sess("ses_1", None, "/w/repo", 900, 1000),
            sess("ses_2", None, "/w/repo", 950, 1020),
        ];
        let r1 = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), Some("ses_1"))],
            &[ap.clone(), outside.clone()],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r1[0].session_id.as_deref(), Some("ses_1"));

        let ev = proc(
            201,
            100,
            1020,
            "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_2",
        );
        let r2 = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), Some("ses_1"))],
            &[ap, outside, ev],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r2[0].session_id.as_deref(), Some("ses_2"));
    }

    #[test]
    fn agent_restarted_drops_sticky() {
        let ap = proc(
            105,
            1,
            1050,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let outside = proc(300, 1, 900, "opencode mini");
        let sessions = vec![sess("ses_1", None, "/w/repo", 900, 1000)];
        let r = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), None)],
            &[ap, outside],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r[0].session_id, None);
    }

    #[test]
    fn heuristic_allowed_with_one_pane_and_no_outside_client() {
        let ap = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let serve = proc(50, 1, 500, "opencode serve");
        let sessions = vec![sess("ses_1", None, "/w/repo", 1000, 999)];
        let r = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), None)],
            &[ap, serve],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r[0].session_id.as_deref(), Some("ses_1"));
    }

    #[test]
    fn heuristic_refused_with_extra_opencode_mini() {
        let ap = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let mini = proc(101, 1, 1001, "opencode mini");
        let sessions = vec![sess("ses_1", None, "/w/repo", 1000, 1005)];
        let r = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), None)],
            &[ap, mini],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r[0].session_id, None);
        assert_eq!(r[0].note.as_deref(), Some(AMBIGUOUS_NOTE));
    }

    #[test]
    fn heuristic_refused_with_two_panes_in_cwd_or_two_candidates() {
        let a1 = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let a2 = proc(
            101,
            1,
            1005,
            "opencode HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock",
        );
        let s1 = vec![sess("ses_1", None, "/w/repo", 1000, 1006)];
        let r_two_panes = pick_all(
            &[
                pane("t1", "/w/repo", Some(a1.clone()), None),
                pane("t2", "/w/repo", Some(a2.clone()), None),
            ],
            &[a1.clone(), a2],
            &s1,
            &HashSet::new(),
        );
        assert_eq!(r_two_panes[0].session_id, None);
        assert_eq!(r_two_panes[1].session_id, None);

        let s2 = vec![
            sess("ses_1", None, "/w/repo", 1000, 1005),
            sess("ses_2", None, "/w/repo", 1001, 1006),
        ];
        let r_two_sess = pick_all(
            &[pane("t1", "/w/repo", Some(a1.clone()), None)],
            &[a1],
            &s2,
            &HashSet::new(),
        );
        assert_eq!(r_two_sess[0].session_id, None);
        assert_eq!(r_two_sess[0].note.as_deref(), Some(AMBIGUOUS_NOTE));
    }

    #[test]
    fn heuristic_ignores_archived_and_subagent_candidates() {
        let ap = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let mut arch = sess("ses_arch", None, "/w/repo", 1000, 1005);
        arch.time_archived = Some(1006);
        let sub = sess("ses_sub", Some("ses_arch"), "/w/repo", 1000, 1005);
        let live = sess("ses_live", None, "/w/repo", 1000, 1005);
        let r = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), None)],
            &[ap],
            &[arch, sub, live],
            &HashSet::new(),
        );
        assert_eq!(r[0].session_id.as_deref(), Some("ses_live"));
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_cwd_and_private_prefix_normalised() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real_repo");
        let link = dir.path().join("link_repo");
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let ap = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let sessions = vec![sess(
            "ses_sym",
            None,
            &format!("{}/", real.to_string_lossy()),
            1000,
            1005,
        )];
        let r = pick_all(
            &[pane("t1", &link.to_string_lossy(), Some(ap.clone()), None)],
            &[ap],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r[0].session_id.as_deref(), Some("ses_sym"));
        assert_eq!(norm_dir("/private/var/folders/x/"), "/var/folders/x");
    }

    #[test]
    fn claimed_session_excluded() {
        let ap = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let sessions = vec![
            sess("ses_1", None, "/w/repo", 1000, 1005),
            sess("ses_2", None, "/w/repo", 1001, 1006),
        ];
        let claimed = HashSet::from(["ses_1".to_string()]);
        let r = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), None)],
            &[ap],
            &sessions,
            &claimed,
        );
        assert_eq!(r[0].session_id.as_deref(), Some("ses_2"));
    }

    #[test]
    fn evidence_pass_runs_before_sticky_so_sticky_cannot_starve_evidence() {
        let a_b = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=tB HC_TERMINAL_SOCKET=/s.sock",
        );
        let a_a = proc(
            101,
            1,
            1010,
            "opencode HC_TERMINAL_ID=tA HC_TERMINAL_SOCKET=/s.sock",
        );
        let ev_a = proc(
            201,
            101,
            1020,
            "sh HC_TERMINAL_ID=tA HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_S",
        );
        let sessions = vec![sess("ses_S", None, "/w/repo", 900, 1020)];
        let res = pick_all(
            &[
                pane("tB", "/w/repo", Some(a_b.clone()), Some("ses_S")),
                pane("tA", "/w/repo", Some(a_a.clone()), None),
            ],
            &[a_b, a_a, ev_a],
            &sessions,
            &HashSet::new(),
        );
        let map: std::collections::HashMap<_, _> = res
            .into_iter()
            .map(|r| (r.terminal_id, r.session_id))
            .collect();
        assert_eq!(map["tA"].as_deref(), Some("ses_S"));
        assert_eq!(map["tB"], None);
    }

    #[test]
    fn new_override_replaces_sticky_without_tool_call() {
        let ap = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let sessions = vec![
            sess("ses_X", None, "/w/repo", 900, 1010),
            sess("ses_Z", None, "/w/repo", 1020, 1020),
        ];
        let r = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), Some("ses_X"))],
            &[ap],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r[0].session_id.as_deref(), Some("ses_Z"));
    }

    #[test]
    fn argv_seed_x_then_new_to_z_then_tool_ends_stays_on_z() {
        let ap = proc(
            100,
            1,
            1000,
            "opencode -s ses_X HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let s1 = vec![sess("ses_X", None, "/w/repo", 900, 1000)];
        let r1 = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), None)],
            std::slice::from_ref(&ap),
            &s1,
            &HashSet::new(),
        );
        assert_eq!(r1[0].session_id.as_deref(), Some("ses_X"));

        let s2 = vec![
            sess("ses_X", None, "/w/repo", 900, 1000),
            sess("ses_Z", None, "/w/repo", 1020, 1030),
        ];
        let outside = proc(300, 1, 1001, "opencode mini");
        let r2 = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), Some("ses_Z"))],
            &[ap, outside],
            &s2,
            &HashSet::new(),
        );
        assert_eq!(r2[0].session_id.as_deref(), Some("ses_Z"));
    }

    #[test]
    fn two_tuis_same_root_earlier_keeps_later_gets_ambiguous_note() {
        let a1 = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let a2 = proc(
            101,
            1,
            1005,
            "opencode HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock",
        );
        let procs = vec![
            a1.clone(),
            a2.clone(),
            proc(
                201,
                100,
                1010,
                "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_shared",
            ),
            proc(
                202,
                101,
                1015,
                "sh HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_shared",
            ),
        ];
        let sessions = vec![sess("ses_shared", None, "/w/repo", 900, 1015)];
        let res = pick_all(
            &[
                pane("t1", "/w/repo", Some(a1), None),
                pane("t2", "/w/repo", Some(a2), None),
            ],
            &procs,
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(res[0].session_id.as_deref(), Some("ses_shared"));
        assert_eq!(res[1].session_id, None);
        assert_eq!(res[1].note.as_deref(), Some(AMBIGUOUS_NOTE));
    }

    #[test]
    fn stale_evidence_older_than_agent_start_is_ignored() {
        let ap = proc(
            100,
            1,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let stale_dev = proc(
            201,
            1,
            990,
            "node dev.js HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_old",
        );
        let sessions = vec![sess("ses_old", None, "/w/repo", 800, 995)];
        let r1 = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), None)],
            &[ap.clone(), stale_dev],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r1[0].session_id, None, "pre-agent evidence must be ignored");

        // 1 s tolerance: start == agent.start - 1 s is accepted.
        let within_1s = proc(
            202,
            100,
            999,
            "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_old",
        );
        let r2 = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), None)],
            &[ap, within_1s],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r2[0].session_id.as_deref(), Some("ses_old"));
    }

    #[test]
    fn positional_dir_isolates_panes_and_allows_own_evidence() {
        let a_b = proc(
            100,
            1,
            1000,
            "opencode /w HC_TERMINAL_ID=tB HC_TERMINAL_SOCKET=/s.sock",
        );
        let a_a = proc(
            101,
            1,
            1005,
            "opencode HC_TERMINAL_ID=tA HC_TERMINAL_SOCKET=/s.sock",
        );
        let sessions = vec![sess("ses_B", None, "/w", 1000, 1005)];
        // After `opencode /w` calls chdir, tB's live pane.cwd is /w (same as tA).
        let r_live = pick_all(
            &[
                pane("tB", "/w", Some(a_b.clone()), None),
                pane("tA", "/w", Some(a_a.clone()), None),
            ],
            &[a_b.clone(), a_a.clone()],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r_live[0].session_id, None);
        assert_eq!(r_live[1].session_id, None, "A must NOT steal B's session");
        assert_eq!(r_live[1].note.as_deref(), Some(AMBIGUOUS_NOTE));

        // If pane cwd is still /v while argv says /w, dir is unknown (mismatch), turning off (c) for tA.
        let r_mismatch = pick_all(
            &[
                pane("tB", "/v", Some(a_b.clone()), None),
                pane("tA", "/w", Some(a_a.clone()), None),
            ],
            &[a_b.clone(), a_a.clone()],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r_mismatch[0].session_id, None);
        assert_eq!(
            r_mismatch[0].note.as_deref(),
            Some("cannot tell this pane's OpenCode directory")
        );
        assert_eq!(
            r_mismatch[1].session_id, None,
            "A must NOT steal B's session"
        );

        // Once B runs a tool in ses_B, B claims ses_B via own evidence even if dir was unknown.
        let ev_b = proc(
            201,
            100,
            1010,
            "sh HC_TERMINAL_ID=tB HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_B",
        );
        let r_ev = pick_all(
            &[
                pane("tB", "/v", Some(a_b.clone()), None),
                pane("tA", "/w", Some(a_a), None),
            ],
            &[a_b.clone(), ev_b],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r_ev[0].session_id.as_deref(), Some("ses_B"));
        assert_eq!(r_ev[1].session_id, None);

        // Plain pane in /v is alone in /v when B (live cwd=/w) runs `opencode /w`.
        let a_c = proc(
            102,
            1,
            1006,
            "opencode HC_TERMINAL_ID=tC HC_TERMINAL_SOCKET=/s.sock",
        );
        let sessions_vc = vec![
            sess("ses_B", None, "/w", 1000, 1005),
            sess("ses_C", None, "/v", 1006, 1007),
        ];
        let r_plain = pick_all(
            &[
                pane("tB", "/w", Some(a_b.clone()), None),
                pane("tC", "/v", Some(a_c.clone()), None),
            ],
            &[a_b, a_c],
            &sessions_vc,
            &HashSet::new(),
        );
        assert_eq!(r_plain[1].session_id.as_deref(), Some("ses_C"));
    }

    #[test]
    fn dot_positional_is_the_live_cwd_like_no_positional() {
        // `chdir(".")` cannot change the directory, so `opencode .` and `opencode ./` are as known as `opencode`.
        for cmd in [
            "opencode . HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
            "opencode ./ HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        ] {
            let a = proc(100, 1, 1000, cmd);
            let s = vec![sess("ses_dot", None, "/v/sub", 1000, 1001)];
            let r = pick_all(
                &[pane("t1", "/v/sub", Some(a.clone()), None)],
                &[a],
                &s,
                &HashSet::new(),
            );
            assert_eq!(r[0].session_id.as_deref(), Some("ses_dot"), "{cmd}");
        }
    }

    #[test]
    fn positional_dir_flags_relative_argv_and_unknown_flag_conservative() {
        // Relative positional (`../w` when live cwd is `/v/sub`) must be unknown (`None`), never joined again.
        let a_rel = proc(
            100,
            1,
            1000,
            "opencode -m openai/gpt-5 -s ses_rel -p hello ../w HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let s_rel = vec![sess("ses_rel", None, "/v/w", 900, 1000)];
        let r1 = pick_all(
            &[pane("t1", "/v/sub", Some(a_rel.clone()), None)],
            &[a_rel],
            &s_rel,
            &HashSet::new(),
        );
        assert_eq!(r1[0].session_id, None);
        assert_eq!(
            r1[0].note.as_deref(),
            Some("cannot tell this pane's OpenCode directory")
        );

        // `Proc.argv` handles spaces in an absolute directory matching live cwd.
        let mut a_sp = proc(
            101,
            1,
            1000,
            "opencode /tmp/my dir HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        a_sp.argv = vec!["opencode".into(), "/tmp/my dir".into()];
        let s_sp = vec![sess("ses_sp", None, "/tmp/my dir", 1000, 1001)];
        let r2 = pick_all(
            &[pane("t1", "/tmp/my dir", Some(a_sp.clone()), None)],
            &[a_sp],
            &s_sp,
            &HashSet::new(),
        );
        assert_eq!(r2[0].session_id.as_deref(), Some("ses_sp"));

        // `opencode mini` runs in pane cwd (not `<cwd>/mini`).
        let a_mini = proc(
            102,
            1,
            1000,
            "opencode mini -m openai/gpt-5 HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let s_mini = vec![sess("ses_m", None, "/v", 1000, 1001)];
        let r3 = pick_all(
            &[pane("t1", "/v", Some(a_mini.clone()), None)],
            &[a_mini],
            &s_mini,
            &HashSet::new(),
        );
        assert_eq!(r3[0].session_id.as_deref(), Some("ses_m"));

        // Unknown flag -> UNKNOWN directory -> refuse heuristic (c) and /new override for the group.
        let a_unk = proc(
            103,
            1,
            1000,
            "opencode --future-flag foo HC_TERMINAL_ID=tB HC_TERMINAL_SOCKET=/s.sock",
        );
        let a_plain = proc(
            104,
            1,
            1001,
            "opencode HC_TERMINAL_ID=tA HC_TERMINAL_SOCKET=/s.sock",
        );
        let a_sticky = proc(
            105,
            1,
            1002,
            "opencode HC_TERMINAL_ID=tS HC_TERMINAL_SOCKET=/s.sock",
        );
        let s_unk = vec![
            sess("ses_new_w", None, "/w", 1001, 1005),
            sess("ses_old_z", None, "/z", 900, 1000),
            sess("ses_new_z", None, "/z", 1003, 1005),
        ];
        let r4 = pick_all(
            &[
                pane("tB", "/v", Some(a_unk.clone()), None),
                pane("tA", "/w", Some(a_plain.clone()), None),
                pane("tS", "/z", Some(a_sticky.clone()), Some("ses_old_z")),
            ],
            &[a_unk, a_plain, a_sticky],
            &s_unk,
            &HashSet::new(),
        );
        assert_eq!(
            r4[0].note.as_deref(),
            Some("cannot tell this pane's OpenCode directory")
        );
        assert_eq!(
            r4[1].session_id, None,
            "heuristic (c) refused when another pane's dir is unknown"
        );
        assert_eq!(
            r4[2].session_id.as_deref(),
            Some("ses_old_z"),
            "/new override refused when another pane's dir is unknown"
        );
    }

    #[test]
    fn relative_after_chdir_and_multiword_prompt_fail_closed() {
        // `opencode sub` started in `/v` has live pane.cwd `/v/sub`: relative arg must give unknown dir,
        // and a second pane in `/v/sub` must NOT get its session via (c).
        let a_sub = proc(
            100,
            1,
            1000,
            "opencode sub HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let a_other = proc(
            101,
            1,
            1001,
            "opencode HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock",
        );
        let sessions = vec![sess("ses_sub", None, "/v/sub", 1000, 1005)];
        let r_rel = pick_all(
            &[
                pane("t1", "/v/sub", Some(a_sub.clone()), None),
                pane("t2", "/v/sub", Some(a_other.clone()), None),
            ],
            &[a_sub, a_other],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r_rel[0].session_id, None);
        assert_eq!(
            r_rel[0].note.as_deref(),
            Some("cannot tell this pane's OpenCode directory")
        );
        assert_eq!(r_rel[1].session_id, None);

        // `opencode -p hello world` splits in ps line -> `world` looks positional -> unknown dir.
        let a_prompt = proc(
            102,
            1,
            1000,
            "opencode -p hello world HC_TERMINAL_ID=tP HC_TERMINAL_SOCKET=/s.sock",
        );
        let s_p = vec![sess("ses_p", None, "/v", 1000, 1005)];
        let r_p = pick_all(
            &[pane("tP", "/v", Some(a_prompt.clone()), None)],
            &[a_prompt],
            &s_p,
            &HashSet::new(),
        );
        assert_eq!(r_p[0].session_id, None);
        assert_eq!(
            r_p[0].note.as_deref(),
            Some("cannot tell this pane's OpenCode directory")
        );
    }

    #[test]
    fn missing_boolean_flags_and_lowercase_env_tokens_keep_known_dir() {
        for cmd in [
            "opencode --yolo HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
            "opencode --dangerously-skip-permissions HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
            "opencode mini --demo HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
            "opencode http_proxy=http://127.0.0.1:8080 npm_config_x=1 HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        ] {
            let ap = proc(100, 1, 1000, cmd);
            let sessions = vec![sess("ses_ok", None, "/v", 1000, 1005)];
            let r = pick_all(
                &[pane("t1", "/v", Some(ap.clone()), None)],
                &[ap],
                &sessions,
                &HashSet::new(),
            );
            assert_eq!(r[0].session_id.as_deref(), Some("ses_ok"), "cmd: {cmd}");
        }
    }

    #[test]
    fn non_directory_positional_is_unknown_and_unknown_dir_still_accepts_own_evidence() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("note.txt");
        std::fs::write(&file, "hi").unwrap();
        let file_s = file.to_string_lossy().into_owned();
        let ap_file = proc(
            100,
            1,
            1000,
            &format!("opencode {file_s} HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock"),
        );
        let s_file = vec![sess("ses_f", None, &file_s, 1000, 1005)];
        let r_file = pick_all(
            &[pane("t1", &file_s, Some(ap_file.clone()), None)],
            &[ap_file],
            &s_file,
            &HashSet::new(),
        );
        assert_eq!(r_file[0].session_id, None);
        assert_eq!(
            r_file[0].note.as_deref(),
            Some("cannot tell this pane's OpenCode directory")
        );

        let ap_unk = proc(
            101,
            1,
            1000,
            "opencode --future-flag foo HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock",
        );
        let ev = proc(
            201,
            101,
            1010,
            "sh HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_ev",
        );
        let s_ev = vec![sess("ses_ev", None, "/other/place", 900, 1010)];
        let r_ev = pick_all(
            &[pane("t2", "/v", Some(ap_unk.clone()), None)],
            &[ap_unk, ev],
            &s_ev,
            &HashSet::new(),
        );
        assert_eq!(r_ev[0].session_id.as_deref(), Some("ses_ev"));
    }
}
