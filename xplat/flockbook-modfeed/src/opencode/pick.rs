//! Pure session selection for OpenCode panes: tool-process evidence (a), sticky (b) with `/new` override,
//! argv `-s/--session` seed, and narrow single-pane heuristic (c). Fails closed rather than guessing.

use crate::opencode::db::SessionRow;
use herdr_core::resolver::Proc;
use std::collections::HashSet;

pub const AMBIGUOUS_NOTE: &str = "several OpenCode sessions here; cannot tell which one is this pane's";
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

pub fn norm_dir(raw: &str) -> String {
    raw.to_string()
}

pub fn pick_all(
    panes: &[PaneInput],
    _procs: &[Proc],
    _sessions: &[SessionRow],
    _claimed: &HashSet<String>,
) -> Vec<PickResult> {
    panes
        .iter()
        .map(|p| PickResult {
            terminal_id: p.terminal_id.clone(),
            session_id: None,
            note: Some("stub".into()),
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

    fn sess(id: &str, parent_id: Option<&str>, dir: &str, created_s: i64, updated_s: i64) -> SessionRow {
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
        let ap = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let procs = vec![
            ap.clone(),
            proc(201, 100, 1010, "sh -c old HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_old"),
            proc(202, 100, 1020, "sh -c new HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_new"),
        ];
        let sessions = vec![
            sess("ses_old", None, "/w/repo", 900, 1010),
            sess("ses_new", None, "/w/repo", 950, 1020),
        ];
        let res = pick_all(&[pane("t1", "/w/repo", Some(ap), None)], &procs, &sessions, &HashSet::new());
        assert_eq!(res[0].session_id.as_deref(), Some("ses_new"));
    }

    #[test]
    fn subagent_tool_env_maps_to_root_session() {
        let ap = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let procs = vec![
            ap.clone(),
            proc(201, 100, 1020, "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_sub2"),
        ];
        let sessions = vec![
            sess("ses_root", None, "/w/repo", 900, 1020),
            sess("ses_sub1", Some("ses_root"), "/w/repo", 950, 1020),
            sess("ses_sub2", Some("ses_sub1"), "/w/repo", 960, 1020),
        ];
        let res = pick_all(&[pane("t1", "/w/repo", Some(ap.clone()), None)], &procs, &sessions, &HashSet::new());
        assert_eq!(res[0].session_id.as_deref(), Some("ses_root"));

        // Cycle in parent_id (loop guard 32) fails closed.
        let bad_sessions = vec![
            sess("ses_a", Some("ses_b"), "/w/repo", 900, 1020),
            sess("ses_b", Some("ses_a"), "/w/repo", 900, 1020),
        ];
        let p2 = proc(201, 100, 1020, "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_a");
        let res_cycle = pick_all(&[pane("t1", "/w/repo", Some(ap.clone()), None)], &[ap, p2], &bad_sessions, &HashSet::new());
        assert_eq!(res_cycle[0].session_id, None);
    }

    #[test]
    fn two_panes_same_cwd_with_evidence_for_each() {
        let a1 = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let a2 = proc(101, 1, 1005, "opencode HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock");
        let procs = vec![
            a1.clone(),
            a2.clone(),
            proc(201, 100, 1010, "bash HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_A"),
            proc(202, 101, 1015, "bash HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_B"),
        ];
        let sessions = vec![
            sess("ses_A", None, "/w/repo", 900, 1010),
            sess("ses_B", None, "/w/repo", 905, 1015),
        ];
        let res = pick_all(
            &[pane("t1", "/w/repo", Some(a1), None), pane("t2", "/w/repo", Some(a2), None)],
            &procs,
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(res[0].session_id.as_deref(), Some("ses_A"));
        assert_eq!(res[1].session_id.as_deref(), Some("ses_B"));
    }

    #[test]
    fn terminal_id_equal_but_socket_different_no_evidence() {
        let ap = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/sock1");
        let other = proc(101, 1, 1005, "opencode --mini"); // outside client forces heuristic off
        let tool = proc(201, 100, 1010, "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/sock2 OPENCODE_SESSION_ID=ses_1");
        let sessions = vec![sess("ses_1", None, "/w/repo", 1000, 1010)];
        let res = pick_all(&[pane("t1", "/w/repo", Some(ap), None)], &[other, tool], &sessions, &HashSet::new());
        assert_eq!(res[0].session_id, None);
    }

    #[test]
    fn env_text_inside_argv_uses_last_match() {
        let ap = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t_fake HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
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
        let res = pick_all(&[pane("t1", "/w/repo", Some(ap.clone()), None)], &[ap, tool], &sessions, &HashSet::new());
        assert_eq!(res[0].session_id.as_deref(), Some("ses_right"));
    }

    #[test]
    fn same_start_conflicting_roots_gives_none() {
        let ap = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let procs = vec![
            ap.clone(),
            proc(201, 100, 1010, "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_1"),
            proc(202, 100, 1010, "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_2"),
            proc(300, 1, 1001, "opencode mini"), // prevents heuristic (c)
        ];
        let sessions = vec![
            sess("ses_1", None, "/w/repo", 900, 1010),
            sess("ses_2", None, "/w/repo", 900, 1010),
        ];
        let res = pick_all(&[pane("t1", "/w/repo", Some(ap), None)], &procs, &sessions, &HashSet::new());
        assert_eq!(res[0].session_id, None);
    }

    #[test]
    fn sticky_across_rechecks_and_evidence_replaces_sticky() {
        let ap = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let outside = proc(300, 1, 900, "opencode mini");
        let sessions = vec![
            sess("ses_1", None, "/w/repo", 900, 1000),
            sess("ses_2", None, "/w/repo", 950, 1020),
        ];
        // No evidence, outside client exists, but sticky keeps ses_1!
        let r1 = pick_all(
            &[pane("t1", "/w/repo", Some(ap.clone()), Some("ses_1"))],
            &[ap.clone(), outside.clone()],
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(r1[0].session_id.as_deref(), Some("ses_1"));

        // Valid evidence naming ses_2 replaces sticky ses_1!
        let ev = proc(201, 100, 1020, "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_2");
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
        // When agent restarted, caller passes prev_session: None (same_agent is false).
        let ap = proc(105, 1, 1050, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let outside = proc(300, 1, 900, "opencode mini");
        let sessions = vec![sess("ses_1", None, "/w/repo", 900, 1000)];
        let r = pick_all(&[pane("t1", "/w/repo", Some(ap.clone()), None)], &[ap, outside], &sessions, &HashSet::new());
        assert_eq!(r[0].session_id, None);
    }

    #[test]
    fn heuristic_allowed_with_one_pane_and_no_outside_client() {
        let ap = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let serve = proc(50, 1, 500, "opencode serve"); // serve excluded!
        let sessions = vec![sess("ses_1", None, "/w/repo", 1000, 999)]; // within 2 s slack (1000 - 2)
        let r = pick_all(&[pane("t1", "/w/repo", Some(ap.clone()), None)], &[ap, serve], &sessions, &HashSet::new());
        assert_eq!(r[0].session_id.as_deref(), Some("ses_1"));
    }

    #[test]
    fn heuristic_refused_with_extra_opencode_mini() {
        let ap = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let mini = proc(101, 1, 1001, "opencode mini");
        let sessions = vec![sess("ses_1", None, "/w/repo", 1000, 1005)];
        let r = pick_all(&[pane("t1", "/w/repo", Some(ap.clone()), None)], &[ap, mini], &sessions, &HashSet::new());
        assert_eq!(r[0].session_id, None);
        assert_eq!(r[0].note.as_deref(), Some(AMBIGUOUS_NOTE));
    }

    #[test]
    fn heuristic_refused_with_two_panes_in_cwd_or_two_candidates() {
        let a1 = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let a2 = proc(101, 1, 1005, "opencode HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock");
        let s1 = vec![sess("ses_1", None, "/w/repo", 1000, 1006)];
        let r_two_panes = pick_all(
            &[pane("t1", "/w/repo", Some(a1.clone()), None), pane("t2", "/w/repo", Some(a2.clone()), None)],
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
        let r_two_sess = pick_all(&[pane("t1", "/w/repo", Some(a1.clone()), None)], &[a1], &s2, &HashSet::new());
        assert_eq!(r_two_sess[0].session_id, None);
        assert_eq!(r_two_sess[0].note.as_deref(), Some(AMBIGUOUS_NOTE));
    }

    #[test]
    fn heuristic_ignores_archived_and_subagent_candidates() {
        let ap = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let mut arch = sess("ses_arch", None, "/w/repo", 1000, 1005);
        arch.time_archived = Some(1006);
        let sub = sess("ses_sub", Some("ses_arch"), "/w/repo", 1000, 1005);
        let live = sess("ses_live", None, "/w/repo", 1000, 1005);
        let r = pick_all(&[pane("t1", "/w/repo", Some(ap.clone()), None)], &[ap], &[arch, sub, live], &HashSet::new());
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

        let ap = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let sessions = vec![sess("ses_sym", None, &format!("{}/", real.to_string_lossy()), 1000, 1005)];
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
        let ap = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let sessions = vec![
            sess("ses_1", None, "/w/repo", 1000, 1005),
            sess("ses_2", None, "/w/repo", 1001, 1006),
        ];
        let claimed = HashSet::from(["ses_1".to_string()]);
        let r = pick_all(&[pane("t1", "/w/repo", Some(ap.clone()), None)], &[ap], &sessions, &claimed);
        assert_eq!(r[0].session_id.as_deref(), Some("ses_2"));
    }

    #[test]
    fn evidence_pass_runs_before_sticky_so_sticky_cannot_starve_evidence() {
        // Pane B (earlier) is sticky on ses_S; Pane A (later) has direct tool evidence for ses_S.
        let a_b = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=tB HC_TERMINAL_SOCKET=/s.sock");
        let a_a = proc(101, 1, 1010, "opencode HC_TERMINAL_ID=tA HC_TERMINAL_SOCKET=/s.sock");
        let ev_a = proc(201, 101, 1020, "sh HC_TERMINAL_ID=tA HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_S");
        let sessions = vec![sess("ses_S", None, "/w/repo", 900, 1020)];
        let res = pick_all(
            &[pane("tB", "/w/repo", Some(a_b.clone()), Some("ses_S")), pane("tA", "/w/repo", Some(a_a.clone()), None)],
            &[a_b, a_a, ev_a],
            &sessions,
            &HashSet::new(),
        );
        let map: std::collections::HashMap<_, _> = res.into_iter().map(|r| (r.terminal_id, r.session_id)).collect();
        assert_eq!(map["tA"].as_deref(), Some("ses_S"));
        assert_eq!(map["tB"], None);
    }

    #[test]
    fn new_override_replaces_sticky_without_tool_call() {
        let ap = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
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
        // B1 test: opencode -s ses_X at start -> seed ses_X on first pick.
        let ap = proc(100, 1, 1000, "opencode -s ses_X HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let s1 = vec![sess("ses_X", None, "/w/repo", 900, 1000)];
        let r1 = pick_all(&[pane("t1", "/w/repo", Some(ap.clone()), None)], &[ap.clone()], &s1, &HashSet::new());
        assert_eq!(r1[0].session_id.as_deref(), Some("ses_X"));

        // User runs /new -> ses_Z created; later tool in ses_Z ran and ended (now sticky ses_Z, no tool proc left).
        let s2 = vec![
            sess("ses_X", None, "/w/repo", 900, 1000),
            sess("ses_Z", None, "/w/repo", 1020, 1030),
        ];
        // Even with an outside client so heuristic is off, sticky ses_Z must NOT flip back to argv ses_X!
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
        let a1 = proc(100, 1, 1000, "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock");
        let a2 = proc(101, 1, 1005, "opencode HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock");
        let procs = vec![
            a1.clone(),
            a2.clone(),
            proc(201, 100, 1010, "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_shared"),
            proc(202, 101, 1015, "sh HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_shared"),
        ];
        let sessions = vec![sess("ses_shared", None, "/w/repo", 900, 1015)];
        let res = pick_all(
            &[pane("t1", "/w/repo", Some(a1), None), pane("t2", "/w/repo", Some(a2), None)],
            &procs,
            &sessions,
            &HashSet::new(),
        );
        assert_eq!(res[0].session_id.as_deref(), Some("ses_shared"));
        assert_eq!(res[1].session_id, None);
        assert_eq!(res[1].note.as_deref(), Some(AMBIGUOUS_NOTE));
    }
}
