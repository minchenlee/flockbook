//! Ports of the HerdrKitChecks that reach `SessionResolver` (synthetic fixtures; process lists injected).

use super::*;
use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

fn set(xs: &[&str]) -> HashSet<String> {
    xs.iter().map(|s| s.to_string()).collect()
}

fn tmp() -> (tempfile::TempDir, String) {
    let t = tempfile::tempdir().unwrap();
    let s = t.path().to_string_lossy().into_owned();
    (t, s)
}

fn set_mtime(p: &str, t: Date) {
    let f = fs::File::options().write(true).open(p).or_else(|_| fs::File::open(p)).unwrap();
    f.set_modified(SystemTime::from(t)).unwrap();
}

fn iso(t: Date) -> String {
    t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// `EEE MMM d HH:mm:ss yyyy` in UTC, as Claude Code writes `procStart`.
fn lstart_utc(t: Date) -> String {
    t.format("%a %b %-d %H:%M:%S %Y").to_string()
}

fn rollout_name(t: Date, id: &str) -> String {
    format!("rollout-{}-{id}.jsonl", t.with_timezone(&Local).format("%Y-%m-%dT%H-%M-%S"))
}

fn proc_(pid: i32, ppid: i32, start: Date, line: &str) -> Proc {
    Proc { pid, ppid, start, line: line.into(), argv: vec![] }
}

/// A process whose source gives its argv apart (Windows), followed by `env` in `line`.
fn proc_argv(pid: i32, ppid: i32, start: Date, argv: &[&str], env: &str) -> Proc {
    let line = [argv.join(" "), env.to_string()].join(" ");
    Proc { pid, ppid, start, line: line.trim_end().into(), argv: argv.iter().map(|a| a.to_string()).collect() }
}

fn resolver(dirs: impl FnOnce(&mut SessionResolver)) -> SessionResolver {
    let mut r = SessionResolver::new("/nonexistent");
    r.open_files = Box::new(|_| vec![]);
    dirs(&mut r);
    r
}

// MARK: checksSessionFallback (ChecksAgents)

#[test]
fn session_fallback_pure_parts() {
    let sock = "/home/u/.config/herdr/herdr.sock";
    let other = "/home/u/.config/herdr/sessions/t/herdr.sock";
    let ps = format!(
        "  100     1 Sat Oct 10 13:50:00 2026     -zsh HERDR_PANE_ID=w1:p1 HERDR_SOCKET_PATH={sock} TERM=x
  101   100 Sat Oct 10 13:55:02 2026     codex HERDR_PANE_ID=w1:p1 HERDR_SOCKET_PATH={sock} TERM=x
  102   101 Sat Oct 10 13:56:00 2026     /bin/zsh -c ls HERDR_PANE_ID=w1:p1 HERDR_SOCKET_PATH={sock}
  103   100 Sat Oct 10 13:51:00 2026     vim HERDR_PANE_ID=w1:p1 HERDR_SOCKET_PATH={sock}
  200     1 Sat Oct 10 13:40:00 2026     -zsh HERDR_PANE_ID=w1:p1 HERDR_SOCKET_PATH={other}
  201   200 Sat Oct 10 13:59:00 2026     codex HERDR_PANE_ID=w1:p1 HERDR_SOCKET_PATH={other}
  300     1 Sat Oct 10 13:40:00 2026     -zsh HERDR_PANE_ID=w1:p10 HERDR_SOCKET_PATH={sock}
  301   300 Sat Oct 10 14:00:00 2026     codex HERDR_PANE_ID=w1:p10 HERDR_SOCKET_PATH={sock}
  garbage line"
    );
    let procs = parse_ps(&ps);
    assert_eq!(procs.len(), 8, "resolver: ps lines parsed");
    assert_eq!(procs[2].line, format!("/bin/zsh -c ls HERDR_PANE_ID=w1:p1 HERDR_SOCKET_PATH={sock}"));
    assert_eq!(agent_process("w1:p1", sock, &procs).map(|p| p.pid), Some(101), "newest shell child of the pane, this session only");
    assert_eq!(agent_process("w1:p1", other, &procs).map(|p| p.pid), Some(201), "other session's pane is separate");
    assert_eq!(agent_process("w1:p10", sock, &procs).map(|p| p.pid), Some(301), "w1:p1 does not match w1:p10");
    assert_eq!(agent_process("w9:p9", sock, &procs), None, "unknown pane");
    assert_eq!(subtree(101, &procs).into_iter().collect::<HashSet<_>>(), [101, 102].into_iter().collect(), "process subtree");

    let h = home_dir();
    let ro = format!("{h}/.codex/sessions/2026/10/10/rollout-2026-10-10T13-55-04-abc.jsonl");
    assert_eq!(log_path(&[format!("{h}/.codex/logs_2.sqlite"), ro.clone(), ro.clone()], "codex", None, &h), Some(ro.clone()), "open rollout");
    assert_eq!(
        log_path(&[ro.clone(), format!("{h}/.codex/sessions/2026/10/10/rollout-2026-10-10T14-00-00-def.jsonl")], "codex", None, &h),
        None,
        "two open rollouts: no guess"
    );
    assert!(
        log_path(std::slice::from_ref(&ro), "claude", None, &h).is_none() && log_path(&[format!("{h}/.claude/projects/x/id.jsonl")], "claude", None, &h).is_some(),
        "log kind per agent"
    );
    assert!(
        is_claimed(&ro, &set(&["abc"])) && is_claimed(&ro, &set(&[&ro])) && !is_claimed(&ro, &set(&["bc"])) && !is_claimed(&ro, &set(&[])),
        "claimed by id or path"
    );

    // codex cwd + start match on a temp sessions tree (synthetic meta lines)
    let (_t, root) = tmp();
    let start = DateTime::<Utc>::from_timestamp(1_791_000_000, 0).unwrap();
    let day = day_folder(&root, local_naive(start).date());
    fs::create_dir_all(&day).unwrap();
    let roll = |dt: i64, id: &str, cwd: &str| {
        let t = start + Duration::seconds(dt);
        let p = format!("{day}/{}", rollout_name(t, id));
        let meta = format!(
            r#"{{"timestamp":"x","type":"session_meta","payload":{{"id":"{id}","timestamp":"{}","cwd":"{cwd}"}}}}"#,
            iso(t)
        ) + "\n";
        fs::write(&p, meta).unwrap();
        p
    };
    roll(-600, "old", "/w/a");
    let hit = roll(2, "hit", "/w/a");
    roll(5, "elsewhere", "/w/b");
    assert_eq!(codex_meta(&hit).map(|m| m.0), Some("/w/a".into()), "codex session_meta read");
    let now = start + Duration::seconds(60);
    assert_eq!(codex_candidates(&root, "/w/a", start, now), vec![hit.clone()], "codex cwd + start: one match");
    assert_eq!(codex_candidates(&root, "/w/a/", start, now), vec![hit.clone()], "cwd compared standardized");
    roll(30, "second", "/w/a");
    assert_eq!(codex_candidates(&root, "/w/a", start, now).len(), 2, "two matches are both returned (caller refuses)");
}

#[test]
fn parse_ps_in_a_zone() {
    let procs = parse_ps_in("  7  1 Thu Jan  1 00:00:20 2026 agy TERM=x\n", &Utc);
    assert_eq!(procs.len(), 1);
    assert_eq!(procs[0].start, DateTime::<Utc>::from_timestamp(1_767_225_620, 0).unwrap());
    assert_eq!(procs[0].line, "agy TERM=x");
    // Weekday name checked, not against the date; bad month or time: skipped.
    assert_eq!(parse_ps_in("7 1 Mon Jan 1 00:00:20 2026 x", &Utc).len(), 1);
    assert_eq!(parse_ps_in("7 1 Xyz Jan 1 00:00:20 2026 x", &Utc).len(), 0);
    assert_eq!(parse_ps_in("7 1 Thu Foo 1 00:00:20 2026 x", &Utc).len(), 0);
    assert_eq!(parse_ps_in("7 1 Thu Jan 1 00:00 2026 x", &Utc).len(), 0);
    assert_eq!(parse_ps_in("7 1 Thu Jan 1 00:00:20 2026", &Utc).len(), 0);
}

// MARK: checksTeammateSession (ChecksAgents)

const META: &str = r#"{"type":"agent-setting","sessionId":"s"}"#;
const MATE: &str = r#"{"type":"user","sessionId":"s","teamName":"team-1","agentName":"helper","message":{"role":"user","content":"hi"}}"#;
const LEAD: &str = r#"{"type":"user","sessionId":"s","message":{"role":"user","content":"hi"}}"#;

fn data(ls: &[&str]) -> Vec<u8> {
    (ls.join("\n") + "\n").into_bytes()
}

#[test]
fn teammate_verdict_pure() {
    assert_eq!(teammate_verdict(&data(&[META, MATE])), Some(true), "a message line with teamName and agentName marks a teammate log");
    assert_eq!(teammate_verdict(&data(&[META, LEAD, MATE])), Some(false), "the first message line decides (a lead log)");
    assert!(teammate_verdict(&data(&[META])).is_none() && teammate_verdict(b"").is_none(), "no message line yet: not decided");
    let cut = |s: &str| (META.to_string() + "\n" + s).into_bytes();
    let big = "x".repeat(4096);
    assert_eq!(
        teammate_verdict(&cut(
            &(r#"{"parentUuid":null,"isSidechain":false,"teamName":"team-1","agentName":"helper","type":"user","message":{"role":"user","content":""#
                .to_string()
                + &big)
        )),
        Some(true),
        "a cut first message line with teamName and agentName marks a teammate log"
    );
    assert_eq!(
        teammate_verdict(&cut(r#"{"parentUuid":null,"isSidechain":false,"teamName":"team-1""#)),
        None,
        "a first line not yet whole is not decided"
    );
}

#[test]
fn teammate_leads() {
    let (_t, root) = tmp();
    // Lead paths come back standardized: `/` on Windows too.
    let root = if cfg!(windows) { root.replace('\\', "/") } else { root };
    let projects = format!("{root}/projects");
    let dir = format!("{projects}/-w-proj");
    fs::create_dir_all(&dir).unwrap();
    let log = |id: &str, ls: &[&str]| {
        let p = format!("{dir}/{id}.jsonl");
        fs::write(&p, ls.join("\n") + "\n").unwrap();
        p
    };
    let lead1 = log("lead1", &[META, LEAD]);
    let lead2 = log("lead2", &[META, LEAD]);
    log("mate1", &[META, MATE]);
    log("new1", &[META]);
    let mut r = resolver(|r| r.projects_dir = projects.clone());
    let ask = |p: &str, s: &str| LeadAsk::new(p, s);
    let swap = |t: &str, l: Option<&str>| LeadSwap { teammate: t.into(), lead: l.map(String::from) };
    let one = |k: &str, v: LeadSwap| -> HashMap<String, LeadSwap> { [(k.to_string(), v)].into_iter().collect() };

    let cold = r.leads(&[ask("w1:p1", "mate1")], &set(&["mate1"]));
    assert!(cold.swaps == one("w1:p1", swap("mate1", None)) && cold.leads.is_empty(), "a teammate log and no lead seen yet: no log");
    let first = r.leads(&[ask("w1:p1", "lead1")], &set(&["lead1"]));
    assert!(first.swaps.is_empty() && first.leads == set(&["lead1"]), "a lead log herdr names is shown");
    assert_eq!(r.leads(&[ask("w1:p1", "mate1")], &set(&["mate1"])).swaps, one("w1:p1", swap("mate1", Some(&lead1))), "the last lead stands in");
    assert_eq!(r.leads(&[ask("w1:p1", "new1")], &set(&["new1"])).swaps, one("w1:p1", swap("new1", Some(&lead1))), "an undecided log is not shown either");
    assert_eq!(r.leads(&[ask("w1:p1", "gone1")], &set(&["gone1"])).swaps, one("w1:p1", swap("gone1", Some(&lead1))), "a log not found yet is not shown either");
    assert_eq!(
        r.leads(&[ask("w1:p1", "mate1"), ask("w1:p2", "lead1")], &set(&["mate1", "lead1"])).swaps,
        one("w1:p1", swap("mate1", None)),
        "the last lead, now another pane's (by id), is not shown twice"
    );
    r.leads(&[ask("w1:p1", "lead1")], &set(&["lead1"]));
    let other_way = format!("{root}/projects/./-w-proj/lead1.jsonl");
    assert_eq!(
        r.leads(&[ask("w1:p1", "mate1"), ask("w1:p2", "lead2")], &set(&["mate1", &other_way])).swaps["w1:p1"].lead,
        None,
        "the last lead, now another pane's (by a path written another way), is not shown twice"
    );

    // Long lines before the first message line are skipped, not undecided.
    let shape = r#"{"type":"api-request-shape","sessionId":"s","shape":""#.to_string() + &"q".repeat(100_000) + r#""}"#;
    log("longhead1", &[META, &shape, LEAD]);
    assert_eq!(r.leads(&[ask("w4:p1", "longhead1")], &set(&["longhead1"])).leads, set(&["longhead1"]), "long lines then a lead line");
    log("longmate1", &[META, &shape, MATE]);
    assert_eq!(r.leads(&[ask("w4:p1", "longmate1")], &set(&["longmate1"])).swaps["w4:p1"].teammate, "longmate1", "long lines then a teammate line");

    // A verdict holds for one file: a log replaced, or rewritten shorter, is judged again.
    r.leads(&[ask("w2:p1", "lead2")], &set(&["lead2"]));
    let swap_file = lead2.clone() + ".new";
    fs::write(&swap_file, data(&[META, MATE])).unwrap();
    fs::rename(&swap_file, &lead2).unwrap();
    assert_eq!(r.leads(&[ask("w2:p1", "lead2")], &set(&["lead2"])).swaps["w2:p1"].teammate, "lead2", "a lead log replaced by a teammate's is judged again");
    let shrink = log("shrink1", &[META, &(LEAD.to_string() + &" ".repeat(400))]);
    r.leads(&[ask("w3:p1", "shrink1")], &set(&["shrink1"]));
    fs::write(&shrink, data(&[META, MATE])).unwrap(); // same file, truncated and rewritten
    assert_eq!(r.leads(&[ask("w3:p1", "shrink1")], &set(&["shrink1"])).swaps["w3:p1"].teammate, "shrink1", "a log rewritten shorter is judged again");

    // The last lead is judged again before it stands in.
    let back = log("back1", &[META, LEAD]);
    r.leads(&[ask("w5:p1", "back1")], &set(&["back1"]));
    fs::write(back.clone() + ".new", data(&[META, MATE])).unwrap();
    fs::rename(back.clone() + ".new", &back).unwrap();
    assert_eq!(r.leads(&[ask("w5:p1", "mate1")], &set(&["mate1"])).swaps["w5:p1"].lead, None, "a last lead that is now a teammate's log is not shown");

    // Grown, then cut back shorter (but longer than at first): judged again.
    let grown = log("grown1", &[META, LEAD]);
    r.leads(&[ask("w6:p1", "grown1")], &set(&["grown1"]));
    fs::write(&grown, [data(&[META, LEAD]), " ".repeat(10_000).into_bytes()].concat()).unwrap();
    r.leads(&[ask("w6:p1", "grown1")], &set(&["grown1"]));
    fs::write(&grown, [data(&[META, MATE]), " ".repeat(1000).into_bytes()].concat()).unwrap();
    assert_eq!(r.leads(&[ask("w6:p1", "grown1")], &set(&["grown1"])).swaps["w6:p1"].teammate, "grown1", "a log cut shorter than when last seen is judged again");

    // An undecided log is read again only when it changes; one undecided after the read limit stays so.
    let mut rc = resolver(|r| {
        r.projects_dir = projects.clone();
        r.verdict_cap = 1024;
    });
    let waiting = log("wait1", &[META]);
    rc.leads(&[ask("w7:p1", "wait1")], &set(&[]));
    rc.leads(&[ask("w7:p1", "wait1")], &set(&[]));
    assert_eq!(rc.verdict_reads(), 1, "an unchanged undecided log is not read again");
    append(&waiting, &(LEAD.to_string() + "\n"));
    assert_eq!(rc.leads(&[ask("w7:p1", "wait1")], &set(&[])).leads, set(&["wait1"]), "an undecided log that grew is read again");
    let long_pre = log("long1", &[META, &(r#"{"type":"api-request-shape","shape":""#.to_string() + &"q".repeat(4000) + r#""}"#)]);
    rc.leads(&[ask("w7:p2", "long1")], &set(&[]));
    let before = rc.verdict_reads();
    append(&long_pre, &(LEAD.to_string() + "\n"));
    let pass = rc.leads(&[ask("w7:p2", "long1")], &set(&[]));
    assert!(
        pass.swaps["w7:p2"] == swap("long1", None) && pass.leads.is_empty() && rc.verdict_reads() == before,
        "a log undecided after the read limit stays undecided and is not read again"
    );
}

fn append(p: &str, s: &str) {
    use std::io::Write;
    fs::OpenOptions::new().append(true).open(p).unwrap().write_all(s.as_bytes()).unwrap();
}

// MARK: checksContinuedIn (the resolver part)

#[test]
fn continued_teammate_log_is_a_lead() {
    let (_t, root) = tmp();
    let projects = format!("{root}/projects");
    let dir = format!("{projects}/-w-proj");
    fs::create_dir_all(&dir).unwrap();
    let next = |from: &str, to: &str| {
        format!(r#"{{"type":"continued-in","timestamp":"2026-10-30T06:54:55.989Z","sessionId":"{from}","continuedInSessionId":"{to}"}}"#)
    };
    fs::write(format!("{dir}/old1.jsonl"), data(&[MATE, &next("old1", "mid1")])).unwrap();
    fs::write(format!("{dir}/mid1.jsonl"), data(&[LEAD, &next("mid1", "new1")])).unwrap();
    fs::write(format!("{dir}/new1.jsonl"), data(&[LEAD])).unwrap();
    let mut r = resolver(|r| r.projects_dir = projects.clone());
    let pass = r.leads(&[LeadAsk::new("w1:p1", "old1")], &set(&["old1"]));
    assert!(pass.swaps.is_empty() && pass.leads == set(&["old1"]), "a teammate's old log continued as a lead's is shown");
}

// MARK: checksCodexForeignClaim (ChecksCodexClaim)

#[test]
fn codex_foreign_claim() {
    let (_t, root) = tmp();
    let start = Utc::now() - Duration::seconds(120);
    let t = start + Duration::seconds(5);
    let day = day_folder(&root, local_naive(t).date());
    fs::create_dir_all(&day).unwrap();
    let id = "01a192a3-11b5-78a2-9440-4e4d9874a762";
    let path = format!("{day}/{}", rollout_name(t, id));
    let meta = format!(r#"{{"timestamp":"x","type":"session_meta","payload":{{"id":"{id}","timestamp":"{}","cwd":"/w/desk"}}}}"#, iso(t)) + "\n";
    fs::write(&path, meta).unwrap();
    let procs = vec![proc_(900_001, 1, start, "node /opt/bin/codex HC_TERMINAL_ID=t3")];
    let need = Need::new("hc:t3", "codex", "/w/desk", vec![900_001]);
    let resolve = |claimed_cwd: &[(&str, &str)]| {
        let mut r = resolver(|r| r.codex_dir = root.clone());
        let cc: HashMap<String, String> = claimed_cwd.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        r.resolve_with(std::slice::from_ref(&need), &set(&[id]), &cc, Some(&procs)).get("hc:t3").cloned()
    };
    assert_eq!(resolve(&[(id, "/w/other/in-ac")]), Some(path), "a claim from a pane in another cwd does not hide the matching rollout");
    assert_eq!(resolve(&[(id, "/w/desk")]), None, "a claim from a pane in the rollout's cwd still counts");
    assert_eq!(resolve(&[]), None, "a claim without a known cwd still counts");
}

// MARK: checksPiSession, checksPiTwoInOneCwd, checksHCResolverNewProgram (ChecksPiSession)

fn pi_head(id: &str, started: Date, cwd: &str) -> String {
    // cwd as a JSON string: a Windows path has backslashes
    format!(r#"{{"type":"session","version":3,"id":"{id}","timestamp":"{}","cwd":{}}}"#, iso(started), serde_json::to_string(cwd).unwrap())
}

#[test]
fn pi_session() {
    assert_eq!(pi_session_dir("/private/tmp/c9-pi-live-1", "/h/.pi/agent"), "/h/.pi/agent/sessions/--private-tmp-c9-pi-live-1--", "session folder named as pi names it");
    assert_eq!(pi_session_dir("/a/b:c", "/x"), "/x/sessions/--a-b-c--", "':' becomes '-' too");

    let (_t, agent_dir) = tmp();
    let cwd = "/w/pi-proj";
    let dir = pi_session_dir(cwd, &agent_dir);
    fs::create_dir_all(&dir).unwrap();
    let start = Utc::now() - Duration::seconds(600);
    let file = |name: &str, started: Date, c: &str, modified: Date| {
        let p = format!("{dir}/{name}.jsonl");
        fs::write(&p, pi_head(name, started, c) + "\n").unwrap();
        set_mtime(&p, modified);
        p
    };
    let s = |n: i64| start + Duration::seconds(n);
    let old = file("old", s(-3600), cwd, s(-3000));
    let mine = file("mine", s(3), cwd, s(60));
    file("elsewhere", s(5), "/w/other", s(90));
    let taken = file("taken", s(4), cwd, s(120));

    let procs = vec![proc_(910_001, 1, start, "node /opt/homebrew/bin/pi HC_TERMINAL_ID=t6")];
    let need = Need::new("hc:t6", "pi", cwd, vec![910_001]);
    let resolve = |claimed: &[&str]| {
        let mut r = resolver(|r| r.pi_agent_dir = agent_dir.clone());
        r.resolve_with(std::slice::from_ref(&need), &set(claimed), &HashMap::new(), Some(&procs)).get("hc:t6").cloned()
    };
    assert_eq!(resolve(&[&taken]), Some(mine.clone()), "the newest unclaimed file of its cwd started after the agent");
    assert_eq!(resolve(&[]), Some(taken.clone()), "newest first when nothing is claimed (/new makes a newer file)");
    fs::remove_file(&mine).unwrap();
    fs::remove_file(&taken).unwrap();
    assert_eq!(resolve(&[]), None, "an old file pi did not touch is not used");
    set_mtime(&old, s(30));
    assert_eq!(resolve(&[]), Some(old), "a resumed session (written after the agent started) is used");

    let lines = vec![
        ("/r/a.jsonl".to_string(), s(50), format!(r#"{{"type":"session","timestamp":"{}","cwd":"/r/w"}}"#, iso(s(2))).into_bytes()),
        ("/r/b.jsonl".to_string(), s(80), br#"{"type":"model_change"}"#.to_vec()),
    ];
    assert_eq!(pi_pick(&lines, "/r/w", start, &[], |_| false), Some("/r/a.jsonl".into()), "pick reads only session headers");
}

#[test]
fn pi_two_in_one_cwd() {
    let (_t, agent_dir) = tmp();
    let cwd = "/w/two";
    let dir = pi_session_dir(cwd, &agent_dir);
    fs::create_dir_all(&dir).unwrap();
    let a0 = Utc::now() - Duration::seconds(900);
    let b0 = a0 + Duration::seconds(300);
    let file = |id: &str, started: Date, modified: Date| {
        let p = format!("{dir}/{id}.jsonl");
        fs::write(&p, pi_head(id, started, cwd) + "\n").unwrap();
        set_mtime(&p, modified);
        p
    };
    let fa = file("a", a0 + Duration::seconds(1), b0 + Duration::seconds(100));
    let fb = file("b", b0 + Duration::seconds(1), b0 + Duration::seconds(200));
    let procs = vec![proc_(920_001, 1, a0, "node pi"), proc_(920_002, 1, b0, "node pi")];
    let na = Need::new("hc:ta", "pi", cwd, vec![920_001]);
    let nb = Need::new("hc:tb", "pi", cwd, vec![920_002]);
    for order in [vec![na.clone(), nb.clone()], vec![nb.clone(), na.clone()]] {
        let mut r = resolver(|r| r.pi_agent_dir = agent_dir.clone());
        let got = r.resolve_with(&order, &set(&[]), &HashMap::new(), Some(&procs));
        assert!(got.get("hc:ta") == Some(&fa) && got.get("hc:tb") == Some(&fb), "each pane gets its own pi's file ({got:?})");
    }
    fs::remove_file(&fa).unwrap();
    let mut r = resolver(|r| r.pi_agent_dir = agent_dir.clone());
    let got = r.resolve_with(&[na, nb], &set(&[]), &HashMap::new(), Some(&procs));
    assert!(!got.contains_key("hc:ta") && got.get("hc:tb") == Some(&fb), "a later pi's file is not taken by the earlier one ({got:?})");
    let lines = vec![
        ("/r/a".to_string(), b0 + Duration::seconds(100), pi_head("a", a0 + Duration::seconds(1), cwd).into_bytes()),
        ("/r/b".to_string(), b0 + Duration::seconds(200), pi_head("b", b0 + Duration::seconds(1), cwd).into_bytes()),
    ];
    assert!(
        pi_pick(&lines, cwd, a0, &[b0], |_| false) == Some("/r/a".into()) && pi_pick(&lines, cwd, b0, &[a0], |_| false) == Some("/r/b".into()),
        "pick with rivals"
    );
}

#[test]
fn hc_resolver_new_program() {
    let (_t, agent_dir) = tmp();
    let cwd = "/w/pi-new";
    let dir = pi_session_dir(cwd, &agent_dir);
    fs::create_dir_all(&dir).unwrap();
    let file = |name: &str, started: Date| {
        let p = format!("{dir}/{name}.jsonl");
        fs::write(&p, pi_head(name, started, cwd) + "\n").unwrap();
        set_mtime(&p, started + Duration::seconds(5));
        p
    };
    let first = Utc::now() - Duration::seconds(600);
    let second = Utc::now() - Duration::seconds(60);
    let one = file("one", first + Duration::seconds(2));
    let mut r = resolver(|r| r.pi_agent_dir = agent_dir.clone());
    let a = vec![proc_(930_001, 1, first, "node /opt/homebrew/bin/pi HC_TERMINAL_ID=t7")];
    let found = r.resolve_with(&[Need::new("hc:t7", "pi", cwd, vec![930_001])], &set(&[]), &HashMap::new(), Some(&a));
    assert_eq!(found.get("hc:t7"), Some(&one), "the first pi's file");
    let two = file("two", second + Duration::seconds(2));
    let b = vec![proc_(930_002, 1, second, "node /opt/homebrew/bin/pi HC_TERMINAL_ID=t7")];
    let again = r.resolve_with(&[Need::new("hc:t7", "pi", cwd, vec![930_002])], &set(&[]), &HashMap::new(), Some(&b));
    assert_eq!(again.get("hc:t7"), Some(&two), "a new pid in the pane -> its log at once, not the old one");
}

// omp (oh-my-pi, a pi fork): pi's files under ~/.omp/agent/sessions, folders named by session-paths.ts.

#[test]
fn omp_session_folder_names() {
    let d = |cwd: &str, home: &str, tmp: &str| omp_session_dir(cwd, "/s", home, tmp);
    assert_eq!(d("/home/u/src/app", "/home/u", "/tmp"), "/s/-src-app", "under home: '-' + the path from home");
    assert_eq!(d("/home/u", "/home/u", "/tmp"), "/s/-", "home itself");
    assert_eq!(d("/tmp/x/y", "/home/u", "/tmp"), "/s/-tmp-x-y", "under the temp root: '-tmp-' + the path from it");
    assert_eq!(d("/tmp", "/home/u", "/tmp"), "/s/-tmp", "the temp root itself");
    assert_eq!(d("/home/u/.t/a", "/home/u", "/home/u/.t"), "/s/-tmp-a", "the temp root wins when it is inside home");
    assert_eq!(d("/srv/app", "/home/u", "/tmp"), "/s/--srv-app--", "elsewhere: the absolute path in '--'");
    assert_eq!(
        d("/private/tmp/app", "/home/u", "/private/var/folders/ab/T"),
        "/s/--private-tmp-app--",
        "macOS: /tmp is /private/tmp, outside TMPDIR"
    );
    assert_eq!(d("/home/u/a:b\\c", "/home/u", "/tmp"), "/s/-a-b-c", "':' and '\\' become '-'");
    assert_eq!(d("/home/user2/x", "/home/u", "/tmp"), "/s/--home-user2-x--", "a sibling of home is not under home");
    // Windows: `\` separates too (path.relative); the drive's ':' becomes '-'.
    assert_eq!(d(r"C:\Users\u\src\app", r"C:\Users\u", r"C:\T"), "/s/-src-app", "Windows: under home");
    assert_eq!(d(r"C:\T\x", r"C:\Users\u", r"C:\T"), "/s/-tmp-x", "Windows: under the temp root");
    assert_eq!(d(r"D:\w\x", r"C:\Users\u", r"C:\T"), "/s/--D--w-x--", "Windows: elsewhere");
}

#[test]
fn verbatim_prefix_dropped() {
    // Windows canonicalize gives \\?\C:\...; Node's realpath gives C:\...
    assert_eq!(strip_verbatim(r"\\?\C:\Users\u"), r"C:\Users\u");
    assert_eq!(strip_verbatim(r"\\?\UNC\srv\share\a"), r"\\srv\share\a");
    assert_eq!(strip_verbatim("/home/u"), "/home/u");
}

#[test]
fn omp_title_line_first() {
    let start = Utc::now() - Duration::seconds(600);
    let s = |n: i64| start + Duration::seconds(n);
    let title = r#"{"type":"title","v":1,"title":"Fix the build","source":"auto","updatedAt":"2026-11-10T07:35:44.761Z","pad":"    "}"#;
    let lines = vec![
        ("/r/a.jsonl".to_string(), s(50), format!("{title}\n{}\n", pi_head("a", s(2), "/r/w")).into_bytes()),
        ("/r/b.jsonl".to_string(), s(80), format!("{title}\n").into_bytes()),
    ];
    assert_eq!(pi_pick(&lines, "/r/w", start, &[], |_| false), Some("/r/a.jsonl".into()), "the session header after a title slot");
}

/// The test's temp root in an agent's env, under the name omp reads first on this OS.
fn tmp_env() -> String {
    let t = std::env::temp_dir().to_string_lossy().into_owned();
    if cfg!(windows) { format!("TEMP={t}") } else { format!("TMPDIR={t}") }
}

#[test]
fn omp_temp_root_from_env() {
    // omp's os.tmpdir() reads its own env (Bun, as Node), not ours.
    #[cfg(unix)]
    {
        assert_eq!(omp_tmp("omp TMPDIR=/a TMP=/b TEMP=/c"), "/a", "TMPDIR first");
        assert_eq!(omp_tmp("omp TMP=/b TEMP=/c"), "/b", "then TMP");
        assert_eq!(omp_tmp("omp TEMP=/c HOME=/h"), "/c", "then TEMP");
        assert_eq!(omp_tmp("omp HOME=/h"), "/tmp", "else /tmp, not Flockbook's own temp folder");
        assert_eq!(omp_tmp("omp TMPDIR=/a/"), "/a", "no trailing '/'");
    }
    #[cfg(windows)]
    {
        assert_eq!(omp_tmp(r"omp TMP=C:\b TEMP=C:\a"), r"C:\a", "TEMP first");
        assert_eq!(omp_tmp(r"omp TMP=C:\b"), r"C:\b", "then TMP");
        assert_eq!(omp_tmp(r"omp SystemRoot=C:\Windows"), r"C:\Windows\temp", "else the Windows folder's temp");
    }
}

/// `env -u TMPDIR omp` in a folder under /tmp: omp names it -tmp-<name>, whatever Flockbook's TMPDIR is.
#[cfg(unix)] // /tmp is omp's last temp root only on Unix
#[test]
fn omp_without_tmpdir_uses_tmp() {
    let start = Utc::now() - Duration::seconds(600);
    let (_t, agent_dir) = tmp();
    let work = tempfile::Builder::new().prefix("omp-t").tempdir_in("/tmp").unwrap();
    let work = work.path().to_string_lossy().into_owned();
    let name = Path::new(&work).file_name().unwrap().to_string_lossy().into_owned();
    let dir = format!("{agent_dir}/sessions/-tmp-{name}");
    fs::create_dir_all(&dir).unwrap();
    let p = format!("{dir}/2026-11-10T07-35-44-761Z_d.jsonl");
    fs::write(&p, pi_head("d", start + Duration::seconds(3), &work) + "\n").unwrap();
    set_mtime(&p, start + Duration::seconds(60));
    let line = format!("omp PI_CODING_AGENT_DIR={agent_dir} HOME=/h HC_TERMINAL_ID=t4");
    let procs = vec![proc_(980_001, 1, start, &line)];
    let need = Need::new("hc:t4", "omp", &work, vec![980_001]);
    let mut r = resolver(|_| {});
    let got = r.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs));
    assert_eq!(got.get("hc:t4"), Some(&p), "folder from /tmp (dir {})", r.pi_dir("omp", &work, &line));
}

#[test]
fn omp_session() {
    let (_t, agent_dir) = tmp();
    let start = Utc::now() - Duration::seconds(600);
    let write = |dir: &str, name: &str, cwd: &str| {
        fs::create_dir_all(dir).unwrap();
        let p = format!("{dir}/{name}.jsonl");
        let title = r#"{"type":"title","v":1,"title":"t","source":"auto","updatedAt":"2026-11-10T07:35:44.761Z","pad":"  "}"#;
        fs::write(&p, format!("{title}\n{}\n", pi_head(name, start + Duration::seconds(3), cwd))).unwrap();
        set_mtime(&p, start + Duration::seconds(60));
        p
    };
    // A cwd outside home and temp, sessions under the default root.
    let cwd = "/w/omp-proj";
    let root = agent_dir.clone() + "/default/sessions";
    let mine = write(&format!("{root}/--w-omp-proj--"), "2026-11-10T07-35-44-761Z_a", cwd);
    write(&agent_dir.clone(), "decoy", cwd);
    let procs = vec![proc_(940_001, 1, start, "omp HC_TERMINAL_ID=t8")];
    let need = Need::new("hc:t8", "omp", cwd, vec![940_001]);
    let mut r = resolver(|r| r.omp_sessions_dir = root.clone());
    let got = r.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs));
    assert_eq!(got.get("hc:t8"), Some(&mine), "omp's file in its cwd's folder");

    // PI_CODING_AGENT_DIR in the process env moves the root; a cwd in the temp root gets the -tmp- name.
    let (_w, work) = tmp();
    let real = fs::canonicalize(&work).unwrap().to_string_lossy().into_owned();
    let base = Path::new(&real).file_name().unwrap().to_string_lossy().into_owned();
    let moved = agent_dir.clone() + "/moved";
    let other = write(&format!("{moved}/sessions/-tmp-{base}"), "2026-11-10T07-35-44-761Z_b", &work);
    let line = format!("bun /usr/local/bin/omp PI_CODING_AGENT_DIR={moved} {} HC_TERMINAL_ID=t9", tmp_env());
    let procs = vec![proc_(940_002, 1, start, &line)];
    let need = Need::new("hc:t9", "omp", &work, vec![940_002]);
    let mut r = resolver(|r| r.omp_sessions_dir = root.clone());
    let got = r.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs));
    assert_eq!(
        got.get("hc:t9"),
        Some(&other),
        "agent dir from the process env, folder from the real cwd (dir {}, real cwd {}, real tmp {})",
        r.pi_dir("omp", &work, &line),
        real_path(&work),
        real_path(&std::env::temp_dir().to_string_lossy())
    );
}

#[test]
fn omp_env_values_with_spaces() {
    let line = "omp --x PI_CODING_AGENT_DIR=/data/omp profiles/work TMPDIR=/t/my tmp HC_TERMINAL_ID=t1";
    assert_eq!(env_value(line, "PI_CODING_AGENT_DIR").as_deref(), Some("/data/omp profiles/work"), "a value runs to the next NAME=");
    assert_eq!(env_value(line, "TMPDIR").as_deref(), Some("/t/my tmp"));
    assert_eq!(env_value(line, "HC_TERMINAL_ID").as_deref(), Some("t1"), "the last value runs to the end");
    assert_eq!(env_value("omp PI_CODING_AGENT_DIR= HOME=/h", "PI_CODING_AGENT_DIR"), None, "empty is unset");
    assert_eq!(env_value("omp XPI_CODING_AGENT_DIR=/a", "PI_CODING_AGENT_DIR"), None, "whole names only");
}

#[test]
fn pi_folder_shared_by_two_cwds() {
    // /w/a-b and /w/a/b both name the folder --w-a-b--: the two pi are not rivals.
    let (_t, agent_dir) = tmp();
    let dir = pi_session_dir("/w/a-b", &agent_dir);
    assert_eq!(dir, pi_session_dir("/w/a/b", &agent_dir));
    fs::create_dir_all(&dir).unwrap();
    let a0 = Utc::now() - Duration::seconds(900);
    let b0 = a0 + Duration::seconds(300);
    let file = |id: &str, started: Date, cwd: &str| {
        let p = format!("{dir}/{id}.jsonl");
        fs::write(&p, pi_head(id, started, cwd) + "\n").unwrap();
        set_mtime(&p, started + Duration::seconds(10));
        p
    };
    let fa = file("a", b0 + Duration::seconds(100), "/w/a-b");
    let fb = file("b", b0 + Duration::seconds(1), "/w/a/b");
    let procs = vec![proc_(960_001, 1, a0, "node pi"), proc_(960_002, 1, b0, "node pi")];
    let na = Need::new("hc:ta", "pi", "/w/a-b", vec![960_001]);
    let nb = Need::new("hc:tb", "pi", "/w/a/b", vec![960_002]);
    let mut r = resolver(|r| r.pi_agent_dir = agent_dir.clone());
    let got = r.resolve_with(&[na, nb], &set(&[]), &HashMap::new(), Some(&procs));
    assert!(got.get("hc:ta") == Some(&fa) && got.get("hc:tb") == Some(&fb), "each pi keeps its own cwd's file ({got:?})");
}

#[test]
fn omp_relative_agent_dir() {
    // PI_CODING_AGENT_DIR=./.omp-agent is resolved from omp's cwd, as omp's path.resolve does.
    let start = Utc::now() - Duration::seconds(600);
    let (_w, work) = tmp();
    let real = fs::canonicalize(&work).unwrap().to_string_lossy().into_owned();
    let dir = format!("{work}/.omp-agent/sessions/-tmp-{}", Path::new(&real).file_name().unwrap().to_string_lossy());
    fs::create_dir_all(&dir).unwrap();
    let p = format!("{dir}/2026-11-10T07-35-44-761Z_c.jsonl");
    fs::write(&p, pi_head("c", start + Duration::seconds(3), &work) + "\n").unwrap();
    set_mtime(&p, start + Duration::seconds(60));
    let line = format!("omp PI_CODING_AGENT_DIR=./.omp-agent {} HC_TERMINAL_ID=t3", tmp_env());
    let procs = vec![proc_(970_001, 1, start, &line)];
    let need = Need::new("hc:t3", "omp", &work, vec![970_001]);
    let mut r = resolver(|r| r.omp_sessions_dir = "/nonexistent/sessions".into());
    let got = r.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs));
    // The folder is built from the cwd with '/' (Windows: either separator names the same file).
    let same = |a: &String| fs::canonicalize(a).ok() == fs::canonicalize(&p).ok();
    assert!(
        got.get("hc:t3").is_some_and(same),
        "{:?} is not {p}: a relative agent dir under the agent's cwd (dir {})",
        got.get("hc:t3"),
        r.pi_dir("omp", &work, &line)
    );
}

#[test]
fn omp_two_in_one_cwd_apart() {
    // Two omp in one cwd with their own PI_CODING_AGENT_DIR: different folders, so no rivals.
    let (_t, base) = tmp();
    let cwd = "/w/omp-two";
    let a0 = Utc::now() - Duration::seconds(900);
    let b0 = a0 + Duration::seconds(300);
    let file = |agent: &str, id: &str, started: Date| {
        let dir = format!("{base}/{agent}/sessions/--w-omp-two--");
        fs::create_dir_all(&dir).unwrap();
        let p = format!("{dir}/{id}.jsonl");
        fs::write(&p, pi_head(id, started, cwd) + "\n").unwrap();
        set_mtime(&p, started + Duration::seconds(10));
        p
    };
    // A's /new after B started: a header later than B's start, in A's own folder.
    let fa = file("a", "a", b0 + Duration::seconds(100));
    let fb = file("b", "b", b0 + Duration::seconds(1));
    let procs = vec![
        proc_(950_001, 1, a0, &format!("omp PI_CODING_AGENT_DIR={base}/a HC_TERMINAL_ID=ta")),
        proc_(950_002, 1, b0, &format!("omp PI_CODING_AGENT_DIR={base}/b HC_TERMINAL_ID=tb")),
    ];
    let na = Need::new("hc:ta", "omp", cwd, vec![950_001]);
    let nb = Need::new("hc:tb", "omp", cwd, vec![950_002]);
    let mut r = resolver(|r| r.omp_sessions_dir = format!("{base}/default/sessions"));
    let got = r.resolve_with(&[na, nb], &set(&[]), &HashMap::new(), Some(&procs));
    assert!(got.get("hc:ta") == Some(&fa) && got.get("hc:tb") == Some(&fb), "each omp reads its own folder ({got:?})");
}

// MARK: checksGrok (resolver part)

#[test]
fn grok_resolver() {
    let sid = "00000000-0000-7000-8000-000000000001";
    let h = home_dir();
    let open = vec![
        format!("{h}/.grok/logs/unified.jsonl"),
        format!("{h}/.grok/sessions/%2Fw%2Fa/{sid}/events.jsonl"),
        format!("{h}/.grok/memtrace/1-2.jsonl"),
    ];
    assert_eq!(log_path(&open, "grok", None, &h), Some(format!("{h}/.grok/sessions/%2Fw%2Fa/{sid}/updates.jsonl")), "open events.jsonl names the folder");
    let mut two = open.clone();
    two.push(format!("{h}/.grok/sessions/%2Fw%2Fb/s2/events.jsonl"));
    assert_eq!(log_path(&two, "grok", None, &h), None, "two sessions: no guess");
    let g = vec!["/g/sessions/x/s3/events.jsonl".to_string()];
    assert!(
        log_path(&g, "grok", Some("/g"), &h) == Some("/g/sessions/x/s3/updates.jsonl".into()) && log_path(&g, "grok", None, &h).is_none(),
        "GROK_HOME of the agent"
    );
    assert_eq!(log_path(&open, "claude", None, &h), None, "not for other agents");
    assert!(grok_home("grok --cwd /w GROK_HOME=/g TERM=x") == "/g" && grok_home("grok TERM=x") == h.clone() + "/.grok", "GROK_HOME from the agent's env");
    let active = format!(r#"[{{"session_id":"s-old","pid":7,"cwd":"/w"}},{{"session_id":"{sid}","pid":42,"cwd":"/w"}}]"#);
    assert!(
        grok_session(active.as_bytes(), &[41, 42]) == Some(sid.into())
            && grok_session(active.as_bytes(), &[40]).is_none()
            && grok_session(b"x", &[42]).is_none(),
        "active session by pid"
    );
    assert!(is_claimed(&format!("{h}/.grok/sessions/%2Fw%2Fa/{sid}/updates.jsonl"), &set(&[sid])), "claimed by the folder's id");
}

/// Grok through `resolve`: the agent's GROK_HOME, `active_sessions.json` by pid (nothing open).
#[test]
fn grok_resolve_active_sessions() {
    let (_t, g) = tmp();
    let sid = "00000000-0000-7000-8000-000000000002";
    fs::create_dir_all(format!("{g}/sessions/%2Fw/{sid}")).unwrap();
    fs::write(format!("{g}/sessions/%2Fw/{sid}/updates.jsonl"), "").unwrap();
    fs::write(format!("{g}/active_sessions.json"), format!(r#"[{{"session_id":"{sid}","pid":51}}]"#)).unwrap();
    let procs = vec![proc_(50, 1, Utc::now(), &format!("grok GROK_HOME={g} TERM=x")), proc_(51, 50, Utc::now(), "grok-worker")];
    let mut r = resolver(|_| {});
    let got = r.resolve_with(&[Need::new("hc:t1", "grok", "/w", vec![50])], &set(&[]), &HashMap::new(), Some(&procs));
    assert_eq!(got.get("hc:t1"), Some(&format!("{g}/sessions/%2Fw/{sid}/updates.jsonl")));
}

// MARK: checksAgyResolver (ChecksAgy)

#[test]
fn agy_resolver() {
    let (_t, root) = tmp();
    let id = "00000000-0000-4000-8000-000000000001";
    let id2 = "00000000-0000-4000-8000-000000000002";
    let logs = format!("{root}/brain/{id}/.system_generated/logs");
    fs::create_dir_all(&logs).unwrap();
    fs::write(format!("{logs}/transcript_full.jsonl"), "").unwrap();
    let lock = format!("{root}/presence/{id}.lock");
    let lock2 = format!("{root}/presence/{id2}.lock");
    let open = vec![format!("{root}/log/cli-20260101_000000.log"), format!("{root}/settings.json"), format!("{root}/brain/{id}"), lock.clone()];
    assert_eq!(agy_log_path(&open, &root), Some(format!("{logs}/transcript_full.jsonl")), "open presence lock names the transcript");
    let mut both = open.clone();
    both.push(lock2.clone());
    assert_eq!(agy_log_path(&both, &root), None, "two locks: no guess");
    assert_eq!(agy_log_path(std::slice::from_ref(&lock2), &root), None, "no transcript yet: nil");
    assert_eq!(agy_log_path(&open[..3], &root), None, "no lock (no conversation yet): nil");
    assert_eq!(agy_log_path(&[format!("{root}/presence/../x.lock"), format!("{root}/presence/not-a-uuid.lock")], &root), None, "odd lock names ignored");
    assert_eq!(
        agy_log_path(&[format!("{root}/presence/{}.lock", id.to_uppercase())], &root),
        Some(format!("{logs}/transcript_full.jsonl")),
        "an upper-case id is lower-cased"
    );

    let procs = parse_ps("  10     1 Thu Jan  1 00:00:00 2026     -zsh TERM=x\n  11    10 Thu Jan  1 00:00:20 2026     agy TERM=x\n");
    assert_eq!(hc_agent_process(&[10], "agy", &procs).map(|p| p.pid), Some(11), "hc finds the agy process under the shell");

    let (_t2, dir) = tmp();
    let transcript = |cid: &str| {
        let l = format!("{dir}/brain/{cid}/.system_generated/logs");
        fs::create_dir_all(&l).unwrap();
        fs::write(format!("{l}/transcript_full.jsonl"), "").unwrap();
        format!("{l}/transcript_full.jsonl")
    };
    let path_a = transcript(id);
    let path_b = transcript(id2);
    let held = Rc::new(RefCell::new(vec![format!("{dir}/presence/{id}.lock")]));
    let h2 = held.clone();
    let mut res = resolver(|r| {
        r.agy_dir = dir.clone();
        r.recheck = 0.0;
        r.open_files = Box::new(move |_| h2.borrow().clone());
    });
    let need = Need::new("hc:t1", "agy", "/tmp", vec![10]);
    assert_eq!(res.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("hc:t1"), Some(&path_a), "follows the open lock");
    *held.borrow_mut() = vec![format!("{dir}/presence/{id2}.lock")];
    assert_eq!(
        res.resolve_with(&[need], &set(&[]), &HashMap::new(), Some(&procs)).get("hc:t1"),
        Some(&path_b),
        "same pid, new lock id: the recheck switches to the new transcript"
    );
}

// MARK: checksHCSessions (ChecksHC), checksHCEdgeClaudeClear (ChecksHCEdges), checksHCInputStamp (ChecksHCInput)

fn write_pid_file(dir: &str, pid: i32, sid: &str, start: Date) -> String {
    let p = format!("{dir}/{pid}.json");
    let o = serde_json::json!({"pid": pid, "sessionId": sid, "procStart": lstart_utc(start), "cwd": "/tmp"});
    fs::write(&p, serde_json::to_vec(&o).unwrap()).unwrap();
    p
}

#[test]
fn hc_sessions() {
    let procs = parse_ps(
        "  500     1 Sat Oct 31 10:00:00 2026     -zsh HC_TERMINAL_ID=t1 TERM=xterm
  501   500 Sat Oct 31 10:01:00 2026     claude HC_TERMINAL_ID=t1
  502   501 Sat Oct 31 10:02:00 2026     /bin/zsh -c ls
  600     1 Sat Oct 31 10:00:00 2026     node /opt/bin/codex HC_TERMINAL_ID=t2
  601   600 Sat Oct 31 10:05:00 2026     rg foo
  700     1 Sat Oct 31 10:00:00 2026     -zsh HC_TERMINAL_ID=t3
  701   700 Sat Oct 31 10:09:00 2026     claude HC_TERMINAL_ID=t3",
    );
    let (_t, dir) = tmp();
    let start501 = procs.iter().find(|p| p.pid == 501).unwrap().start;
    write_pid_file(&dir, 501, "sid-501", start501);
    write_pid_file(&dir, 701, "sid-stale", start501); // pid reused: procStart does not match 701's start
    assert_eq!(claude_session(&[501, 500], &procs, &dir), Some("sid-501".into()), "<pid>.json of the foreground process");
    assert_eq!(claude_session(&[500], &procs, &dir), Some("sid-501".into()), "found in the terminal's process tree");
    assert_eq!(claude_session(&[701, 700], &procs, &dir), None, "stale <pid>.json (other process start) is ignored");
    assert!(claude_session(&[], &procs, &dir).is_none() && claude_session(&[999], &procs, &dir).is_none(), "no pid, no guess");
    assert_eq!(hc_agent_process(&[600], "codex", &procs).map(|p| p.pid), Some(600), "the terminal process runs codex itself");
    assert_eq!(hc_agent_process(&[500], "claude", &procs).map(|p| p.pid), Some(501), "newest descendant running the agent");
    assert_eq!(hc_agent_process(&[601, 600], "codex", &procs).map(|p| p.pid), Some(600), "a tool child in the foreground still maps to codex");

    let need = Need::new("hc:t1", "claude", "/tmp", vec![501, 500]);
    let mut res = resolver(|r| r.claude_dir = dir.clone());
    assert_eq!(res.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("hc:t1"), Some(&"sid-501".to_string()), "hc need resolved by pid");
    let mut res2 = resolver(|r| r.claude_dir = dir.clone());
    assert!(!res2.resolve_with(&[need], &set(&["sid-501"]), &HashMap::new(), Some(&procs)).contains_key("hc:t1"), "a claimed session is not handed out twice");
}

#[test]
fn hc_claude_config_dir() {
    let (_t, cfg) = tmp();
    let (_d, default_dir) = tmp();
    fs::create_dir_all(format!("{cfg}/sessions")).unwrap();
    fs::create_dir_all(format!("{cfg}/projects/-w")).unwrap();
    let log = format!("{cfg}/projects/-w/sid-cfg.jsonl");
    fs::write(&log, "{}\n").unwrap();
    let procs = parse_ps(&format!(
        "  500     1 Sat Oct 31 10:00:00 2026     -zsh HC_TERMINAL_ID=t1\n  501   500 Sat Oct 31 10:01:00 2026     claude CLAUDE_CONFIG_DIR={cfg} HC_TERMINAL_ID=t1\n"
    ));
    let start = procs.iter().find(|p| p.pid == 501).unwrap().start;
    write_pid_file(&format!("{cfg}/sessions"), 501, "sid-cfg", start);
    let mut res = resolver(|r| r.claude_dir = default_dir.clone());
    let need = Need::new("hc:t1", "claude", "/w", vec![501, 500]);
    assert_eq!(
        res.resolve_with(&[need], &set(&[]), &HashMap::new(), Some(&procs)).get("hc:t1"),
        Some(&log),
        "CLAUDE_CONFIG_DIR of the agent: its pid file and its log"
    );
}

#[test]
fn hc_claude_config_dir_log_later() {
    let (_t, cfg) = tmp();
    let (_d, default_dir) = tmp();
    fs::create_dir_all(format!("{cfg}/sessions")).unwrap();
    let procs = parse_ps(&format!(
        "  500     1 Sat Oct 31 10:00:00 2026     -zsh HC_TERMINAL_ID=t1\n  501   500 Sat Oct 31 10:01:00 2026     claude CLAUDE_CONFIG_DIR={cfg} HC_TERMINAL_ID=t1\n"
    ));
    let start = procs.iter().find(|p| p.pid == 501).unwrap().start;
    write_pid_file(&format!("{cfg}/sessions"), 501, "sid-new", start);
    let mut res = resolver(|r| {
        r.claude_dir = default_dir.clone();
        r.retry = 0.0;
    });
    let need = Need::new("hc:t1", "claude", "/w", vec![501, 500]);
    let get = |res: &mut SessionResolver| res.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("hc:t1").cloned();
    assert_eq!(get(&mut res), Some("sid-new".into()), "fresh Claude, no turn yet: the bare session id, no log yet");
    fs::create_dir_all(format!("{cfg}/projects/-w")).unwrap();
    let log = format!("{cfg}/projects/-w/sid-new.jsonl");
    fs::write(&log, "{}\n").unwrap();
    assert_eq!(get(&mut res), Some(log), "the first turn writes the log under the config dir: the same pid file now gives its path");
}

#[test]
fn hc_edge_claude_clear() {
    let procs = parse_ps("  500     1 Sat Oct 31 10:00:00 2026     -zsh HC_TERMINAL_ID=t1\n  501   500 Sat Oct 31 10:01:00 2026     claude HC_TERMINAL_ID=t1\n");
    let (_t, dir) = tmp();
    let start = procs.iter().find(|p| p.pid == 501).unwrap().start;
    let write = |sid: &str, m: Date| {
        let p = write_pid_file(&dir, 501, sid, start);
        set_mtime(&p, m);
    };
    write("sid-a", Utc::now() - Duration::seconds(60));
    let mut res = resolver(|r| r.claude_dir = dir.clone());
    let need = Need::new("hc:t1", "claude", "/tmp", vec![501, 500]);
    let get = |res: &mut SessionResolver| res.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("hc:t1").cloned();
    assert_eq!(get(&mut res), Some("sid-a".into()), "#6: first session");
    write("sid-b", Utc::now());
    assert_eq!(get(&mut res), Some("sid-b".into()), "#6: /clear in the same process: the new sessionId is picked up at once");
    assert_eq!(get(&mut res), Some("sid-b".into()), "#6: unchanged pid file keeps the cached session");
}

#[test]
fn hc_input_stamp() {
    let procs = parse_ps(
        "  800     1 Sat Oct 31 10:00:00 2026     -zsh HC_TERMINAL_ID=t1
  801   800 Sat Oct 31 10:01:00 2026     claude HC_TERMINAL_ID=t1
  802   801 Sat Oct 31 10:01:30 2026     node /opt/claude/cli.js HC_TERMINAL_ID=t1",
    );
    let (_t, dir) = tmp();
    let start = procs.iter().find(|p| p.pid == 802).unwrap().start;
    let write = |sid: &str, m: Date| {
        let p = write_pid_file(&dir, 802, sid, start);
        set_mtime(&p, m);
    };
    write("sid-a", Utc::now() - Duration::seconds(100));
    let mut res = resolver(|r| {
        r.claude_dir = dir.clone();
        r.retry = 3600.0;
        r.recheck = 3600.0;
    });
    let need = Need::new("hc:t1", "claude", "/tmp", vec![800]);
    let first = res.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs));
    assert_eq!(first.get("hc:t1"), Some(&"sid-a".to_string()), "session found in a child pid's file");
    write("sid-b", Utc::now());
    let second = res.resolve_with(&[need], &set(&[]), &HashMap::new(), Some(&procs));
    assert_eq!(second.get("hc:t1"), Some(&"sid-b".to_string()), "a rewrite of the child pid's file is picked up before the recheck");
}

// MARK: checksHCRemoteDayFolders (ChecksHCRemoteLogs)

#[test]
fn codex_day_folder_slack() {
    let now = Utc::now();
    let today = local_naive(now).date();
    let f = codex_day_folders("/s", now, now, 1);
    let want: Vec<String> = [today.pred_opt().unwrap(), today, today.succ_opt().unwrap()].into_iter().map(|d| day_folder("/s", d)).collect();
    // `after - 2 s` may fall on yesterday just after midnight; then that day is in too (as in Swift).
    if local_naive(now - Duration::seconds(2)).date() == today {
        assert_eq!(f, want, "day folders a day before and after here");
        assert_eq!(codex_day_folders("/s", now, now, 0), vec![day_folder("/s", today)], "no slack, today only");
    }
}

// MARK: checksRemoteHost (hostSetup), ChecksRemoteLog (resolver off remotely)

#[test]
fn host_setup_and_remote() {
    assert_eq!(host_setup("claude", None, true), Some("herdr integration install claude".into()));
    assert_eq!(host_setup("codex", None, true), Some("herdr integration install codex".into()));
    assert_eq!(host_setup("claude", Some("s1"), true), None);
    assert_eq!(host_setup("claude", None, false), None);
    assert_eq!(host_setup("grok", None, true), Some("herdr integration install grok".into()));
    assert_eq!(host_setup("pi", None, true), None);

    let mut res = resolver(|r| r.remote = true);
    let found = res.resolve(&[Need::new("w1:p1", "codex", "/", vec![])], &set(&[]));
    let pass = res.leads(&[LeadAsk::new("w1:p2", "s-lead")], &set(&[]));
    assert!(found.is_empty() && pass.swaps.is_empty() && pass.leads == set(&["s-lead"]), "resolver off remotely, herdr's session kept");
}

// MARK: TUI panes end to end (HERDR_PANE_ID + an open rollout)

#[test]
fn tui_pane_open_log() {
    let h = home_dir();
    let ro = format!("{h}/.codex/sessions/2026/10/10/rollout-2026-10-10T13-55-04-abc.jsonl");
    let procs = parse_ps(
        "  100     1 Sat Oct 10 13:50:00 2026 -zsh HERDR_PANE_ID=w1:p1 HERDR_SOCKET_PATH=/s.sock\n  101   100 Sat Oct 10 13:55:02 2026 codex HERDR_PANE_ID=w1:p1 HERDR_SOCKET_PATH=/s.sock\n",
    );
    let ro2 = ro.clone();
    let mut r = SessionResolver::new("/s.sock");
    r.open_files = Box::new(move |pids| if pids.contains(&101) { vec![ro2.clone()] } else { vec![] });
    let need = Need::new("w1:p1", "codex", "/w", vec![]);
    assert_eq!(r.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("w1:p1"), Some(&ro));
    let mut r2 = SessionResolver::new("/other.sock");
    r2.open_files = Box::new(|_| vec![]);
    assert!(r2.resolve_with(&[need], &set(&[]), &HashMap::new(), Some(&procs)).is_empty(), "another herdr session's socket: no match");
}

// MARK: host-neutral core: pids in, log out (no HERDR_* env anywhere)

/// A host other than herdr that knows each pane's foreground pid (a block, a tab) resolves through the same core:
/// processes without any `HERDR_*` env, a [`PidsOnly`] locator, needs that carry pids.
#[test]
fn pids_without_herdr_env_resolve() {
    let h = home_dir();
    let ro = format!("{h}/.codex/sessions/2026/10/10/rollout-2026-10-10T13-55-04-abc.jsonl");
    let procs = parse_ps(
        "  800     1 Sat Oct 10 13:50:00 2026 -zsh TERM=xterm-256color
  801   800 Sat Oct 10 13:55:02 2026 codex TERM=xterm-256color
  900     1 Sat Oct 10 13:50:00 2026 -zsh TERM=xterm-256color
  901   900 Sat Oct 10 13:56:00 2026 claude TERM=xterm-256color
  902   901 Sat Oct 10 13:57:00 2026 /bin/zsh -c ls",
    );
    assert!(procs.iter().all(|p| !p.line.contains("HERDR_")), "no herdr env in the fixture");
    let (_t, dir) = tmp();
    let start901 = procs.iter().find(|p| p.pid == 901).unwrap().start;
    write_pid_file(&dir, 901, "sid-901", start901);
    let ro2 = ro.clone();
    let mut r = SessionResolver::with_locator(Arc::new(PidsOnly));
    r.claude_dir = dir.clone();
    r.open_files = Box::new(move |pids| if pids.contains(&801) { vec![ro2.clone()] } else { vec![] });
    let needs = [
        Need::new("block-1", "codex", "/w", vec![801]),
        // the foreground is a tool the agent runs: its tree still leads to claude's own pid file
        Need::new("block-2", "claude", "/w", vec![902, 900]),
        // no pids and no host locator: nothing to start from
        Need::new("block-3", "codex", "/w", vec![]),
    ];
    let out = r.resolve_with(&needs, &set(&[]), &HashMap::new(), Some(&procs));
    assert_eq!(out.get("block-1"), Some(&ro), "open rollout of the given pid");
    assert_eq!(out.get("block-2"), Some(&"sid-901".to_string()), "claude <pid>.json of the agent in the given pids' trees");
    assert!(!out.contains_key("block-3"), "PidsOnly: a need without pids has no agent");

    // The same needs through herdr's locator give the same logs: the locator is only asked when pids are missing.
    let ro3 = ro.clone();
    let mut herdr = SessionResolver::new("/s.sock");
    herdr.claude_dir = dir.clone();
    herdr.open_files = Box::new(move |pids| if pids.contains(&801) { vec![ro3.clone()] } else { vec![] });
    assert_eq!(herdr.resolve_with(&needs, &set(&[]), &HashMap::new(), Some(&procs)), out);
}

/// Step 1 is the only host-specific part: a locator decides which process a pid-less need is.
#[test]
fn need_agent_asks_the_locator_only_without_pids() {
    struct Fixed(i32);
    impl PaneLocator for Fixed {
        fn agent_process(&self, _: &str, procs: &[Proc]) -> Option<Proc> {
            procs.iter().find(|p| p.pid == self.0).cloned()
        }
    }
    let t = Utc::now();
    let procs = vec![proc_(10, 1, t, "-zsh"), proc_(11, 10, t, "codex"), proc_(20, 1, t, "codex")];
    assert_eq!(need_agent(&Need::new("a", "codex", "/w", vec![]), &Fixed(20), &procs).map(|p| p.pid), Some(20));
    assert_eq!(need_agent(&Need::new("a", "codex", "/w", vec![10]), &Fixed(20), &procs).map(|p| p.pid), Some(11));
    assert!(need_agent(&Need::new("a", "codex", "/w", vec![]), &PidsOnly, &procs).is_none());
    let env = vec![proc_(30, 1, t, "-zsh HERDR_PANE_ID=w1:p1 HERDR_SOCKET_PATH=/s.sock"), proc_(31, 30, t, "codex HERDR_PANE_ID=w1:p1 HERDR_SOCKET_PATH=/s.sock")];
    assert_eq!(need_agent(&Need::new("w1:p1", "codex", "/w", vec![]), &HerdrEnvLocator::new("/s.sock"), &env).map(|p| p.pid), Some(31));
}

// MARK: the platform process listing

#[cfg(target_os = "linux")]
#[test]
fn proc_fs_lists_this_process() {
    let me = std::process::id() as i32;
    let ps = processes();
    let mine = ps.iter().find(|p| p.pid == me).expect("this process is listed");
    // SAFETY: getppid cannot fail.
    assert_eq!(mine.ppid, unsafe { libc::getppid() });
    assert!(mine.start <= Utc::now() && mine.start > Utc::now() - Duration::days(1));
    assert!(!mine.line.is_empty());
    let (_t, dir) = tmp();
    let path = format!("{dir}/held.jsonl");
    let _f = fs::File::create(&path).unwrap();
    assert!(open_files(&[me]).contains(&path), "an open file is listed");
    assert!(open_files(&[]).is_empty());
    assert_eq!(linux::parse_stat("12 (a) b) S 7 12 12 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 4242 0"), Some((7, 4242, "a) b".into())));
}

/// Claude Code on Linux writes `procStart` as `/proc/<pid>/stat` starttime (clock ticks after boot), not `ps lstart`.
#[cfg(target_os = "linux")]
#[test]
fn claude_pid_file_with_linux_tick_proc_start() {
    let pid = std::process::id() as i32;
    let stat = fs::read_to_string("/proc/self/stat").unwrap();
    let (_, ticks) = linux::parse_linux_stat(&stat).unwrap();
    let procs = linux::LinuxProcSource::new().processes();
    let file = |start: u64| serde_json::json!({"pid": pid, "sessionId": "sid-linux", "procStart": start.to_string()}).to_string();
    let ok = file(ticks);
    assert_eq!(claude_session_source_with(&[pid], &procs, |_| Some(ok.clone().into_bytes())), Some(("sid-linux".to_string(), pid)));
    let reused = file(ticks + 1_000_000); // pid reused: another start
    assert_eq!(claude_session_source_with(&[pid], &procs, |_| Some(reused.clone().into_bytes())), None);
}

/// Claude Code on Windows writes `procStart` as the process creation time in FILETIME units (100 ns after
/// 1601-01-01 UTC), not `ps lstart`. The process list has whole seconds, as `ps lstart` does.
#[test]
fn claude_pid_file_with_windows_filetime_proc_start() {
    let start = DateTime::parse_from_rfc3339("2026-11-20T22:54:37Z").unwrap().with_timezone(&Utc);
    let procs = vec![proc_(17144, 1, start, "claude HC_TERMINAL_ID=t1")];
    let file = |ps: &str| serde_json::json!({"pid": 17144, "sessionId": "sid-win", "procStart": ps}).to_string().into_bytes();
    let ok = file("134396888779841927"); // 2026-11-20T22:54:37.984Z, from a real pid file
    assert_eq!(claude_session_source_with(&[17144], &procs, |_| Some(ok.clone())), Some(("sid-win".to_string(), 17144)));
    let reused = file("134396889379841927"); // 60 s later: pid reused, another start
    assert_eq!(claude_session_source_with(&[17144], &procs, |_| Some(reused.clone())), None);
}

/// Windows: a program is named by its last `\` or `/` component without `.exe`, so `claude.exe` runs claude and
/// `node.exe` is an interpreter. An hc Claude pane then resolves by its pid file.
#[test]
fn windows_programs_and_hc_claude() {
    test_windows::run(windows_programs_and_hc_claude_cases);
}

fn windows_programs_and_hc_claude_cases() {
    let t0 = DateTime::parse_from_rfc3339("2026-11-20T22:54:37Z").unwrap().with_timezone(&Utc);
    let one = |line: &str, kind: &str| agent_in_tree(1, kind, &[proc_(10, 1, t0, line)], false).map(|p| p.pid);
    for (line, kind) in [
        (r"C:\Users\me\.local\bin\claude.exe HC_TERMINAL_ID=t1", "claude"),
        ("claude.exe --resume", "claude"),
        ("C:/Users/me/.local/bin/claude.EXE", "claude"),
        (r"C:\nodejs\node.exe C:\x\bin\codex", "codex"),
        (r"node22.exe C:\x\bin\claude", "claude"),
    ] {
        assert_eq!(one(line, kind), Some(10), "{line:?} runs {kind}");
    }
    for (line, kind) in [
        (r"C:\Windows\System32\cmd.exe /c claude", "claude"),
        ("claude.exe.bak", "claude"),
        (r"C:\tools\claude-helper.exe", "claude"),
    ] {
        assert_eq!(one(line, kind), None, "{line:?} does not run {kind}");
    }

    let procs = vec![
        proc_(500, 1, t0, r"C:\Program-Files\PowerShell\7\pwsh.exe HC_TERMINAL_ID=t1"),
        proc_(17144, 500, t0, r"C:\Users\me\.local\bin\claude.exe HC_TERMINAL_ID=t1"),
    ];
    let (_t, dir) = tmp();
    let o = serde_json::json!({"pid": 17144, "sessionId": "sid-win", "procStart": "134396888779841927"});
    fs::write(format!("{dir}/17144.json"), serde_json::to_vec(&o).unwrap()).unwrap();
    let need = Need::new("hc:t1", "claude", r"C:\w", vec![500]);
    let mut res = resolver(|r| r.claude_dir = dir.clone());
    let got = res.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("hc:t1").cloned();
    assert_eq!(got, Some("sid-win".to_string()), "hc Claude pane on Windows resolved by its pid file");
}

/// Windows: a program's name ignores case (`CLAUDE.EXE` runs claude), and a full path with spaces is one word, as
/// the process source gives the argv apart. An hc Claude pane at such a path resolves by its pid file.
#[test]
fn windows_names_ignore_case_and_keep_spaced_paths() {
    test_windows::run(|| {
        let t0 = DateTime::parse_from_rfc3339("2026-11-20T22:54:37Z").unwrap().with_timezone(&Utc);
        let one = |p: Proc, kind: &str| agent_in_tree(1, kind, &[p], false).map(|p| p.pid);
        assert_eq!(one(proc_(10, 1, t0, "CLAUDE.EXE --resume"), "claude"), Some(10), "CLAUDE.EXE");
        assert_eq!(one(proc_(10, 1, t0, r"C:\Tools\Claude.Exe"), "claude"), Some(10), "Claude.Exe");
        let spaced = [r"C:\Program Files\Claude\claude.exe", "--resume"];
        assert_eq!(one(proc_argv(10, 1, t0, &spaced, "HC_TERMINAL_ID=t1"), "claude"), Some(10), "path with spaces");
        let node = [r"C:\Program Files\nodejs\node.exe", r"C:\Program Files\x\bin\codex"];
        assert_eq!(one(proc_argv(10, 1, t0, &node, ""), "codex"), Some(10), "interpreter at a path with spaces");
        let helper = [r"C:\Program Files\Claude\claude-helper.exe"];
        assert_eq!(one(proc_argv(10, 1, t0, &helper, ""), "claude"), None, "another program");

        let procs = vec![
            proc_argv(500, 1, t0, &[r"C:\Program Files\PowerShell\7\pwsh.exe"], "HC_TERMINAL_ID=t1"),
            proc_argv(17144, 500, t0, &[r"C:\Program Files\Claude\CLAUDE.EXE"], "HC_TERMINAL_ID=t1"),
        ];
        let (_t, dir) = tmp();
        let o = serde_json::json!({"pid": 17144, "sessionId": "sid-win", "procStart": "134396888779841927"});
        fs::write(format!("{dir}/17144.json"), serde_json::to_vec(&o).unwrap()).unwrap();
        let need = Need::new("hc:t1", "claude", r"C:\w", vec![500]);
        let mut res = resolver(|r| r.claude_dir = dir.clone());
        let got = res.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("hc:t1").cloned();
        assert_eq!(got, Some("sid-win".to_string()), "hc Claude pane at a path with spaces resolved by its pid file");
    });
}

/// Windows (Codex R1 on PR 22): an hc terminal whose foreground is only `claude.exe`, with no OSC status yet, is a
/// Claude pane through the mapper, and the resolver finds its log by the pid file.
#[test]
fn windows_hc_claude_exe_pane_through_the_mapper() {
    test_windows::run(|| {
        let t0 = DateTime::parse_from_rfc3339("2026-11-20T22:54:37Z").unwrap().with_timezone(&Utc);
        let claude = r"C:\Program Files\Claude\claude.exe";
        let pwsh = r"C:\Program Files\PowerShell\7\pwsh.exe";
        let record = serde_json::json!({
            "address": "t1",
            "state": "live",
            "argv": [pwsh],
            "pid": 500,
            "cwd": r"C:\w",
            "created_ms": 7,
            "foreground": {"name": "claude.exe", "argv": [claude], "pid": 17144}
        });
        let ws = crate::hc::mapper::workspaces_with(&[record], &crate::hc::mapper::NoAgentCheck);
        let pane = ws[0].tabs[0].panes[0].clone();
        let agent = pane.agent.clone().expect("claude.exe in front is an agent pane");
        assert_eq!(agent.kind, "claude");
        assert_eq!(agent.process.as_deref(), Some("17144@7"), "claude.exe in front is the key identity");

        let procs = vec![
            proc_argv(500, 1, t0, &[pwsh], "HC_TERMINAL_ID=t1"),
            proc_argv(17144, 500, t0, &[claude], "HC_TERMINAL_ID=t1"),
        ];
        let (_t, dir) = tmp();
        let o = serde_json::json!({"pid": 17144, "sessionId": "sid-win", "procStart": "134396888779841927"});
        fs::write(format!("{dir}/17144.json"), serde_json::to_vec(&o).unwrap()).unwrap();
        let need = Need::new(&pane.id, &agent.kind, &pane.cwd, pane.process_ids.clone());
        let mut res = resolver(|r| r.claude_dir = dir.clone());
        let got = res.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get(&pane.id).cloned();
        assert_eq!(got, Some("sid-win".to_string()), "the mapper's Claude pane resolved by its pid file");
    });
}

/// Outside Windows, names stay as they are: `CLAUDE` and `claude.exe` are other programs.
#[cfg(not(windows))]
#[test]
fn non_windows_names_unchanged() {
    let t0 = DateTime::parse_from_rfc3339("2026-11-20T22:54:37Z").unwrap().with_timezone(&Utc);
    let one = |line: &str| agent_in_tree(1, "claude", &[proc_(10, 1, t0, line)], false).map(|p| p.pid);
    assert_eq!(one("/usr/local/bin/claude --resume"), Some(10));
    assert_eq!(one("CLAUDE"), None);
    assert_eq!(one("claude.exe"), None);
    assert_eq!(one(r"C:\x\claude"), None);
}

/// Codex writes a rollout for each subagent it starts (the approvals reviewer "guardian", `spawn_agent` helpers)
/// in the same cwd, with `source: {"subagent": ...}`. They are not a pane's conversation.
#[test]
fn codex_subagent_rollouts_are_not_candidates() {
    let (_t, root) = tmp();
    let start = Utc::now() - Duration::seconds(120);
    let day = day_folder(&root, local_naive(start).date());
    fs::create_dir_all(&day).unwrap();
    let write = |dt: i64, id: &str, source: &str| {
        let t = start + Duration::seconds(dt);
        let p = format!("{day}/{}", rollout_name(t, id));
        let meta = format!(
            r#"{{"timestamp":"x","type":"session_meta","payload":{{"id":"{id}","timestamp":"{}","cwd":"/w/lead","source":{source}}}}}"#,
            iso(t)
        ) + "\n";
        fs::write(&p, meta).unwrap();
        p
    };
    let lead = write(2, "lead", r#""cli""#);
    let guardian = write(40, "guardian", r#"{"subagent":{"other":"guardian"}}"#);
    assert_eq!(codex_meta(&guardian), None, "a subagent rollout has no pane meta");
    assert!(codex_subagent_rollout(&guardian) && !codex_subagent_rollout(&lead), "the open-file filter tells them apart");
    assert_eq!(codex_meta(&lead).map(|m| m.0), Some("/w/lead".into()), "a cli rollout still reads");
    assert_eq!(codex_candidates(&root, "/w/lead", start, Utc::now()), vec![lead.clone()], "the subagent rollout is skipped");

    let procs = vec![proc_(900_002, 1, start, "node /opt/bin/codex HC_TERMINAL_ID=t4")];
    let need = Need::new("hc:t4", "codex", "/w/lead", vec![900_002]);
    let mut r = resolver(|r| r.codex_dir = root.clone());
    let got = r.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("hc:t4").cloned();
    assert_eq!(got, Some(lead), "the lead's rollout resolves although its guardian wrote one in the same cwd");
}

/// The open-file route: Codex keeps its subagents' rollouts open too (the guardian's, in the same cwd). The pane
/// resolves to the lead's rollout from its open files alone (no rollout folder to fall back on).
#[test]
fn codex_open_subagent_rollout_is_not_the_pane() {
    let (_t, home) = tmp();
    let start = Utc::now() - Duration::seconds(120);
    let day = day_folder(&format!("{home}/.codex/sessions"), local_naive(start).date());
    fs::create_dir_all(&day).unwrap();
    let write = |dt: i64, id: &str, source: &str| {
        let t = start + Duration::seconds(dt);
        let p = format!("{day}/{}", rollout_name(t, id));
        let meta = format!(
            r#"{{"timestamp":"x","type":"session_meta","payload":{{"id":"{id}","timestamp":"{}","cwd":"/w/lead","source":{source}}}}}"#,
            iso(t)
        ) + "\n";
        fs::write(&p, meta).unwrap();
        p
    };
    let lead = write(2, "lead", r#""cli""#);
    let guardian = write(40, "guardian", r#"{"subagent":{"other":"guardian"}}"#);

    let procs = vec![proc_(900_003, 1, start, "node /opt/bin/codex HC_TERMINAL_ID=t5")];
    let need = Need::new("hc:t5", "codex", "/w/lead", vec![900_003]);
    let open = vec![lead.clone(), guardian.clone()];
    let mut r = resolver(|r| {
        r.home = home.clone();
        r.codex_dir = format!("{home}/no-rollout-folder");
        r.open_files = Box::new(move |pids| if pids.contains(&900_003) { open.clone() } else { vec![] });
    });
    let got = r.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("hc:t5").cloned();
    assert_eq!(got, Some(lead), "the lead's open rollout, not its guardian's");
}


/// Issue #17: Codex 0.172 TUIs that connect to a shared `codex app-server` keep no rollout open (the daemon does), so
/// panes fall back to cwd + start time. Two Codex in one cwd (a parent and its children): the earlier one saw the later
/// one's rollout too and got none. Each one's start splits the rollouts between them, as for pi.
#[test]
fn codex_siblings_in_one_cwd_split_rollouts_by_start() {
    let (_t, root) = tmp();
    let s = Utc::now() - Duration::seconds(600);
    let write = |dt: i64, id: &str| {
        let t = s + Duration::seconds(dt);
        let day = day_folder(&root, local_naive(t).date()); // its own day: s + 130 s can be past midnight
        fs::create_dir_all(&day).unwrap();
        let p = format!("{day}/{}", rollout_name(t, id));
        let meta = format!(
            r#"{{"timestamp":"x","type":"session_meta","payload":{{"id":"{id}","timestamp":"{}","cwd":"/w/kids","source":"vscode"}}}}"#,
            iso(t)
        ) + "\n";
        fs::write(&p, meta).unwrap();
        p
    };
    let a = write(65, "child-a");
    let b = write(130, "child-b");
    let procs = vec![
        proc_(910_001, 1, s, "node /opt/bin/codex HC_TERMINAL_ID=t1"),
        proc_(910_002, 1, s + Duration::seconds(60), "node /opt/bin/codex HC_TERMINAL_ID=t2"),
        proc_(910_003, 1, s + Duration::seconds(120), "node /opt/bin/codex HC_TERMINAL_ID=t3"),
    ];
    let needs = vec![
        Need::new("hc:t1", "codex", "/w/kids", vec![910_001]),
        Need::new("hc:t2", "codex", "/w/kids", vec![910_002]),
        Need::new("hc:t3", "codex", "/w/kids/", vec![910_003]),
    ];
    let mut r = resolver(|r| r.codex_dir = root.clone());
    let got = r.resolve_with(&needs, &set(&[]), &HashMap::new(), Some(&procs));
    assert_eq!(got.get("hc:t2"), Some(&a), "the earlier child gets its own rollout, not none");
    assert_eq!(got.get("hc:t3"), Some(&b), "the later child gets its own rollout");
    assert_eq!(got.get("hc:t1"), None, "the parent with no rollout of its own gets none, not a child's");

    // Alone in the cwd, the earlier child still sees both rollouts and takes neither.
    let mut r = resolver(|r| r.codex_dir = root.clone());
    let got = r.resolve_with(&needs[1..2], &set(&[]), &HashMap::new(), Some(&procs));
    assert_eq!(got.get("hc:t2"), None, "without the rival in the pass, two candidates stay ambiguous");

    // A Codex in another cwd is no rival.
    let other = vec![needs[1].clone(), Need::new("hc:t3", "codex", "/w/elsewhere", vec![910_003])];
    let mut r = resolver(|r| r.codex_dir = root.clone());
    let got = r.resolve_with(&other, &set(&[]), &HashMap::new(), Some(&procs));
    assert_eq!(got.get("hc:t2"), None, "a Codex in another cwd does not split this cwd's rollouts");

    // Started in the same second (lstart has whole seconds), only the child has a rollout: neither can tell whose it is.
    let (_o, one) = tmp();
    let t = s + Duration::seconds(65);
    let one_day = day_folder(&one, local_naive(t).date());
    fs::create_dir_all(&one_day).unwrap();
    let only = format!("{one_day}/{}", rollout_name(t, "child-only"));
    fs::write(&only, format!(r#"{{"timestamp":"x","type":"session_meta","payload":{{"id":"child-only","timestamp":"{}","cwd":"/w/kids"}}}}"#, iso(t)) + "\n").unwrap();
    let same = vec![proc_(910_001, 1, s + Duration::seconds(60), "node /opt/bin/codex HC_TERMINAL_ID=t1"), procs[1].clone()];
    let mut r = resolver(|r| r.codex_dir = one.clone());
    let got = r.resolve_with(&needs[..2], &set(&[]), &HashMap::new(), Some(&same));
    assert_eq!(got.get("hc:t1"), None, "a Codex started in the same second does not take the other's rollout");

    // A Codex that keeps its own (older) rollout open resolves by it and is no rival.
    let (_h, home) = tmp();
    let old_day = day_folder(&format!("{home}/.codex/sessions"), local_naive(s).date());
    fs::create_dir_all(&old_day).unwrap();
    let old = format!("{old_day}/{}", rollout_name(s - Duration::seconds(3600), "resumed"));
    // t2's rollout is written after t3 started (s + 130 s), and t2's is the only one in the folder.
    let (_l, late) = tmp();
    let t = s + Duration::seconds(130);
    let late_day = day_folder(&late, local_naive(t).date());
    fs::create_dir_all(&late_day).unwrap();
    let mine = format!("{late_day}/{}", rollout_name(t, "child-late"));
    fs::write(&mine, format!(r#"{{"timestamp":"x","type":"session_meta","payload":{{"id":"child-late","timestamp":"{}","cwd":"/w/kids"}}}}"#, iso(t)) + "\n").unwrap();
    fs::write(&old, r#"{"timestamp":"x","type":"session_meta","payload":{"id":"resumed","timestamp":"2026-01-01T00:00:00Z","cwd":"/w/kids"}}"#.to_string() + "\n").unwrap();
    let open = old.clone();
    let mut r = resolver(|r| {
        r.codex_dir = late.clone();
        r.home = home.clone();
        r.open_files = Box::new(move |pids| if pids.contains(&910_003) { vec![open.clone()] } else { vec![] });
    });
    let got = r.resolve_with(&needs[1..], &set(&[]), &HashMap::new(), Some(&procs));
    assert_eq!(got.get("hc:t3"), Some(&old), "the later Codex resolves by its open rollout");
    assert_eq!(got.get("hc:t2"), Some(&mine), "it does not split the rollouts: the earlier one still finds its own");
}


/// Review: a Codex that resolves by its own open rollout is no rival, but its rollout is taken: an earlier Codex in
/// the cwd must not take it through the cwd + start match.
#[test]
fn codex_open_rival_keeps_its_rollout() {
    let (_t, home) = tmp();
    let root = format!("{home}/.codex/sessions");
    let s = Utc::now() - Duration::seconds(600);
    let write = |dt: i64, id: &str| {
        let t = s + Duration::seconds(dt);
        let day = day_folder(&root, local_naive(t).date());
        fs::create_dir_all(&day).unwrap();
        let p = format!("{day}/{}", rollout_name(t, id));
        fs::write(&p, format!(r#"{{"timestamp":"x","type":"session_meta","payload":{{"id":"{id}","timestamp":"{}","cwd":"/w/kids"}}}}"#, iso(t)) + "\n").unwrap();
        p
    };
    let b = write(65, "b-open");
    let c = write(130, "c-daemon");
    let procs = vec![
        proc_(920_001, 1, s, "node /opt/bin/codex HC_TERMINAL_ID=t1"),
        proc_(920_002, 1, s + Duration::seconds(60), "node /opt/bin/codex HC_TERMINAL_ID=t2"),
        proc_(920_003, 1, s + Duration::seconds(120), "node /opt/bin/codex HC_TERMINAL_ID=t3"),
    ];
    let needs = vec![
        Need::new("hc:t1", "codex", "/w/kids", vec![920_001]),
        Need::new("hc:t2", "codex", "/w/kids", vec![920_002]),
        Need::new("hc:t3", "codex", "/w/kids", vec![920_003]),
    ];
    let open = b.clone();
    let mut r = resolver(|r| {
        r.codex_dir = root.clone();
        r.home = home.clone();
        r.open_files = Box::new(move |pids| if pids.contains(&920_002) { vec![open.clone()] } else { vec![] });
    });
    let got = r.resolve_with(&needs, &set(&[]), &HashMap::new(), Some(&procs));
    assert_eq!(got.get("hc:t2"), Some(&b), "the open-file Codex keeps its own rollout");
    assert_eq!(got.get("hc:t1"), None, "the earlier Codex does not take the open-file one's rollout");
    assert_eq!(got.get("hc:t3"), Some(&c), "the later Codex gets its own rollout");
}

#[test]
fn hc_wrapper_feed_and_stale_shell() {
    let (_t, dir) = tmp();
    let base = DateTime::parse_from_rfc3339("2026-10-31T10:00:00Z").unwrap().with_timezone(&Utc);
    let procs = vec![
        proc_(500, 1, base, "-zsh HC_TERMINAL_ID=t1"),
        proc_(501, 500, base + Duration::seconds(1), "secretspec run -- claude"),
        proc_(502, 501, base + Duration::seconds(2), "claude HC_TERMINAL_ID=t1"),
    ];
    write_pid_file(&dir, 502, "sid-wrap", base + Duration::seconds(2));

    // Test 22: wrapper tree zsh -> secretspec -> claude with Need.pids = [secretspec, zsh] resolves the log.
    let term = crate::hc::mapper::Term::parse(&serde_json::json!({
        "address": "t1",
        "argv": ["zsh"],
        "pid": 500,
        "foreground": {"name": "secretspec", "argv": ["secretspec", "run", "--", "claude"], "pid": 501},
        "status": {"state": "working", "app": "claude-code"}
    })).unwrap();
    let pane = crate::hc::mapper::pane(&term);
    let a = pane.agent.as_ref().unwrap();
    assert_eq!(a.kind, "claude");
    assert_eq!(pane.process_ids, vec![501, 500]);
    let need = Need::new(&pane.id, &a.kind, "/tmp", pane.process_ids.clone());
    let mut r = resolver(|r| r.claude_dir = dir.clone());
    assert_eq!(
        r.resolve_with(&[need], &set(&[]), &HashMap::new(), Some(&procs)).get("hc:t1"),
        Some(&"sid-wrap".to_string()),
        "feed resolves log through wrapper tree"
    );

    // Test 23: shell in front, kind from a stale status.app, no agent process: no log resolves, no panic.
    let procs_shell = vec![proc_(600, 1, base, "-zsh HC_TERMINAL_ID=t2")];
    let term_shell = crate::hc::mapper::Term::parse(&serde_json::json!({
        "address": "t2",
        "argv": ["zsh"],
        "pid": 600,
        "foreground": {"name": "zsh", "argv": ["zsh"], "pid": 600},
        "status": {"state": "done", "app": "claude-code"}
    })).unwrap();
    let pane_shell = crate::hc::mapper::pane(&term_shell);
    let need_shell = Need::new(&pane_shell.id, &pane_shell.agent.as_ref().unwrap().kind, "/tmp", pane_shell.process_ids.clone());
    let mut r2 = resolver(|r| r.claude_dir = dir);
    assert!(
        r2.resolve_with(&[need_shell], &set(&[]), &HashMap::new(), Some(&procs_shell)).is_empty(),
        "stale shell resolves no log"
    );
}

#[test]
fn agent_in_tree_nearest_and_ties() {
    let t0 = DateTime::parse_from_rfc3339("2026-10-31T10:00:00Z").unwrap().with_timezone(&Utc);
    let procs = vec![
        // Tree 1: wrapper (10) -> claude (11, older) -> bash (12) -> claude -p helper (13, newer)
        proc_(10, 1, t0, "secretspec run -- claude"),
        proc_(11, 10, t0 + Duration::seconds(1), "claude"),
        proc_(12, 11, t0 + Duration::seconds(2), "bash -c helper"),
        proc_(13, 12, t0 + Duration::seconds(10), "claude -p summarize"),
        // Tree 2: wrapper (20) -> two claude children at depth 1 (21 older, 22 newer)
        proc_(20, 1, t0, "secretspec run -- claude"),
        proc_(21, 20, t0 + Duration::seconds(1), "claude"),
        proc_(22, 20, t0 + Duration::seconds(5), "claude"),
        // Tree 3: two-step wrapper (30 -> 31) -> claude (32) and deeper helper (33)
        proc_(30, 1, t0, "secretspec run -- claude"),
        proc_(31, 30, t0 + Duration::seconds(1), "env FOO=1"),
        proc_(32, 31, t0 + Duration::seconds(2), "claude"),
        proc_(33, 32, t0 + Duration::seconds(8), "claude -p sub"),
    ];

    assert_eq!(agent_in_tree(10, "claude", &procs, false).map(|p| p.pid), Some(11), "gate: nearest wins over newer helper");
    assert_eq!(agent_in_tree(10, "claude", &procs, true).map(|p| p.pid), Some(11), "feed: nearest wins over newer helper");
    assert_eq!(hc_agent_process(&[10], "claude", &procs).map(|p| p.pid), Some(11), "hc_agent_process: nearest wins over helper");

    assert_eq!(agent_in_tree(20, "claude", &procs, false), None, "gate: tie at same depth fails closed");
    assert_eq!(agent_in_tree(20, "claude", &procs, true).map(|p| p.pid), Some(22), "feed: tie at same depth picks newest");
    assert_eq!(hc_agent_process(&[20], "claude", &procs).map(|p| p.pid), Some(22), "hc_agent_process: tie picks newest");

    assert_eq!(agent_in_tree(30, "claude", &procs, false).map(|p| p.pid), Some(32), "nearest at depth 2 wins over depth 3");
    assert_eq!(agent_in_tree(999, "claude", &procs, false), None, "unknown root -> None");
}

/// Codex P1 (wrapper-agent twin): a process runs the agent only when its program is the agent (`claude …`), or an
/// interpreter whose script is the agent (`node …/codex`). A program that only names it (`script claude`) does not.
#[test]
fn runs_checks_the_real_executable() {
    let t0 = DateTime::parse_from_rfc3339("2026-10-31T10:00:00Z").unwrap().with_timezone(&Utc);
    let one = |line: &str, kind: &str| agent_in_tree(1, kind, &[proc_(10, 1, t0, line)], false).map(|p| p.pid);
    for (line, kind) in [
        ("claude --resume", "claude"),
        ("/usr/local/bin/claude HC_TERMINAL_ID=t1", "claude"),
        ("node /opt/x/bin/codex HC_TERMINAL_ID=t1", "codex"),
        ("node22 /opt/x/bin/claude", "claude"),
        ("python3.12 /opt/x/bin/pi", "pi"),
        ("bun /usr/local/bin/omp", "omp"),
        ("/usr/local/bin/cursor-agent", "cursor"),
    ] {
        assert_eq!(one(line, kind), Some(10), "{line:?} runs {kind}");
    }
    for (line, kind) in [
        ("script claude", "claude"),
        ("vim claude", "claude"),
        ("cat codex", "codex"),
        ("less /tmp/claude", "claude"),
        ("node --inspect /opt/x/bin/codex", "codex"),
        ("nodemon codex", "codex"),
        ("node", "claude"),
        ("", "claude"),
    ] {
        assert_eq!(one(line, kind), None, "{line:?} does not run {kind}");
    }
    // A wrapper still works through the tree: its child is the agent.
    let procs = [proc_(10, 1, t0, "secretspec run -- claude"), proc_(11, 10, t0, "claude")];
    assert_eq!(agent_in_tree(1, "claude", &procs, false).map(|p| p.pid), Some(11));
    let procs = [proc_(10, 1, t0, "script claude"), proc_(11, 10, t0, "-zsh")];
    assert_eq!(agent_in_tree(1, "claude", &procs, false), None, "script with a shell under it: no agent");
}

#[test]
fn copilot_resolver_open_and_lock_tree() {
    let (_t, home) = tmp();
    let sid_open = "00000000-0000-4000-8000-000000000010";
    let ev_open = format!("{home}/.copilot/session-state/{sid_open}/events.jsonl");
    let lock_open = format!("{home}/.copilot/session-state/{sid_open}/inuse.201.lock");
    fs::create_dir_all(format!("{home}/.copilot/session-state/{sid_open}")).unwrap();
    fs::write(&ev_open, "").unwrap();
    let procs_open = vec![
        proc_(200, 1, Utc::now(), "node /opt/homebrew/bin/copilot HC_TERMINAL_ID=t1"),
        proc_(201, 200, Utc::now(), "/opt/copilot/copilot"),
    ];
    let need_open = Need::new("hc:t1", "copilot", "/w", vec![200]);

    // Open-file route: events.jsonl or lock under <copilot dir>/session-state/<id>/
    let ev_c = ev_open.clone();
    let mut r = resolver(|r| {
        r.home = home.clone();
        r.open_files = Box::new(move |pids| if pids.contains(&201) { vec![ev_c.clone()] } else { vec![] });
    });
    assert_eq!(
        r.resolve_with(std::slice::from_ref(&need_open), &set(&[]), &HashMap::new(), Some(&procs_open)).get("hc:t1"),
        Some(&ev_open),
        "open events.jsonl resolves copilot session"
    );

    let lock_c = lock_open.clone();
    let mut r_lock_open = resolver(|r| {
        r.home = home.clone();
        r.open_files = Box::new(move |pids| if pids.contains(&201) { vec![lock_c.clone()] } else { vec![] });
    });
    assert_eq!(
        r_lock_open.resolve_with(std::slice::from_ref(&need_open), &set(&[]), &HashMap::new(), Some(&procs_open)).get("hc:t1"),
        Some(&ev_open),
        "open lock file resolves copilot session"
    );

    // Open-file route requires mapped events.jsonl to exist on disk.
    let sid_missing = "00000000-0000-4000-8000-000000000012";
    let lock_missing = format!("{home}/.copilot/session-state/{sid_missing}/inuse.201.lock");
    assert_eq!(
        copilot_open_path(&[lock_missing], &[format!("{home}/.copilot")]),
        None,
        "copilot_open_path returns None when mapped events.jsonl does not exist"
    );
    let traversal = format!("{home}/.copilot/session-state/{sid_open}/../{sid_open}/events.jsonl");
    assert_eq!(
        copilot_open_path(&[traversal], &[format!("{home}/.copilot")]),
        None,
        "copilot_open_path rejects /../ traversal paths"
    );

    // Two open sessions -> ambiguous (None); claimed session -> excluded.
    let sid_other = "00000000-0000-4000-8000-000000000011";
    let ev_other = format!("{home}/.copilot/session-state/{sid_other}/events.jsonl");
    fs::create_dir_all(format!("{home}/.copilot/session-state/{sid_other}")).unwrap();
    fs::write(&ev_other, "").unwrap();
    let both = vec![ev_open.clone(), ev_other];
    let mut r_two = resolver(|r| {
        r.home = home.clone();
        r.open_files = Box::new(move |_| both.clone());
    });
    assert_eq!(r_two.resolve_with(std::slice::from_ref(&need_open), &set(&[]), &HashMap::new(), Some(&procs_open)).get("hc:t1"), None);

    let ev_c2 = ev_open.clone();
    let mut r_claimed = resolver(|r| {
        r.home = home.clone();
        r.open_files = Box::new(move |_| vec![ev_c2.clone()]);
    });
    assert_eq!(r_claimed.resolve_with(std::slice::from_ref(&need_open), &set(&[sid_open]), &HashMap::new(), Some(&procs_open)).get("hc:t1"), None);

    // Lock-file route: node -> native copilot child in subtree(agent.pid), mtime >= agent.start - 2s.
    let (_t2, home2) = tmp();
    let start = Utc::now() - Duration::seconds(60);
    let sid = "00000000-0000-4000-8000-000000000020";
    let dir = format!("{home2}/.copilot/session-state/{sid}");
    fs::create_dir_all(&dir).unwrap();
    let ev = format!("{dir}/events.jsonl");
    fs::write(&ev, "").unwrap();
    let lock = format!("{dir}/inuse.301.lock");
    fs::write(&lock, "").unwrap();
    set_mtime(&lock, start - Duration::seconds(1)); // within 2s slack

    let procs = vec![
        proc_(300, 1, start, "node /opt/homebrew/bin/copilot HC_TERMINAL_ID=t2"),
        proc_(301, 300, start + Duration::seconds(1), "/opt/copilot/native/copilot"),
    ];
    let need = Need::new("hc:t2", "copilot", "/w", vec![300]);
    let mut rl = resolver(|r| r.home = home2.clone());
    assert_eq!(
        rl.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("hc:t2"),
        Some(&ev),
        "native child pid lock resolves via subtree(agent.pid)"
    );

    // Stale lock (pid matches, mtime < agent.start - 2s) is rejected.
    set_mtime(&lock, start - Duration::seconds(10));
    let mut r_stale = resolver(|r| r.home = home2.clone());
    assert_eq!(
        r_stale.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("hc:t2"),
        None,
        "stale lock older than agent.start - 2s is rejected"
    );
}

#[test]
fn copilot_two_panes_claimed_and_mtime_bound() {
    let (_t, home) = tmp();
    let start = Utc::now() - Duration::seconds(60);
    let make_sess = |base: &str, sid: &str, pid: i32, mod_at: Date| -> String {
        let d = format!("{base}/session-state/{sid}");
        fs::create_dir_all(&d).unwrap();
        let ev = format!("{d}/events.jsonl");
        fs::write(&ev, "").unwrap();
        let lk = format!("{d}/inuse.{pid}.lock");
        fs::write(&lk, "").unwrap();
        set_mtime(&lk, mod_at);
        ev
    };

    let copilot_default = format!("{home}/.copilot");
    let ev_a = make_sess(&copilot_default, "sess-a", 401, start);
    let ev_b = make_sess(&copilot_default, "sess-b", 403, start + Duration::seconds(5));
    let procs = vec![
        proc_(400, 1, start, "node /opt/homebrew/bin/copilot HC_TERMINAL_ID=ta"),
        proc_(401, 400, start, "/opt/copilot/copilot"),
        proc_(402, 1, start + Duration::seconds(5), "node /opt/homebrew/bin/copilot HC_TERMINAL_ID=tb"),
        proc_(403, 402, start + Duration::seconds(5), "/opt/copilot/copilot"),
    ];
    let na = Need::new("hc:ta", "copilot", "/w", vec![400]);
    let nb = Need::new("hc:tb", "copilot", "/w", vec![402]);

    let mut r = resolver(|r| r.home = home.clone());
    let got = r.resolve_with(&[na.clone(), nb.clone()], &set(&[]), &HashMap::new(), Some(&procs));
    assert_eq!(got.get("hc:ta"), Some(&ev_a));
    assert_eq!(got.get("hc:tb"), Some(&ev_b));

    // Claimed session excluded (by full path and by session id).
    let mut r2 = resolver(|r| r.home = home.clone());
    let got2 = r2.resolve_with(&[na.clone(), nb.clone()], &set(&[&ev_a, "sess-b"]), &HashMap::new(), Some(&procs));
    assert!(got2.is_empty(), "claimed copilot sessions excluded: {got2:?}");

    // Env candidates: $COPILOT_HOME, $XDG_STATE_HOME/.copilot, and last-match prevents argv shadowing.
    let (_t2, custom) = tmp();
    let (_t3, xdg) = tmp();
    let (_t4, decoy) = tmp();
    let ev_custom = make_sess(&custom, "sess-custom", 501, start);
    let ev_xdg = make_sess(&format!("{xdg}/.copilot"), "sess-xdg", 503, start);
    make_sess(&decoy, "sess-decoy", 501, start);
    let env_procs = vec![
        proc_(
            500,
            1,
            start,
            &format!("node /opt/homebrew/bin/copilot --prompt COPILOT_HOME={decoy} COPILOT_HOME={custom} XDG_STATE_HOME={xdg}"),
        ),
        proc_(501, 500, start, "/opt/copilot/copilot"),
        proc_(
            502,
            1,
            start,
            &format!("node /opt/homebrew/bin/copilot --prompt XDG_STATE_HOME={decoy} XDG_STATE_HOME={xdg}"),
        ),
        proc_(503, 502, start, "/opt/copilot/copilot"),
    ];
    let mut re = resolver(|r| r.home = home.clone());
    let got_env = re.resolve_with(
        &[Need::new("hc:tc", "copilot", "/w", vec![500]), Need::new("hc:td", "copilot", "/w", vec![502])],
        &set(&[]),
        &HashMap::new(),
        Some(&env_procs),
    );
    assert_eq!(got_env.get("hc:tc"), Some(&ev_custom), "last COPILOT_HOME wins over argv text and XDG_STATE_HOME");
    assert_eq!(got_env.get("hc:td"), Some(&ev_xdg), "last XDG_STATE_HOME/.copilot wins over argv text");

    // The newest-first walk finds a matching folder behind many newer ones while its mtime >= agent.start - 2s.
    let (_t5, many_home) = tmp();
    let target_ev = make_sess(&format!("{many_home}/.copilot"), "sess-fresh-folder", 601, start);
    let target_dir = format!("{many_home}/.copilot/session-state/sess-fresh-folder");
    set_mtime(&target_dir, start);
    for i in 0..70 {
        let d = format!("{many_home}/.copilot/session-state/newer-{i:03}");
        fs::create_dir_all(&d).unwrap();
        set_mtime(&d, start + Duration::seconds(i + 1));
    }
    let many_procs = vec![proc_(600, 1, start, "node /opt/homebrew/bin/copilot"), proc_(601, 600, start, "/opt/copilot/copilot")];
    let mut rm = resolver(|r| r.home = many_home.clone());
    assert_eq!(
        rm.resolve_with(&[Need::new("hc:tm", "copilot", "/w", vec![600])], &set(&[]), &HashMap::new(), Some(&many_procs)).get("hc:tm"),
        Some(&target_ev),
        "newest-first scan finds the matching lock behind many newer folders when folder mtime >= start - 2s"
    );

    // Folders with mtime < agent.start - 2s are never read (both stale lock and unbumped-folder lock are skipped).
    let (_t6, old_home) = tmp();
    make_sess(&format!("{old_home}/.copilot"), "sess-stale-both", 603, start - Duration::seconds(10));
    set_mtime(&format!("{old_home}/.copilot/session-state/sess-stale-both"), start - Duration::seconds(10));
    make_sess(&format!("{old_home}/.copilot"), "sess-old-dir-only", 603, start);
    set_mtime(&format!("{old_home}/.copilot/session-state/sess-old-dir-only"), start - Duration::seconds(10));
    let old_procs = vec![proc_(602, 1, start, "node /opt/homebrew/bin/copilot"), proc_(603, 602, start, "/opt/copilot/copilot")];
    let mut ro = resolver(|r| r.home = old_home.clone());
    assert_eq!(
        ro.resolve_with(&[Need::new("hc:to", "copilot", "/w", vec![602])], &set(&[]), &HashMap::new(), Some(&old_procs)).get("hc:to"),
        None,
        "folders older than agent.start - 2s are never read"
    );
}

#[test]
fn copilot_session_switch_and_ambiguous_locks() {
    let (_t, home) = tmp();
    let start = Utc::now() - Duration::seconds(60);
    let make = |base: &str, sid: &str, pid: i32, lock_at: Date, ev_at: Date| -> String {
        let d = format!("{base}/session-state/{sid}");
        fs::create_dir_all(&d).unwrap();
        let ev = format!("{d}/events.jsonl");
        fs::write(&ev, "").unwrap();
        set_mtime(&ev, ev_at);
        let lk = format!("{d}/inuse.{pid}.lock");
        fs::write(&lk, "").unwrap();
        set_mtime(&lk, lock_at);
        set_mtime(&d, lock_at);
        ev
    };

    let base = format!("{home}/.copilot");
    let ev1 = make(&base, "sess-1", 701, start + Duration::seconds(1), start + Duration::seconds(2));
    let procs = vec![
        proc_(700, 1, start, "node /opt/homebrew/bin/copilot HC_TERMINAL_ID=tsw"),
        proc_(701, 700, start + Duration::seconds(1), "/opt/copilot/copilot"),
    ];
    let need = Need::new("hc:tsw", "copilot", "/w", vec![700]);
    let mut r = resolver(|r| {
        r.home = home.clone();
        r.recheck = 0.0;
    });
    assert_eq!(r.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("hc:tsw"), Some(&ev1));

    // Same process switches session (/new or /resume): old lock remains, new events.jsonl is newer.
    let ev2 = make(&base, "sess-2", 701, start + Duration::seconds(5), start + Duration::seconds(10));
    assert_eq!(
        r.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("hc:tsw"),
        Some(&ev2),
        "long-lived resolver rechecks copilot and picks newer events.jsonl"
    );

    // Fresh resolver with two fresh locks for the same pid also picks the newer events.jsonl.
    let mut r_fresh = resolver(|r| r.home = home.clone());
    assert_eq!(
        r_fresh.resolve_with(std::slice::from_ref(&need), &set(&[]), &HashMap::new(), Some(&procs)).get("hc:tsw"),
        Some(&ev2),
        "two fresh locks for same pid: newer events.jsonl wins"
    );

    // Tie within 1 s -> Ambiguous -> None (does not fall through to fallback dirs).
    let (_t2, ch) = tmp();
    let (_t3, home_amb) = tmp();
    make(&ch, "tie-a", 801, start + Duration::seconds(2), start + Duration::seconds(10));
    make(&ch, "tie-b", 801, start + Duration::seconds(2), start + Duration::seconds(10) + Duration::milliseconds(500));
    make(&format!("{home_amb}/.copilot"), "fallback-sess", 801, start + Duration::seconds(2), start + Duration::seconds(20));
    let amb_procs = vec![
        proc_(800, 1, start, &format!("node /opt/homebrew/bin/copilot COPILOT_HOME={ch}")),
        proc_(801, 800, start + Duration::seconds(1), "/opt/copilot/copilot"),
    ];
    let mut ra = resolver(|r| r.home = home_amb.clone());
    assert_eq!(
        ra.resolve_with(&[Need::new("hc:tamb", "copilot", "/w", vec![800])], &set(&[]), &HashMap::new(), Some(&amb_procs)).get("hc:tamb"),
        None,
        "tie within 1s is Ambiguous and returns None without falling through"
    );
}

#[test]
fn copilot_dirs_require_absolute_and_no_parent_traversal() {
    let home = "/home/u";
    for bad in ["rel/copilot", "~/copilot", "~", "/tmp/../escape", "/tmp/.."] {
        assert_eq!(
            copilot_dirs(&format!("copilot COPILOT_HOME={bad} XDG_STATE_HOME={bad}"), home),
            vec!["/home/u/.copilot".to_string()],
            "non-absolute or traversal env dir {bad:?} must be ignored"
        );
    }
    assert_eq!(
        copilot_dirs("copilot COPILOT_HOME=/opt/cp XDG_STATE_HOME=/var/state", home),
        vec!["/opt/cp".to_string(), "/var/state/.copilot".to_string(), "/home/u/.copilot".to_string()]
    );
}
