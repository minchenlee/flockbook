//! Finds the log of an agent pane that herdr reports without `agent_session` (Swift: `SessionResolver.swift`).
//! Read-only: one process listing, the open files of the agent's process tree, and the first line of candidate logs.
//! It never sends anything to a pane. Synchronous (Swift: an actor).
//!
//! 1. The pane's process ([`need_agent`]): from the pids the host gives (hc panes: foreground first), else from a
//!    [`PaneLocator`]. Herdr's TUI panes give none: [`HerdrEnvLocator`] finds them by `HERDR_PANE_ID` +
//!    `HERDR_SOCKET_PATH` in the env. This step is the only one that knows the host.
//! 2. A log file that the agent's process tree holds open. Exactly one, or none.
//! 3. Grok Build only: the session `active_sessions.json` lists for the agent's pid.
//! 4. Codex only: the rollout whose `session_meta` cwd is the pane's cwd and that started at or after the agent.
//!    One of them: see [`SessionResolver::codex_pick`] ("/clear" starts another rollout in the same process).
//!
//! Steps 2 to 4 (and Claude's `<pid>.json`, pi's session folders, agy's presence lock) need only the agent's pid,
//! cwd and kind: any host that gives pids resolves the same way, with [`PidsOnly`] as its locator.
//!
//! Processes and open files come from a [`ProcessSource`]: macOS (and other unix) run `ps` and `lsof` as Swift does;
//! Linux reads `/proc` (with the environ, like `ps -E`); Windows lists processes with the `sysinfo` crate but cannot
//! list open files (see `resolver/windows.rs`). The pure logic takes process lists as arguments, so checks inject
//! them.

use crate::session_log::{self, deleting_last_path_component, home_dir, is_abs_path, last_path_component, standardize_path};
use crate::util::Date;
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, LazyLock};
use std::time::{Instant, SystemTime};

mod herdr;
mod linux;
#[cfg(all(unix, not(target_os = "linux")))]
mod macos;
#[cfg(windows)]
mod windows;

pub use herdr::{agent_process, HerdrEnvLocator};
pub use linux::{parse_linux_stat, LinuxProcSource};
#[cfg(all(unix, not(target_os = "linux")))]
pub use macos::MacProcessSource;
#[cfg(windows)]
pub use windows::WindowsProcessSource;

/// One process: as `ps -E -ww -o pid=,ppid=,lstart=,command=` prints it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Proc {
    pub pid: i32,
    pub ppid: i32,
    pub start: Date,
    /// Command line followed by the environment, as `ps -E` prints it.
    pub line: String,
    /// The command line's words, when the source gives them apart (Windows): a word can hold spaces
    /// (`C:\Program Files\…`). Empty: the words are `line` split at spaces.
    pub argv: Vec<String>,
}

/// One agent whose log is wanted, as the resolver core takes it: no host in it. `pane_id` is only a key (results and
/// the cache are by it); the resolver reads it only through the [`PaneLocator`] when `pids` is empty.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Need {
    pub pane_id: String,
    pub kind: String,
    pub cwd: String,
    /// Process ids to start from (foreground first), when the host gives them (herdr's hc panes). Empty: the
    /// resolver's [`PaneLocator`] finds the agent (herdr's TUI panes, by `HERDR_PANE_ID`).
    pub pids: Vec<i32>,
    /// The terminal's title: Codex names its current thread there ([`codex_thread`]). Empty: not known.
    pub title: String,
    /// The log this same agent process had before, when the caller kept it. A Codex keeps it while no other is sure.
    pub had: Option<String>,
}

impl Need {
    pub fn new(pane_id: &str, kind: &str, cwd: &str, pids: Vec<i32>) -> Need {
        Need { pane_id: pane_id.into(), kind: kind.into(), cwd: cwd.into(), pids, title: String::new(), had: None }
    }

    /// Codex: the thread its title names.
    fn thread(&self) -> Option<String> {
        if self.kind == "codex" { codex_thread(&self.title) } else { None }
    }
}

/// Another Codex in the same folder: its start, and the thread its title names.
struct Rival {
    start: Date,
    thread: Option<String>,
}

/// What tells the logs of agents in one folder apart. `had`: Codex: the rollout this process had before. `strangers`:
/// whether a Codex that is no need may run in the folder.
struct Others<'a> {
    rivals: &'a [Rival],
    had: Option<&'a str>,
    strangers: &'a dyn Fn() -> bool,
}

/// A thread its title names has its rollout a moment after the message: looked for every `retry` seconds this long.
pub const NEW_THREAD_S: f64 = 60.0;

/// A Claude pane whose herdr session is not shown: `teammate` is herdr's session, `lead` the log shown instead.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LeadSwap {
    pub teammate: String,
    pub lead: Option<String>,
}

/// A Claude pane and the session herdr names for it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LeadAsk {
    pub pane_id: String,
    pub session_id: String,
}

impl LeadAsk {
    pub fn new(pane_id: &str, session_id: &str) -> LeadAsk {
        LeadAsk { pane_id: pane_id.into(), session_id: session_id.into() }
    }
}

/// One pass over the Claude panes: the panes whose log is not shown (paneId → swap), and the sessions judged to be a
/// lead's log, which the panes show as herdr names them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeadPass {
    pub swaps: HashMap<String, LeadSwap>,
    pub leads: HashSet<String>,
}

/// Step 1 for a need without pids: the agent process of a pane, found the host's way. The only host-specific part of
/// the resolver (Swift: `PaneLocator`).
pub trait PaneLocator: Send + Sync {
    fn agent_process(&self, pane_id: &str, procs: &[Proc]) -> Option<Proc>;
}

/// The locator of a host that gives every agent's pids: a need without pids has no agent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PidsOnly;
impl PaneLocator for PidsOnly {
    fn agent_process(&self, _: &str, _: &[Proc]) -> Option<Proc> {
        None
    }
}

/// The agent process of a need: from its pids ([`hc_agent_process`]) when it has any, else from `locator`.
pub fn need_agent(n: &Need, locator: &dyn PaneLocator, procs: &[Proc]) -> Option<Proc> {
    if n.pids.is_empty() {
        locator.agent_process(&n.pane_id, procs)
    } else {
        hc_agent_process(&n.pids, &n.kind, procs)
    }
}

/// The open files of a process tree (injected by checks).
pub type OpenFiles = Box<dyn Fn(&[i32]) -> Vec<String>>;

/// Where the process table and the open files come from. Read-only.
pub trait ProcessSource: Send + Sync {
    /// This user's processes, each with its command line and environment (`Proc::line`).
    fn processes(&self) -> Vec<Proc>;
    /// Absolute paths that the given processes hold open. Empty where the platform cannot list them.
    fn open_files(&self, pids: &[i32]) -> Vec<String>;
}

/// The source of the host platform: `/proc` on Linux, `ps` + `lsof` on macOS and other unix, `sysinfo` on Windows
/// (no open files there). Other platforms get [`NoProcessSource`] (nothing resolves).
pub fn default_source() -> Box<dyn ProcessSource> {
    #[cfg(target_os = "linux")]
    return Box::new(LinuxProcSource::new());
    #[cfg(all(unix, not(target_os = "linux")))]
    return Box::new(MacProcessSource);
    #[cfg(windows)]
    return Box::new(WindowsProcessSource);
    #[cfg(not(any(unix, windows)))]
    return Box::new(NoProcessSource);
}

/// A source that sees nothing.
pub struct NoProcessSource;
impl ProcessSource for NoProcessSource {
    fn processes(&self) -> Vec<Proc> {
        Vec::new()
    }
    fn open_files(&self, _: &[i32]) -> Vec<String> {
        Vec::new()
    }
}

/// This user's processes on the host ([`default_source`]).
pub fn processes() -> Vec<Proc> {
    default_source().processes()
}

/// The files the given processes hold open on the host ([`default_source`]); empty for no pids.
pub fn open_files(pids: &[i32]) -> Vec<String> {
    if pids.is_empty() {
        return vec![];
    }
    default_source().open_files(pids)
}

/// `stamp`: hc Claude panes only: the mtime of the pid file the entry came from (inner None: no file).
struct Entry {
    pid: Option<i32>,
    path: Option<String>,
    checked: Instant,
    stamp: Option<Option<SystemTime>>,
    stamp_pid: Option<i32>,
    stamp_dir: String,
    need_pids: Vec<i32>,
    /// Codex: the thread the title named, and since when `path` is not (yet) that thread's.
    thread: Option<String>,
    unnamed: Option<Instant>,
}

/// `mate` None: undecided. `fin`: decided, or undecided after `verdict_cap` bytes; read again only if it shrinks.
#[derive(Clone, Copy)]
struct Verdict {
    file: u64,
    size: u64,
    mate: Option<bool>,
    fin: bool,
}

pub struct SessionResolver {
    /// Step 1 for needs without pids (herdr's TUI panes: [`HerdrEnvLocator`]).
    locator: Arc<dyn PaneLocator>,
    pub codex_dir: String,
    pub projects_dir: String,
    pub claude_dir: String,
    pub pi_agent_dir: String,
    /// omp's sessions root, unless its process sets `PI_CODING_AGENT_DIR`.
    pub omp_sessions_dir: String,
    pub agy_dir: String,
    /// The home folder the open-file route matches logs under (`~/.codex/sessions/`, `~/.claude/projects/`, ...).
    pub home: String,
    /// Unresolved panes are tried again after this (seconds); resolved ones are re-checked after `recheck`.
    pub retry: f64,
    pub recheck: f64,
    /// The most bytes read of one log to judge it.
    pub verdict_cap: usize,
    /// The session runs on another machine: the resolver is off.
    pub remote: bool,
    /// The open files of a process tree (the source's, unless a check injects them).
    pub open_files: OpenFiles,
    /// The process table (`resolve_with` without `procs`).
    source: Arc<dyn ProcessSource>,
    verdict_reads: usize,
    cache: HashMap<String, Entry>,
    verdicts: HashMap<String, Verdict>,
    last_lead: HashMap<String, String>,
    located: HashMap<String, String>,
}

/// Agent kinds whose session id herdr reports through its own integration (`herdr integration install <kind>`).
pub const HERDR_INTEGRATIONS: [&str; 3] = ["claude", "codex", "grok"];

/// On a host nothing guesses a session from its files, so an agent herdr reports with no session id has no
/// conversation until herdr's integration is installed there. The command to run on the host, or None.
pub fn host_setup(kind: &str, session_id: Option<&str>, remote: bool) -> Option<String> {
    if !remote || session_id.is_some() || !HERDR_INTEGRATIONS.contains(&kind) {
        return None;
    }
    Some(format!("herdr integration install {kind}"))
}

/// Swift's `max(by:)`: the first of the greatest elements.
fn max_by_first<T, I: IntoIterator<Item = T>>(it: I, less: impl Fn(&T, &T) -> bool) -> Option<T> {
    let mut best: Option<T> = None;
    for e in it {
        best = match best {
            Some(b) if !less(&b, &e) => Some(b),
            _ => Some(e),
        };
    }
    best
}

fn mtime(path: &str) -> Option<SystemTime> {
    std::fs::symlink_metadata(path).ok()?.modified().ok()
}

fn read_prefix(path: &str, n: usize) -> Option<Vec<u8>> {
    let f = std::fs::File::open(path).ok()?;
    let mut out = vec![];
    f.take(n as u64).read_to_end(&mut out).ok()?;
    Some(out)
}

#[cfg(unix)]
fn file_number(_path: &str, m: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    m.ino()
}

/// Windows: the volume serial and file index (`GetFileInformationByHandle`), as the inode on Unix. 0 when it cannot
/// be read: then a replaced log keeps its verdict until it shrinks.
#[cfg(windows)]
fn file_number(path: &str, _m: &std::fs::Metadata) -> u64 {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
    let Ok(f) = std::fs::File::open(path) else { return 0 };
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid open handle and a zeroed out-struct of the right type.
    if unsafe { GetFileInformationByHandle(f.as_raw_handle() as _, &mut info) } == 0 {
        return 0;
    }
    let index = (info.nFileIndexHigh as u64) << 32 | info.nFileIndexLow as u64;
    index ^ ((info.dwVolumeSerialNumber as u64) << 48)
}

#[cfg(not(any(unix, windows)))]
fn file_number(_path: &str, _m: &std::fs::Metadata) -> u64 {
    0
}

impl SessionResolver {
    /// Defaults as in Swift: `~/.codex/sessions`, `~/.claude/projects`, `~/.claude/sessions`, `~/.pi/agent`,
    /// `~/.gemini/antigravity-cli`; retry 5 s, recheck 30 s, verdict cap 8 MB; the host's processes and open files
    /// ([`default_source`]). Needs without pids are found as herdr's TUI panes of the session at `socket_path`.
    pub fn new(socket_path: &str) -> SessionResolver {
        Self::with_locator(Arc::new(HerdrEnvLocator::new(socket_path)))
    }

    /// [`new`](Self::new) with another step 1 for needs without pids ([`PidsOnly`]: a host that always gives pids).
    pub fn with_locator(locator: Arc<dyn PaneLocator>) -> SessionResolver {
        let home = home_dir();
        let source: Arc<dyn ProcessSource> = Arc::from(default_source());
        let files = source.clone();
        SessionResolver {
            locator,
            codex_dir: session_log::default_dir("codex").to_string_lossy().into_owned(),
            projects_dir: session_log::default_dir("claude").to_string_lossy().into_owned(),
            claude_dir: home.clone() + "/.claude/sessions",
            pi_agent_dir: home.clone() + "/.pi/agent",
            omp_sessions_dir: home.clone() + "/.omp/agent/sessions",
            agy_dir: home.clone() + "/.gemini/antigravity-cli",
            home,
            retry: 5.0,
            recheck: 30.0,
            verdict_cap: 8 << 20,
            remote: false,
            open_files: Box::new(move |pids: &[i32]| if pids.is_empty() { vec![] } else { files.open_files(pids) }),
            source,
            verdict_reads: 0,
            cache: HashMap::new(),
            verdicts: HashMap::new(),
            last_lead: HashMap::new(),
            located: HashMap::new(),
        }
    }

    /// Processes and open files from `source` instead of the host's.
    pub fn with_source(mut self, source: Box<dyn ProcessSource>) -> SessionResolver {
        let source: Arc<dyn ProcessSource> = Arc::from(source);
        let files = source.clone();
        self.open_files = Box::new(move |pids: &[i32]| if pids.is_empty() { vec![] } else { files.open_files(pids) });
        self.source = source;
        self
    }

    /// Retry and recheck intervals in seconds.
    pub fn with_intervals(mut self, retry: f64, recheck: f64) -> SessionResolver {
        self.retry = retry;
        self.recheck = recheck;
        self
    }

    /// How many times a log was read to judge it.
    pub fn verdict_reads(&self) -> usize {
        self.verdict_reads
    }

    // MARK: - Teammates

    /// Judges the log herdr names for each Claude pane. A lead's log is shown as it is and becomes the pane's last
    /// lead. A teammate's log, an undecided one or one not found is never shown: the pane gets its last lead (judged
    /// again, and unless another pane shows that log), else no log.
    pub fn leads(&mut self, asks: &[LeadAsk], claimed: &HashSet<String>) -> LeadPass {
        if self.remote {
            return LeadPass { swaps: HashMap::new(), leads: asks.iter().map(|a| a.session_id.clone()).collect() };
        }
        let ids: HashSet<&str> = asks.iter().map(|a| a.pane_id.as_str()).collect();
        self.last_lead.retain(|k, _| ids.contains(k.as_str()));
        let mut pass = LeadPass::default();
        let mut asked: HashSet<String> = HashSet::new();
        for a in asks {
            let p = self.path(&a.session_id);
            if let Some(p) = p {
                asked.insert(p.clone());
                if self.judge(&p) == Some(false) {
                    self.last_lead.insert(a.pane_id.clone(), p);
                    pass.leads.insert(a.session_id.clone());
                }
            }
        }
        asked.extend(self.last_lead.values().cloned());
        self.verdicts.retain(|k, _| asked.contains(k));
        self.located.retain(|k, _| asks.iter().any(|a| &a.session_id == k));
        let shown: HashSet<String> =
            claimed.iter().map(|c| if is_abs_path(c) { standardize_path(c) } else { c.clone() }).collect();
        for a in asks {
            if pass.leads.contains(&a.session_id) {
                continue;
            }
            let lead = match self.last_lead.get(&a.pane_id).cloned() {
                Some(l) => {
                    let elsewhere = self.last_lead.iter().any(|(k, v)| k != &a.pane_id && v == &l);
                    if self.judge(&l) != Some(false) || is_claimed(&l, &shown) || elsewhere {
                        None
                    } else {
                        Some(l)
                    }
                }
                None => None,
            };
            pass.swaps.insert(a.pane_id.clone(), LeadSwap { teammate: a.session_id.clone(), lead });
        }
        pass
    }

    /// Whether the log at `path` is a teammate's, None while undecided. A decided verdict is kept for the same file
    /// (file number) while it does not shrink.
    fn judge(&mut self, path: &str) -> Option<bool> {
        let m = std::fs::symlink_metadata(path).ok()?;
        let (file, size) = (file_number(path, &m), m.len());
        if let Some(v) = self.verdicts.get_mut(path) {
            if v.file == file && size >= v.size && (v.fin || size == v.size) {
                v.size = size;
                return v.mate;
            }
        }
        self.verdict_reads += 1;
        let (mate, capped) = teammate_verdict_path(path, self.verdict_cap);
        self.verdicts.insert(path.into(), Verdict { file, size, mate, fin: mate.is_some() || capped });
        mate
    }

    /// Session id → its log's standardized path, kept while the file is there.
    fn path(&mut self, id_or_path: &str) -> Option<String> {
        if is_abs_path(id_or_path) {
            return Some(standardize_path(id_or_path));
        }
        if let Some(p) = self.located.get(id_or_path) {
            if Path::new(p).exists() {
                let next = session_log::continued(Path::new(p), Some(Path::new(&self.projects_dir))).to_string_lossy().into_owned();
                self.located.insert(id_or_path.into(), next.clone());
                return Some(next);
            }
        }
        let p = session_log::locate("claude", id_or_path, &self.projects_dir)
            .map(|u| standardize_path(&u.to_string_lossy()));
        match &p {
            Some(p) => {
                self.located.insert(id_or_path.into(), p.clone());
            }
            None => {
                self.located.remove(id_or_path);
            }
        }
        p
    }

    // MARK: - Resolve

    /// Log paths for the given panes (paneId → absolute `.jsonl` path, or for hc Claude a session id). `claimed`:
    /// session ids or paths that other panes already use; they are never handed out again.
    pub fn resolve(&mut self, needs: &[Need], claimed: &HashSet<String>) -> HashMap<String, String> {
        self.resolve_with(needs, claimed, &HashMap::new(), None)
    }

    /// `resolve` with `claimed_cwd` (the cwd of the pane behind a claim, where known: a Codex claim from a pane in
    /// another cwd than the rollout's does not hide it) and `procs` (a process list to use instead of listing them).
    pub fn resolve_with(
        &mut self,
        needs: &[Need],
        claimed: &HashSet<String>,
        claimed_cwd: &HashMap<String, String>,
        procs: Option<&[Proc]>,
    ) -> HashMap<String, String> {
        if self.remote {
            return HashMap::new();
        }
        let ids: HashSet<&str> = needs.iter().map(|n| n.pane_id.as_str()).collect();
        self.cache.retain(|k, _| ids.contains(k.as_str()));
        let now = Instant::now();
        let due: Vec<&Need> = needs
            .iter()
            .filter(|n| match self.cache.get(&n.pane_id) {
                None => true,
                Some(e) => {
                    let new = e.unnamed.is_some_and(|t| now.duration_since(t).as_secs_f64() < NEW_THREAD_S);
                    let wait = if e.path.is_none() || new || self.waits_for_log(e) { self.retry } else { self.recheck };
                    now.duration_since(e.checked).as_secs_f64() >= wait || self.pid_file_changed(e) || e.need_pids != n.pids || e.thread != n.thread()
                }
            })
            .collect();
        if !due.is_empty() {
            let listed;
            let procs: &[Proc] = match procs {
                Some(p) => p,
                None => {
                    listed = self.source.processes();
                    &listed
                }
            };
            let locator = self.locator.clone();
            let agent_of = |n: &Need| need_agent(n, locator.as_ref(), procs);
            // Two pi (or omp) in one cwd with one session folder: each one's start splits its files between them. Both
            // count: two cwds can name one folder (/w/a-b, /w/a/b), one cwd can have two (omp's PI_CODING_AGENT_DIR).
            let pi_starts: Vec<(String, (String, String), Date)> = needs
                .iter()
                .filter(|n| pi_like(&n.kind))
                .filter_map(|n| {
                    let cwd = standardize_path(&n.cwd);
                    agent_of(n).map(|a| (n.pane_id.clone(), (self.pi_dir(&n.kind, &cwd, &a.line), cwd), a.start))
                })
                .collect();
            // Two Codex in one cwd that keep no rollout open (clients of a shared `codex app-server`, which holds them):
            // the cwd + start match splits the rollouts between them by start, as for pi.
            // A Codex that keeps its own rollout open resolves by it and is no rival; its rollout is taken for the others.
            let mut codex_open: Vec<(String, String)> = vec![];
            let mut codex_starts: Vec<(String, String, Date, i32)> = needs
                .iter()
                .filter(|n| n.kind == "codex")
                .filter_map(|n| agent_of(n).map(|a| (n.pane_id.clone(), standardize_path(&n.cwd), a.start, a.pid)))
                .collect();
            let shared: HashSet<String> = codex_starts
                .iter()
                .filter(|(p, c, _, _)| codex_starts.iter().any(|(q, d, _, _)| q != p && d == c))
                .map(|(p, _, _, _)| p.clone())
                .collect();
            codex_starts.retain(|(p, _, _, pid)| {
                if !shared.contains(p) {
                    return false;
                }
                let mut open = (self.open_files)(&subtree(*pid, procs));
                open.retain(|f| !(last_path_component(f).starts_with("rollout-") && codex_subagent_rollout(f)));
                match log_path(&open, "codex", None, &self.home) {
                    Some(own) => {
                        codex_open.push((p.clone(), own));
                        false
                    }
                    None => true,
                }
            });
            // Earliest agent first: it takes its file before a later one looks.
            let mut ordered: Vec<(&Need, Option<Proc>)> = due.iter().map(|n| (*n, agent_of(n))).collect();
            let far = DateTime::<Utc>::MAX_UTC;
            ordered.sort_by(|a, b| {
                let ka = (a.1.as_ref().map(|p| p.start).unwrap_or(far), &a.0.pane_id);
                let kb = (b.1.as_ref().map(|p| p.start).unwrap_or(far), &b.0.pane_id);
                ka.cmp(&kb)
            });
            for (n, agent) in ordered {
                // agy: /new or /resume swaps the presence lock in the same process, so every recheck reads it again.
                // omp swaps the log it keeps open the same way; with none open, its last one stays.
                // Codex: "/clear" starts another rollout in the same process (`codex_pick`); its last one stays too.
                if let Some(old) = self.cache.get(&n.pane_id) {
                    if let Some(path) = &old.path {
                        let swapped = || {
                            let open = agent.as_ref().map(|a| (self.open_files)(&subtree(a.pid, procs))).unwrap_or_default();
                            log_path(&open, "omp", None, &self.home).is_some_and(|p| p != *path)
                        };
                        if old.pid.is_some()
                            && old.pid == agent.as_ref().map(|a| a.pid)
                            && !self.pid_file_changed(old)
                            && n.kind != "agy"
                            && n.kind != "codex"
                            && (!pi_like(&n.kind) || Path::new(path).exists())
                            && !self.waits_for_log(old)
                            && !(n.kind == "omp" && swapped())
                        {
                            let e = self.cache.get_mut(&n.pane_id).unwrap();
                            e.checked = now;
                            e.need_pids = n.pids.clone();
                            continue;
                        }
                    }
                }
                let mut taken = claimed.clone();
                for (p, e) in &self.cache {
                    if p != &n.pane_id {
                        if let Some(path) = &e.path {
                            taken.insert(path.clone());
                        }
                    }
                }
                for (p, own) in &codex_open {
                    if p != &n.pane_id {
                        taken.insert(own.clone());
                    }
                }
                let mine = pi_starts.iter().find(|(pane, _, _)| pane == &n.pane_id).map(|(_, d, _)| d);
                let rivals: Vec<Rival> = if n.kind == "codex" {
                    let cwd = standardize_path(&n.cwd);
                    let thread = |pane: &str| needs.iter().find(|n| n.pane_id == pane).and_then(Need::thread);
                    codex_starts
                        .iter()
                        .filter(|(pane, c, _, _)| pane != &n.pane_id && c == &cwd)
                        .map(|(pane, _, s, _)| Rival { start: *s, thread: thread(pane) })
                        .collect()
                } else {
                    pi_starts
                        .iter()
                        .filter(|(pane, d, _)| pane != &n.pane_id && Some(d) == mine)
                        .map(|(_, _, s)| Rival { start: *s, thread: None })
                        .collect()
                };
                // Codex: the rollout this same process had.
                let pid = agent.as_ref().map(|a| a.pid);
                let had = self.cache.get(&n.pane_id).filter(|e| pid.is_some() && e.pid == pid).and_then(|e| e.path.clone());
                let had = had.or_else(|| n.had.clone()).filter(|_| n.kind == "codex");
                let strangers = || self.codex_strangers(n, needs, procs, &agent_of);
                let mut found = agent.as_ref().map(|a| self.find(n, a, procs, &taken, claimed_cwd, &Others { rivals: &rivals, had: had.as_deref(), strangers: &strangers }));
                if let Some(f) = found.as_mut().filter(|f| f.0.is_none()) {
                    f.0 = had.filter(|p| !is_claimed_in_cwd(p, &taken, &n.cwd, claimed_cwd) && Path::new(p).exists());
                }
                let thread = n.thread();
                let path = found.as_ref().and_then(|f| f.0.clone());
                let named = thread.as_ref().is_none_or(|t| path.as_ref().is_some_and(|p| self.codex_named(p, t)));
                let since = self.cache.get(&n.pane_id).filter(|e| e.thread == thread).map_or(Some(now), |e| e.unnamed);
                let claude_hc = !n.pids.is_empty() && n.kind == "claude";
                // Unresolved: watch the agent's own file, where a new session id would most likely appear.
                let stamp_pid = found.as_ref().and_then(|f| f.1).or(agent.as_ref().map(|a| a.pid));
                let stamp_dir = self.claude_sessions_dir(agent.as_ref());
                let entry = Entry {
                    pid: agent.as_ref().map(|a| a.pid),
                    path,
                    checked: now,
                    stamp: if claude_hc { Some(stamp_pid.and_then(|p| self.pid_file_stamp(p, &stamp_dir))) } else { None },
                    stamp_pid: if claude_hc { stamp_pid } else { None },
                    stamp_dir,
                    need_pids: n.pids.clone(),
                    unnamed: since.filter(|_| !named),
                    thread,
                };
                self.cache.insert(n.pane_id.clone(), entry);
            }
        }
        let mut out = HashMap::new();
        for n in needs {
            if let Some(p) = self.cache.get(&n.pane_id).and_then(|e| e.path.clone()) {
                out.insert(n.pane_id.clone(), p);
            }
        }
        out
    }

    /// The pid file changed since the entry was made (a stat, no process listing).
    fn pid_file_changed(&self, e: &Entry) -> bool {
        let Some(stamp) = e.stamp else { return false };
        let Some(pid) = e.stamp_pid.or(e.pid) else { return false };
        self.pid_file_stamp(pid, &e.stamp_dir) != stamp // no file: None both times, not a change
    }

    /// A Claude with its own `CLAUDE_CONFIG_DIR` and no log yet holds a bare session id, which
    /// `path` would look for under the default projects folder: check it like an unresolved entry.
    /// The session folder of a pi or omp agent (`line`: its process with the env) in `cwd`.
    fn pi_dir(&self, kind: &str, cwd: &str, line: &str) -> String {
        if kind != "omp" {
            return pi_session_dir(cwd, &self.pi_agent_dir);
        }
        // omp resolves both from its own cwd (path.resolve)
        let abs = |p: String| if is_abs_path(&p) { p } else { standardize_path(&format!("{cwd}/{p}")) };
        let sessions = env_value(line, "PI_CODING_AGENT_DIR")
            .map(|d| abs(d).trim_end_matches('/').to_string() + "/sessions")
            .unwrap_or_else(|| self.omp_sessions_dir.clone());
        let tmp = abs(omp_tmp(line));
        omp_session_dir(&real_path(cwd), &sessions, &real_path(&self.home), &real_path(&tmp))
    }

    fn waits_for_log(&self, e: &Entry) -> bool {
        e.stamp.is_some() && e.stamp_dir != self.claude_dir && e.path.as_deref().is_some_and(|p| !Path::new(p).exists())
    }

    fn pid_file_stamp(&self, pid: i32, dir: &str) -> Option<SystemTime> {
        mtime(&format!("{dir}/{pid}.json"))
    }

    /// Claude's pid files: `<CLAUDE_CONFIG_DIR>/sessions` from the agent's env, else `claude_dir`.
    fn claude_sessions_dir(&self, agent: Option<&Proc>) -> String {
        agent.and_then(|a| claude_home(&a.line)).map(|c| c + "/sessions").unwrap_or_else(|| self.claude_dir.clone())
    }

    /// The log path (or Claude session id) and, for hc Claude, the pid whose `<pid>.json` named it.
    fn find(
        &self,
        n: &Need,
        agent: &Proc,
        procs: &[Proc],
        claimed: &HashSet<String>,
        claimed_cwd: &HashMap<String, String>,
        others: &Others,
    ) -> (Option<String>, Option<i32>) {
        if !n.pids.is_empty() && n.kind == "claude" {
            // hc: Claude's own pid file names the session id
            let mut pids = vec![agent.pid];
            pids.extend(&n.pids);
            let dir = self.claude_sessions_dir(Some(agent));
            let Some((sid, pid)) = claude_session_source(&pids, procs, &dir) else { return (None, None) };
            let sid = match claude_home(&agent.line) {
                Some(home) => session_log::locate_claude(&sid, format!("{home}/projects"))
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or(sid),
                None => sid,
            };
            return if is_claimed(&sid, claimed) { (None, Some(pid)) } else { (Some(sid), Some(pid)) };
        }
        let tree = subtree(agent.pid, procs);
        let mut open = (self.open_files)(&tree);
        if n.kind == "codex" {
            // Codex also keeps its subagents' rollouts open: only the pane's own one counts.
            open.retain(|p| !(last_path_component(p).starts_with("rollout-") && codex_subagent_rollout(p)));
        }
        if n.kind == "agy" {
            // agy keeps no log open: its presence lock names the conversation
            return match agy_log_path(&open, &self.agy_dir) {
                Some(p) if !is_claimed(&p, claimed) => (Some(p), None),
                _ => (None, None),
            };
        }
        let grok = if n.kind == "grok" { Some(grok_home(&agent.line)) } else { None };
        if let Some(p) = log_path(&open, &n.kind, grok.as_deref(), &self.home) {
            if !is_claimed(&p, claimed) {
                return (Some(p), None);
            }
        }
        if let Some(grok) = grok {
            // Grok Build lists its running sessions with their pids
            let sessions = grok.clone() + "/sessions";
            let Ok(data) = std::fs::read(grok + "/active_sessions.json") else { return (None, None) };
            let Some(id) = grok_session(&data, &tree) else { return (None, None) };
            return match session_log::locate_grok(&id, &sessions) {
                Some(p) if !is_claimed(&p.to_string_lossy(), claimed) => (Some(p.to_string_lossy().into_owned()), None),
                _ => (None, None),
            };
        }
        if pi_like(&n.kind) {
            // pi keeps no file open, and omp may have none open yet: their cwd's session folder
            let dir = self.pi_dir(&n.kind, &n.cwd, &agent.line);
            let mut files: Vec<(String, Date, Vec<u8>)> = vec![];
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for f in rd.filter_map(|e| e.ok()).filter_map(|e| e.file_name().into_string().ok()) {
                    if !f.ends_with(".jsonl") {
                        continue;
                    }
                    let path = format!("{dir}/{f}");
                    let (Some(m), Some(head)) = (mtime(&path), read_prefix(&path, 1 << 16)) else { continue };
                    files.push((path, DateTime::<Utc>::from(m), head));
                }
            }
            let rivals: Vec<Date> = others.rivals.iter().map(|r| r.start).collect();
            return (pi_pick(&files, &n.cwd, agent.start, &rivals, |p| is_claimed(p, claimed)), None);
        }
        if n.kind != "codex" {
            return (None, None);
        }
        // A resumed log predates this process. A newer one in the same
        // folder could belong to another pane. Do not fall back to it.
        #[cfg(windows)]
        if agent.argv.iter().skip(1).take_while(|arg| *arg != "--").any(|arg| arg == "resume") {
            let path = windows::resumed_rollout(&self.codex_dir, &n.cwd, agent);
            return (path.filter(|p| !is_claimed_in_cwd(p, claimed, &n.cwd, claimed_cwd)), None);
        }
        // Every candidate's session_meta cwd is `n.cwd`: a claim by a pane elsewhere is a wrong report, not a rival.
        let exec = words(agent).iter().take(8).any(|w| *w == "exec" || *w == "e");
        let c: Vec<String> = codex_candidates(&self.codex_dir, &n.cwd, agent.start, Utc::now())
            .into_iter()
            .filter(|p| !is_claimed_in_cwd(p, claimed, &n.cwd, claimed_cwd) && (exec || !codex_exec_rollout(p)))
            .collect();
        (self.codex_pick(c, n.thread(), agent.start, others), None)
    }

    /// The rollout of a Codex among `c`, the ones in its folder since it started. "/clear" starts another in the same
    /// process, once the next message is sent; nothing in it names the process.
    /// 1. The one its title names.
    /// 2. Without those another Codex's title names, or that started after a later one did: the only one; or the newest,
    ///    when no other Codex in the folder can have written it.
    ///
    /// None when it cannot tell: an old chat, or an empty one, is better than another agent's.
    fn codex_pick(&self, c: Vec<String>, thread: Option<String>, start: Date, others: &Others) -> Option<String> {
        let Others { rivals, had, strangers } = *others;
        let newest = |c: Vec<String>| c.into_iter().max_by_key(|p| (codex_meta(p).map(|m| m.1), p.clone()));
        // Asked once, and only when it matters (it lists open files).
        let mut other = None;
        let mut strangers = || *other.get_or_insert_with(strangers);
        if let Some(t) = thread.as_ref().filter(|t| !rivals.iter().any(|r| r.thread.as_ref() == Some(t))) {
            let named: Vec<String> = c.iter().filter(|p| self.codex_named(p, t)).cloned().collect();
            if named.len() == 1 || (!named.is_empty() && rivals.is_empty() && !strangers()) {
                return newest(named);
            }
        }
        let theirs = |p: &String| rivals.iter().filter_map(|r| r.thread.as_ref()).any(|t| Some(t) != thread.as_ref() && self.codex_named(p, t));
        let starts: Vec<Date> = rivals.iter().map(|r| r.start).collect();
        let mine = codex_before_rivals(c.iter().filter(|p| !theirs(p)).cloned().collect(), start, &starts);
        let first = rivals.iter().all(|r| r.start > start);
        // One it had from its title, after a later one started, is not given up for an older one.
        let kept = had.filter(|h| c.iter().any(|p| p == h) && !theirs(&h.to_string())).map(String::from);
        let pick = match mine.len() {
            0 => None,
            1 if had.is_none_or(|h| h == mine[0]) => newest(mine),
            _ if first && !strangers() => newest(mine),
            _ => None,
        };
        newest(pick.into_iter().chain(kept).collect())
    }

    /// Whether the rollout is of the thread a title names: its name in Codex's own index, or its first message (Codex
    /// renames a thread a moment later). A long name ends in "..." in the title.
    pub fn codex_named(&self, rollout: &str, thread: &str) -> bool {
        let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let want = flat(thread);
        let is = |name: &str| match want.strip_suffix("...").or(want.strip_suffix('…')) {
            Some(head) => flat(name).starts_with(head.trim_end()),
            None => flat(name) == want,
        };
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(String::from);
        let lines = |d: Vec<u8>| -> Vec<Value> { d.split(|b| *b == b'\n').filter_map(|l| serde_json::from_slice(l).ok()).collect() };
        // rollout-2026-12-31T07-29-07-<id>.jsonl
        let id: String = last_path_component(rollout).trim_end_matches(".jsonl").chars().skip(28).collect();
        let index = Path::new(&self.codex_dir).with_file_name("session_index.jsonl");
        let names = read_tail(&index, 1 << 20).map(lines).unwrap_or_default();
        if names.iter().any(|v| text(v, "id").as_deref() == Some(&id) && text(v, "thread_name").is_some_and(|n| is(&n))) {
            return true;
        }
        lines(read_prefix(rollout, 1 << 20).unwrap_or_default())
            .iter()
            .filter(|v| text(v, "type").as_deref() == Some("response_item"))
            .filter_map(|v| v.get("payload"))
            .filter(|p| text(p, "type").as_deref() == Some("message"))
            .take_while(|p| text(p, "role").as_deref() != Some("assistant"))
            .filter(|p| text(p, "role").as_deref() == Some("user"))
            .filter_map(|p| p.get("content").and_then(Value::as_array))
            .any(|c| c.iter().any(|c| text(c, "text").is_some_and(|t| is(&t))))
    }

    /// A Codex terminal that is none of `needs` (outside Herdr, or one with a log already) may run in `n`'s folder:
    /// its open files name its folder; one that does not say counts.
    fn codex_strangers(&self, n: &Need, needs: &[Need], procs: &[Proc], agent_of: &dyn Fn(&Need) -> Option<Proc>) -> bool {
        let mut known: HashSet<i32> = needs.iter().filter(|n| n.kind == "codex").filter_map(agent_of).flat_map(|a| subtree(a.pid, procs)).collect();
        // And what they run under (`node …/codex`).
        while let Some(up) = procs.iter().find(|p| known.contains(&p.pid) && p.ppid > 1 && !known.contains(&p.ppid)) {
            known.insert(up.ppid);
        }
        let cwd = standardize_path(&n.cwd);
        procs.iter().filter(|p| !known.contains(&p.pid) && runs(p, "codex") && !codex_serves(p)).any(|p| {
            // `node …/codex` waits on the real one below it, in the same folder: one look is enough.
            let open = (self.open_files)(&[p.pid]);
            open.is_empty() || open.iter().any(|f| standardize_path(f) == cwd)
        })
    }
}

/// The thread a Codex title names: "⠴ Count to sixty in words | folder". Only the folder: none (no message yet).
pub fn codex_thread(title: &str) -> Option<String> {
    let t = title.trim().trim_start_matches(|c: char| ('\u{2800}'..='\u{28ff}').contains(&c));
    let (thread, _) = t.rsplit_once(" | ")?;
    Some(thread.trim().to_string()).filter(|t| !t.is_empty())
}

fn words(p: &Proc) -> Vec<&str> {
    if p.argv.is_empty() { p.line.split(' ').filter(|w| !w.is_empty()).collect() } else { p.argv.iter().map(String::as_str).collect() }
}

/// A Codex process that is no terminal of a person: its server, or a run without one.
fn codex_serves(p: &Proc) -> bool {
    let w = words(p);
    let sub = w.iter().take(2).position(|w| last_path_component(w).starts_with("codex")).and_then(|i| w.get(i + 1));
    sub.is_some_and(|s| ["app-server", "exec", "e", "mcp-server", "mcp"].contains(s))
}

/// `codex exec` writes its rollout beside the terminals' ones (`originator` "codex_exec", `source` "exec").
fn codex_exec_rollout(path: &str) -> bool {
    let Some(data) = read_prefix(path, 1 << 20) else { return false };
    let Ok(v) = serde_json::from_slice::<Value>(data.split(|b| *b == b'\n').next().unwrap_or(&[])) else { return false };
    let is = |k: &str, f: &dyn Fn(&str) -> bool| v["payload"][k].as_str().is_some_and(f);
    is("originator", &|o| o.contains("exec")) || is("source", &|s| s == "exec")
}

/// The last `n` bytes of a file.
fn read_tail(path: &Path, n: u64) -> Option<Vec<u8>> {
    use std::io::{Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let size = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(size.saturating_sub(n))).ok()?;
    let mut out = vec![];
    f.read_to_end(&mut out).ok()?;
    Some(out)
}

// MARK: - Teammate verdicts

enum LineVerdict {
    Skip,
    Decided(bool),
    Undecided,
}

/// Whether a Claude log is a teammate's: its first message line (`user` or `assistant`) carries `teamName` and
/// `agentName`. None while no message line decides, such as a first line not yet whole.
pub fn teammate_verdict(data: &[u8]) -> Option<bool> {
    for line in data.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        match line_verdict(line) {
            LineVerdict::Skip => continue,
            LineVerdict::Decided(m) => return Some(m),
            LineVerdict::Undecided => return None,
        }
    }
    None
}

/// `teammate_verdict` of the log at `path`, read line by line: at most 64 KB of each line and `cap` bytes in all.
/// The second value: the read stopped at `cap`.
pub fn teammate_verdict_path(path: &str, cap: usize) -> (Option<bool>, bool) {
    let Ok(mut f) = std::fs::File::open(path) else { return (None, false) };
    let keep = 64 << 10;
    let mut line: Vec<u8> = vec![];
    let mut cut = false;
    let mut read = 0usize;
    let mut buf = vec![0u8; 64 << 10];
    while read < cap {
        let want = (64 << 10).min(cap - read);
        let n = match f.read(&mut buf[..want]) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        read += n;
        let mut rest = &buf[..n];
        while let Some(nl) = rest.iter().position(|b| *b == b'\n') {
            if !cut {
                let room = keep - line.len();
                line.extend_from_slice(&rest[..nl.min(room)]);
            }
            match line_verdict(&line) {
                LineVerdict::Skip => {}
                LineVerdict::Decided(m) => return (Some(m), false),
                LineVerdict::Undecided => return (None, false),
            }
            line.clear();
            cut = false;
            rest = &rest[nl + 1..];
        }
        if !cut {
            let room = keep - line.len();
            line.extend_from_slice(&rest[..rest.len().min(room)]);
            cut = line.len() >= keep;
        }
    }
    (if line.is_empty() { None } else { teammate_verdict(&line) }, read >= cap)
}

/// One log line. A line cut off (by the 64 KB limit, or not yet whole) is judged by its keys: one that begins with a
/// `type` other than `user` or `assistant` is skipped; else the keys before `"message":` decide.
fn line_verdict(line: &[u8]) -> LineVerdict {
    if let Ok(Value::Object(o)) = serde_json::from_slice::<Value>(line) {
        let Some(t) = o.get("type").and_then(|v| v.as_str()) else { return LineVerdict::Skip };
        if t != "user" && t != "assistant" {
            return LineVerdict::Skip;
        }
        let named = |k: &str| o.get(k).and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false);
        return LineVerdict::Decided(named("teamName") && named("agentName"));
    }
    let s = String::from_utf8_lossy(line);
    if s.starts_with(r#"{"type":""#) && !s.starts_with(r#"{"type":"user""#) && !s.starts_with(r#"{"type":"assistant""#) {
        return LineVerdict::Skip;
    }
    let keys = match s.find(r#""message":"#) {
        Some(i) => &s[..i],
        None => &s[..],
    };
    if !keys.contains(r#""type":"user""#) && !keys.contains(r#""type":"assistant""#) {
        return LineVerdict::Undecided;
    }
    // `"<k>":"` followed by a character that is not `"`.
    let named = |k: &str| {
        let pat = format!("\"{k}\":\"");
        keys.match_indices(&pat).any(|(i, _)| keys[i + pat.len()..].chars().next().is_some_and(|c| c != '"'))
    };
    if !keys.contains(r#""teamName":"#) {
        return LineVerdict::Decided(false);
    }
    if named("teamName") && named("agentName") {
        LineVerdict::Decided(true)
    } else {
        LineVerdict::Undecided
    }
}

// MARK: - Pure parts

const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// `EEE MMM d HH:mm:ss yyyy` (`ps` `lstart` in the C locale), five words. The weekday is checked to be one, not
/// against the date (as `DateFormatter` does not).
fn parse_lstart(words: &[&str]) -> Option<NaiveDateTime> {
    if words.len() != 5 || !WEEKDAYS.contains(&words[0].to_ascii_lowercase().as_str()) {
        return None;
    }
    let month = MONTHS.iter().position(|m| *m == words[1].to_ascii_lowercase())? as u32 + 1;
    let day: u32 = words[2].parse().ok()?;
    let year: i32 = words[4].parse().ok()?;
    let t: Vec<&str> = words[3].split(':').collect();
    if t.len() != 3 || t.iter().any(|x| x.is_empty() || x.len() > 2 || !x.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let (h, m, s) = (t[0].parse().ok()?, t[1].parse().ok()?, t[2].parse().ok()?);
    NaiveDate::from_ymd_opt(year, month, day)?.and_hms_opt(h, m, s)
}

/// A pid file's `procStart`: `ps lstart` text on macOS; on Linux Claude Code writes `/proc/<pid>/stat` starttime
/// (clock ticks after boot) instead, and on Windows the creation time as a FILETIME (100 ns after 1601-01-01 UTC).
/// The two numbers are told apart by size: a FILETIME after 1632 is at least 10^16; ticks after boot reach that only
/// after some 3 million years at 100 Hz.
fn proc_start(ps: &str) -> Option<Date> {
    if !ps.is_empty() && ps.bytes().all(|b| b.is_ascii_digit()) {
        let n: u64 = ps.parse().ok()?;
        if n >= 10_000_000_000_000_000 {
            const UNIX_EPOCH_S: i64 = 11_644_473_600; // 1601-01-01 to 1970-01-01
            return DateTime::<Utc>::from_timestamp((n / 10_000_000) as i64 - UNIX_EPOCH_S, (n % 10_000_000) as u32 * 100);
        }
        return linux::ticks_to_date(n);
    }
    let words: Vec<&str> = ps.split(' ').filter(|w| !w.is_empty()).collect();
    parse_lstart(&words).and_then(|n| local_to_utc(&Utc, &n))
}

fn local_to_utc<Tz: TimeZone>(tz: &Tz, n: &NaiveDateTime) -> Option<Date> {
    tz.from_local_datetime(n).earliest().map(|d| d.with_timezone(&Utc))
}

/// `ps -E -ww -o pid=,ppid=,lstart=,command=` lines, `lstart` in this machine's time zone.
pub fn parse_ps(text: &str) -> Vec<Proc> {
    parse_ps_in(text, &Local)
}

/// `parse_ps` with `lstart` in `tz` (another machine's run with `TZ=UTC0`).
pub fn parse_ps_in<Tz: TimeZone>(text: &str, tz: &Tz) -> Vec<Proc> {
    let mut out = vec![];
    for raw in text.split('\n').filter(|l| !l.is_empty()) {
        // Split on spaces, empties omitted, at most 7 splits: the eighth piece is the rest of the line.
        let mut w: Vec<&str> = vec![];
        let mut rest = raw;
        while w.len() < 7 {
            rest = rest.trim_start_matches(' ');
            if rest.is_empty() {
                break;
            }
            match rest.find(' ') {
                Some(i) => {
                    w.push(&rest[..i]);
                    rest = &rest[i..];
                }
                None => {
                    w.push(rest);
                    rest = "";
                }
            }
        }
        let rest = rest.trim_start_matches(' ');
        if w.len() != 7 || rest.is_empty() {
            continue;
        }
        let (Ok(pid), Ok(ppid)) = (w[0].parse::<i32>(), w[1].parse::<i32>()) else { continue };
        let Some(start) = parse_lstart(&w[2..7]).and_then(|n| local_to_utc(tz, &n)) else { continue };
        out.push(Proc { pid, ppid, start, line: rest.to_string(), argv: vec![] });
    }
    out
}

/// `lsof -Fn` output: the file name lines (`n/...`), as absolute paths.
pub fn parse_lsof(text: &str) -> Vec<String> {
    text.split('\n').filter(|l| l.starts_with("n/")).map(|l| l[1..].to_string()).collect()
}

/// Interpreters an agent's script runs under (`node …/codex`), with their versioned names (`node22`, `python3.12`).
fn is_interpreter(w: &str) -> bool {
    ["node", "bun", "deno", "python"].iter().any(|i| {
        w.strip_prefix(i).is_some_and(|v| v.is_empty() || (v.starts_with(|c: char| c.is_ascii_digit()) && v.chars().all(|c| c.is_ascii_digit() || c == '.')))
    })
}

/// The program a command line runs: its first word's name or, under an interpreter, the second word's name
/// (`node /opt/x/bin/codex` runs `codex`). Interpreter flags are not skipped: `node --inspect …/codex` gives
/// `--inspect` (fail closed). A program that only names another (`script claude`) runs itself.
pub(crate) fn program<'a>(words: &[&'a str]) -> Option<Cow<'a, str>> {
    let first = program_name(words.first()?);
    if is_interpreter(&first) {
        words.get(1).map(|w| program_name(w))
    } else {
        Some(first)
    }
}

/// A program word's name, the one name rule for agents and shells: its last path component. On Windows
/// ([`windows_names`]) `\` separates too, `.exe` is dropped and case is ignored (`C:\x\CLAUDE.EXE` is `claude`).
pub(crate) fn program_name(w: &str) -> Cow<'_, str> {
    let name = last_path_component(w);
    if !windows_names() {
        return Cow::Borrowed(name);
    }
    let t = name.trim_end_matches('\\');
    let name = t.rsplit('\\').next().unwrap_or(t);
    let name = match name.len().checked_sub(4) {
        Some(i) if name.is_char_boundary(i) && name[i..].eq_ignore_ascii_case(".exe") => &name[..i],
        _ => name,
    };
    if name.bytes().any(|b| b.is_ascii_uppercase()) {
        Cow::Owned(name.to_ascii_lowercase())
    } else {
        Cow::Borrowed(name)
    }
}

/// Program names follow Windows rules ([`program_name`]): on Windows, and in tests that turn them on with
/// [`test_windows::run`] so other systems run the Windows cases too.
fn windows_names() -> bool {
    cfg!(windows) || test_windows::on()
}

#[cfg(not(test))]
mod test_windows {
    pub fn on() -> bool {
        false
    }
}

#[cfg(test)]
pub(crate) mod test_windows {
    use std::cell::Cell;

    thread_local! {
        static ON: Cell<bool> = const { Cell::new(false) };
    }

    pub fn on() -> bool {
        ON.with(Cell::get)
    }

    /// Runs `f` with Windows program names on this thread.
    pub fn run<R>(f: impl FnOnce() -> R) -> R {
        struct Reset(bool);
        impl Drop for Reset {
            fn drop(&mut self) {
                ON.with(|on| on.set(self.0));
            }
        }
        let _reset = Reset(ON.with(|on| on.replace(true)));
        f()
    }
}

/// Executable names per agent kind, matched against the program a command line runs ([`program`]).
fn executables(kind: &str) -> Vec<&str> {
    match kind {
        "claude" => vec!["claude"],
        "codex" => vec!["codex"],
        "cursor" => vec!["cursor-agent", "cursor"],
        "pi" => vec!["pi"],
        k => vec![k],
    }
}

fn runs(p: &Proc, kind: &str) -> bool {
    let names = executables(kind);
    let words: Vec<&str> = if p.argv.is_empty() {
        p.line.split(' ').filter(|w| !w.is_empty()).take(2).collect()
    } else {
        p.argv.iter().map(String::as_str).filter(|w| !w.is_empty()).take(2).collect()
    };
    program(&words).is_some_and(|w| names.contains(&w.as_ref()))
}

/// The agent process nearest to `root` below it (depth >= 1) that runs `kind`. At a tie in depth: `None` when
/// `tie_newest` is false (key gate fails closed), or the newest by start time when true (feed resolution).
pub fn agent_in_tree(root: i32, kind: &str, procs: &[Proc], tie_newest: bool) -> Option<Proc> {
    let mut children: HashMap<i32, Vec<&Proc>> = HashMap::new();
    for p in procs {
        children.entry(p.ppid).or_default().push(p);
    }
    let mut seen: HashSet<i32> = HashSet::from([root]);
    let mut frontier: Vec<i32> = vec![root];
    while !frontier.is_empty() {
        let mut next: Vec<i32> = vec![];
        let mut matches: Vec<&Proc> = vec![];
        for parent in frontier {
            if let Some(kids) = children.get(&parent) {
                for &k in kids {
                    if !seen.insert(k.pid) {
                        continue;
                    }
                    if runs(k, kind) {
                        matches.push(k);
                    }
                    next.push(k.pid);
                }
            }
        }
        if !matches.is_empty() {
            if matches.len() == 1 {
                return Some(matches[0].clone());
            }
            return if tie_newest {
                max_by_first(matches, |a, b| a.start < b.start).cloned()
            } else {
                None
            };
        }
        frontier = next;
    }
    None
}

/// The agent process from the pids a host gives (foreground first, then the terminal's own process): herdr's hc
/// panes, or any host that knows its panes' pids. No host env is read. A pid that runs the agent itself wins; else the nearest process in their trees that does (newest on a tie in depth).
pub fn hc_agent_process(pids: &[i32], kind: &str, procs: &[Proc]) -> Option<Proc> {
    let mut by_pid: HashMap<i32, &Proc> = HashMap::new();
    for p in procs {
        by_pid.entry(p.pid).or_insert(p);
    }
    for pid in pids {
        if let Some(p) = by_pid.get(pid) {
            if runs(p, kind) {
                return Some((*p).clone());
            }
        }
    }
    pids.iter().find_map(|&pid| agent_in_tree(pid, kind, procs, true))
}

/// Claude Code writes `<claude dir>/<pid>.json` with `pid`, `sessionId` and `procStart` (UTC, `ps lstart` format).
/// Exactly one session id among the given pids and their trees, or None.
pub fn claude_session(pids: &[i32], procs: &[Proc], dir: &str) -> Option<String> {
    claude_session_source(pids, procs, dir).map(|s| s.0)
}

/// `claude_session` plus the pid whose file named it (the first one in search order).
pub fn claude_session_source(pids: &[i32], procs: &[Proc], dir: &str) -> Option<(String, i32)> {
    claude_session_source_with(pids, procs, |pid| std::fs::read(format!("{dir}/{pid}.json")).ok())
}

/// The pids whose `<pid>.json` may name the session: the given ones, then their process trees.
pub fn claude_search_order(pids: &[i32], procs: &[Proc]) -> Vec<i32> {
    let mut order: Vec<i32> = vec![];
    let all = pids.iter().copied().chain(pids.iter().flat_map(|p| subtree(*p, procs)));
    for p in all {
        if !order.contains(&p) {
            order.push(p);
        }
    }
    order
}

/// NSNumber's `int32Value` of a JSON value (a bool counts as 0 / 1).
fn json_i32(v: &Value) -> Option<i32> {
    match v {
        Value::Number(n) => n.as_i64().map(|i| i as i32).or_else(|| n.as_f64().map(|f| f as i32)),
        Value::Bool(b) => Some(*b as i32),
        _ => None,
    }
}

/// `read`: the contents of `<pid>.json` (here, or fetched from another machine).
pub fn claude_session_source_with(
    pids: &[i32],
    procs: &[Proc],
    read: impl Fn(i32) -> Option<Vec<u8>>,
) -> Option<(String, i32)> {
    let mut by_pid: HashMap<i32, &Proc> = HashMap::new();
    for p in procs {
        by_pid.entry(p.pid).or_insert(p);
    }
    let mut found: HashSet<String> = HashSet::new();
    let mut source: Option<i32> = None;
    for pid in claude_search_order(pids, procs) {
        let Some(proc_) = by_pid.get(&pid) else { continue };
        let Some(data) = read(pid) else { continue };
        if data.len() >= 1 << 20 {
            continue;
        }
        let Ok(Value::Object(o)) = serde_json::from_slice::<Value>(&data) else { continue };
        if o.get("pid").and_then(json_i32) != Some(pid) {
            continue;
        }
        let Some(sid) = o.get("sessionId").and_then(|v| v.as_str()) else { continue };
        if sid.is_empty() || sid.contains('/') {
            continue;
        }
        let Some(ps) = o.get("procStart").and_then(|v| v.as_str()) else { continue };
        let Some(ps) = proc_start(ps) else { continue };
        if (ps - proc_.start).num_milliseconds().abs() > 2000 {
            continue;
        }
        found.insert(sid.to_string());
        if source.is_none() {
            source = Some(pid);
        }
    }
    if found.len() != 1 {
        return None;
    }
    Some((found.into_iter().next()?, source?))
}

/// `pid` and its descendants, breadth first.
pub fn subtree(pid: i32, procs: &[Proc]) -> Vec<i32> {
    let mut out = vec![pid];
    let mut i = 0;
    while i < out.len() {
        let p = out[i];
        let kids: Vec<i32> = procs.iter().filter(|q| q.ppid == p && !out.contains(&q.pid)).map(|q| q.pid).collect();
        out.extend(kids);
        i += 1;
    }
    out
}

/// The one agent log among open files, or None when there is none or more than one. Grok Build keeps its session's
/// `events.jsonl` open: the log is `updates.jsonl` in the same folder. omp keeps its session's log open, and its
/// advisor's and subagents' in the folder named after it: only the first counts. `grok_home`: the agent's `GROK_HOME`
/// (default `~/.grok`). `home`: the home folder of the machine the files are on.
// TODO(windows): the prefixes are unix paths under `home`; open files are not listed on Windows (empty), so nothing
// matches there and the resolver falls back to the pid-file / cwd routes.
pub fn log_path(open_files: &[String], kind: &str, grok_home: Option<&str>, home: &str) -> Option<String> {
    if kind == "grok" {
        let sessions = grok_home.map(String::from).unwrap_or_else(|| home.to_string() + "/.grok") + "/sessions/";
        let dirs: HashSet<String> = open_files
            .iter()
            .filter_map(|p| {
                if !p.starts_with(&sessions) || p.contains("/../") {
                    return None;
                }
                let rest: Vec<&str> = p[sessions.len()..].split('/').filter(|s| !s.is_empty()).collect();
                if rest.len() != 3 || (rest[2] != "events.jsonl" && rest[2] != "updates.jsonl") {
                    return None;
                }
                Some(format!("{sessions}{}/{}", rest[0], rest[1]))
            })
            .collect();
        return if dirs.len() == 1 { dirs.into_iter().next().map(|d| d + "/updates.jsonl") } else { None };
    }
    let hits: HashSet<&String> = open_files
        .iter()
        .filter(|p| {
            if !p.ends_with(".jsonl") || p.contains("/../") {
                return false;
            }
            match kind {
                "codex" => p.starts_with(&(home.to_string() + "/.codex/sessions/")) && last_path_component(p).starts_with("rollout-"),
                "cursor" => p.starts_with(&(home.to_string() + "/.cursor/projects/")) && p.contains("/agent-transcripts/"),
                "pi" => p.starts_with(&(home.to_string() + "/.pi/")),
                "omp" => p
                    .strip_prefix(&(home.to_string() + "/.omp/"))
                    .and_then(|r| r.split_once("sessions/"))
                    .is_some_and(|(_, r)| r.split('/').count() == 2),
                _ => p.starts_with(&(home.to_string() + "/.claude/projects/")),
            }
        })
        .collect();
    if hits.len() == 1 {
        hits.into_iter().next().cloned()
    } else {
        None
    }
}

/// Foundation's `UUID(uuidString:)` shape: 8-4-4-4-12 hex digits.
fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { *c == b'-' } else { c.is_ascii_hexdigit() })
}

/// agy holds `<dataDir>/presence/<conversation id>.lock` open while a conversation is active. Exactly one such lock,
/// and its `brain/<id>/.system_generated/logs/transcript_full.jsonl` exists: that path.
pub fn agy_log_path(open_files: &[String], data_dir: &str) -> Option<String> {
    let dir = format!("{data_dir}/presence/");
    let ids: HashSet<String> = open_files
        .iter()
        .filter_map(|p| {
            let id = p.strip_prefix(&dir)?.strip_suffix(".lock")?;
            if is_uuid(id) {
                Some(id.to_lowercase())
            } else {
                None
            }
        })
        .collect();
    if ids.len() != 1 {
        return None;
    }
    let id = ids.into_iter().next()?;
    let path = format!("{data_dir}/brain/{id}/.system_generated/logs/transcript_full.jsonl");
    if Path::new(&path).exists() {
        Some(path)
    } else {
        None
    }
}

/// A path counts as claimed when it, or its session id (the file name ends in `<id>.jsonl`; Grok Build's
/// `<id>/updates.jsonl`), is in `claimed`.
pub fn is_claimed(path: &str, claimed: &HashSet<String>) -> bool {
    if claimed.contains(path) {
        return true;
    }
    claimed.iter().any(|c| claims(path, c))
}

fn claims(path: &str, c: &str) -> bool {
    if path == c {
        return true;
    }
    let name = last_path_component(path);
    let folder =
        if name == "updates.jsonl" { Some(last_path_component(&deleting_last_path_component(path)).to_string()) } else { None };
    !c.is_empty()
        && !c.contains('/')
        && (name == format!("{c}.jsonl") || name.ends_with(&format!("-{c}.jsonl")) || folder.as_deref() == Some(c))
}

/// `is_claimed`, ignoring claims whose pane is known to sit in another cwd than `cwd` (the log's own cwd).
pub fn is_claimed_in_cwd(path: &str, claimed: &HashSet<String>, cwd: &str, claimed_cwd: &HashMap<String, String>) -> bool {
    let want = standardize_path(cwd);
    claimed.iter().any(|c| {
        if !claims(path, c) {
            return false;
        }
        match claimed_cwd.get(c) {
            None => true,
            Some(other) => standardize_path(other) == want,
        }
    })
}

/// Claude Code's config folder for an agent process: `CLAUDE_CONFIG_DIR` from its env, if set.
pub fn claude_home(proc_line: &str) -> Option<String> {
    static RE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\sCLAUDE_CONFIG_DIR=(\S+)\s").expect("claude home pattern"));
    RE.captures(&format!(" {proc_line} ")).map(|m| m[1].trim_end_matches('/').to_string())
}

/// The value of `key` in an agent process's env (`ps -E`), if set and not empty. `ps` joins the env with spaces, so a
/// value runs to the next ` NAME=` (a path with spaces stays whole).
fn env_value(proc_line: &str, key: &str) -> Option<String> {
    static NEXT: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r" [A-Za-z_][A-Za-z0-9_]*=").expect("env name pattern"));
    let s = format!(" {proc_line} ");
    let at = s.find(&format!(" {key}="))? + key.len() + 2;
    let rest = &s[at..];
    let end = NEXT.find(rest).map(|m| m.start()).unwrap_or(rest.len());
    Some(rest[..end].trim_end().to_string()).filter(|v| !v.is_empty())
}

/// Grok Build's home for an agent process: `GROK_HOME` from its env, else `~/.grok`.
pub fn grok_home(proc_line: &str) -> String {
    static RE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\sGROK_HOME=(\S+)\s").expect("grok home pattern"));
    if let Some(m) = RE.captures(&format!(" {proc_line} ")) {
        return m[1].to_string();
    }
    home_dir() + "/.grok"
}

/// A JSON number that is a whole `Int` (`as? Int` on a JSONSerialization number).
fn json_int(v: &Value) -> Option<i64> {
    let n = v.as_number()?;
    n.as_i64().or_else(|| n.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 9.2e18).map(|f| f as i64))
}

/// The session of the one `active_sessions.json` entry whose pid is one of `pids`; None for none or several.
pub fn grok_session(active: &[u8], pids: &[i32]) -> Option<String> {
    let Ok(Value::Array(list)) = serde_json::from_slice::<Value>(active) else { return None };
    if !list.iter().all(|e| e.is_object()) {
        return None;
    }
    let want: HashSet<i64> = pids.iter().map(|p| *p as i64).collect();
    let ids: HashSet<String> = list
        .iter()
        .filter_map(|e| {
            let pid = json_int(e.get("pid")?)?;
            let id = e.get("session_id")?.as_str()?;
            if want.contains(&pid) && !id.is_empty() {
                Some(id.to_string())
            } else {
                None
            }
        })
        .collect();
    if ids.len() == 1 {
        ids.into_iter().next()
    } else {
        None
    }
}

/// ISO 8601 with or without fractional seconds (Swift tries both formatters).
pub(crate) fn parse_iso(s: &str) -> Option<Date> {
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&Utc))
}

fn local_naive(d: Date) -> NaiveDateTime {
    d.with_timezone(&Local).naive_local()
}

fn day_folder(dir: &str, d: NaiveDate) -> String {
    use chrono::Datelike;
    format!("{dir}/{:04}/{:02}/{:02}", d.year(), d.month(), d.day())
}

/// Codex rollouts (`YYYY/MM/DD/rollout-<local time>-<id>.jsonl`) that started at or after `after` (2 s slack) and
/// whose `session_meta` cwd is `cwd`. Looks at the day folders (local time) from `after` on, at most 8.
pub fn codex_candidates(dir: &str, cwd: &str, after: Date, now: Date) -> Vec<String> {
    codex_candidates_matching(dir, cwd, after, now, |_| true)
}

// Filter by file metadata before reading up to 1 MB from each rollout.
fn codex_candidates_matching(dir: &str, cwd: &str, after: Date, now: Date, include: impl Fn(&str) -> bool) -> Vec<String> {
    let lower = after - Duration::seconds(2);
    let want = standardize_path(cwd);
    let now_local = local_naive(now);
    let mut out = vec![];
    let mut day = local_naive(lower).date();
    let mut guard_days = 0;
    while day.and_hms_opt(0, 0, 0).is_some_and(|m| m <= now_local) && guard_days < 8 {
        let folder = day_folder(dir, day);
        if let Ok(rd) = std::fs::read_dir(&folder) {
            for f in rd.filter_map(|e| e.ok()).filter_map(|e| e.file_name().into_string().ok()) {
                if !f.starts_with("rollout-") || !f.ends_with(".jsonl") {
                    continue;
                }
                let stamp: String = f.chars().skip(8).take(19).collect();
                let Some(t) = NaiveDateTime::parse_from_str(&stamp, "%Y-%m-%dT%H-%M-%S").ok().and_then(|n| local_to_utc(&Local, &n))
                else {
                    continue;
                };
                if t < lower {
                    continue;
                }
                let path = format!("{folder}/{f}");
                if !include(&path) { continue; }
                let Some((c, start)) = codex_meta(&path) else { continue };
                if standardize_path(&c) == want && start >= lower {
                    out.push(path);
                }
            }
        }
        let Some(next) = day.succ_opt() else { break };
        day = next;
        guard_days += 1;
    }
    out.sort();
    out
}

/// The rollouts among `paths` that are not a later rival's: `rivals` are the start times of the other Codex in this
/// cwd; a rollout that started at or after a later one's start is that one's. A rival started in the same second
/// (`lstart` has whole seconds) counts as later for both, so neither takes the other's.
pub fn codex_before_rivals(paths: Vec<String>, after: Date, rivals: &[Date]) -> Vec<String> {
    let later: Vec<Date> = rivals.iter().copied().filter(|r| *r >= after).collect();
    if later.is_empty() {
        return paths;
    }
    paths
        .into_iter()
        .filter(|p| codex_meta(p).is_some_and(|(_, t)| !later.iter().any(|r| t >= *r)))
        .collect()
}

/// cwd and start time from a rollout's first line (`session_meta`). Reads at most 1 MB.
pub fn codex_meta(path: &str) -> Option<(String, Date)> {
    codex_meta_data(&read_prefix(path, 1 << 20)?)
}

/// cwd and start time from a rollout's first line.
pub fn codex_meta_data(data: &[u8]) -> Option<(String, Date)> {
    if data.is_empty() {
        return None;
    }
    let nl = data.iter().position(|b| *b == b'\n').unwrap_or(data.len());
    let Ok(Value::Object(o)) = serde_json::from_slice::<Value>(&data[..nl]) else { return None };
    if o.get("type")?.as_str()? != "session_meta" {
        return None;
    }
    let p = o.get("payload")?.as_object()?;
    if is_subagent_source(p) {
        return None;
    }
    let cwd = p.get("cwd")?.as_str()?;
    let ts = p.get("timestamp").and_then(|v| v.as_str()).or_else(|| o.get("timestamp").and_then(|v| v.as_str()))?;
    Some((cwd.to_string(), parse_iso(ts)?))
}

/// A subagent's rollout (the approvals reviewer "guardian", `spawn_agent` helpers): `source` is `{"subagent": ...}`.
fn is_subagent_source(payload: &serde_json::Map<String, Value>) -> bool {
    payload.get("source").and_then(|s| s.as_object()).is_some_and(|s| s.contains_key("subagent"))
}

/// Whether the rollout at `path` belongs to a subagent of the Codex that keeps it open, not to the pane.
fn codex_subagent_rollout(path: &str) -> bool {
    let Some(data) = read_prefix(path, 1 << 20) else { return false };
    let nl = data.iter().position(|b| *b == b'\n').unwrap_or(data.len());
    let Ok(Value::Object(o)) = serde_json::from_slice::<Value>(&data[..nl]) else { return false };
    o.get("payload").and_then(|p| p.as_object()).is_some_and(is_subagent_source)
}

/// The day folders (`<dir>/YYYY/MM/DD`, local time) a rollout started at or after `after` can be in, up to `now`
/// (at most 8). `slack_days`: days added before `after` and after `now`.
pub fn codex_day_folders(dir: &str, after: Date, now: Date, slack_days: i64) -> Vec<String> {
    let mut day = local_naive(after - Duration::seconds(2)).date() - Duration::days(slack_days);
    let last = local_naive(now) + Duration::days(slack_days);
    let mut out = vec![];
    while day.and_hms_opt(0, 0, 0).is_some_and(|m| m <= last) && (out.len() as i64) < 8 + 2 * slack_days {
        out.push(day_folder(dir, day));
        let Some(next) = day.succ_opt() else { break };
        day = next;
    }
    out
}

/// The rollouts among `(path, first line)` whose `session_meta` cwd is `cwd` and that started at or after `after`
/// (2 s slack), sorted.
pub fn codex_matches(first_lines: &[(String, Vec<u8>)], cwd: &str, after: Date) -> Vec<String> {
    let want = standardize_path(cwd);
    let lower = after - Duration::seconds(2);
    let mut out: Vec<String> = first_lines
        .iter()
        .filter_map(|(path, line)| {
            let (c, start) = codex_meta_data(line)?;
            if standardize_path(&c) == want && start >= lower {
                Some(path.clone())
            } else {
                None
            }
        })
        .collect();
    out.sort();
    out
}

/// pi's session folder for a cwd (pi session-manager.js getDefaultSessionDirPath).
pub fn pi_session_dir(cwd: &str, agent_dir: &str) -> String {
    let c = cwd.strip_prefix('/').or_else(|| cwd.strip_prefix('\\')).unwrap_or(cwd);
    let mapped: String = c.chars().map(|ch| if "/\\:".contains(ch) { '-' } else { ch }).collect();
    format!("{agent_dir}/sessions/--{mapped}--")
}

/// omp's temp root from its own env, as Bun's (Node's) os.tmpdir(): TMPDIR, TMP, TEMP, else /tmp; on Windows TEMP,
/// TMP, else `%SystemRoot%\temp`. A trailing separator is dropped.
fn omp_tmp(line: &str) -> String {
    let get = |k: &str| env_value(line, k);
    let t = if cfg!(windows) {
        get("TEMP").or_else(|| get("TMP")).unwrap_or_else(|| {
            get("SystemRoot").or_else(|| get("windir")).unwrap_or_else(|| r"C:\Windows".into()) + r"\temp"
        })
    } else {
        get("TMPDIR").or_else(|| get("TMP")).or_else(|| get("TEMP")).unwrap_or_else(|| "/tmp".into())
    };
    if t.len() > 1 && !t.ends_with(":\\") { t.trim_end_matches(['/', '\\']).to_string() } else { t }
}

/// Agents that write pi's log: pi and its fork omp (oh-my-pi).
fn pi_like(kind: &str) -> bool {
    kind == "pi" || kind == "omp"
}

/// The path with its links resolved, as Node's realpath; as given when it cannot be resolved.
fn real_path(p: &str) -> String {
    std::fs::canonicalize(p)
        .map(|r| strip_verbatim(&r.to_string_lossy()))
        .unwrap_or_else(|_| p.trim_end_matches(['/', '\\']).to_string())
}

/// A Windows path without the `\\?\` prefix `canonicalize` adds (`\\?\C:\a` → `C:\a`, `\\?\UNC\s\x` → `\\s\x`),
/// as Node's realpath gives it.
fn strip_verbatim(p: &str) -> String {
    if let Some(rest) = p.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    p.strip_prefix(r"\\?\").unwrap_or(p).to_string()
}

/// omp's session folder for a cwd (omp session-paths.ts getDefaultSessionDirName). All paths resolved already: the
/// temp root first (`-tmp-<rel>`), then home (`-<rel>`), else `--<absolute>--`; `/`, `\` and `:` become `-`.
pub fn omp_session_dir(cwd: &str, sessions: &str, home: &str, tmp: &str) -> String {
    let enc = |s: &str| -> String { s.chars().map(|ch| if "/\\:".contains(ch) { '-' } else { ch }).collect() };
    // Windows: `\` separates too, as in path.relative.
    let within = |root: &str| -> Option<String> {
        let root = root.trim_end_matches(['/', '\\']);
        if root.is_empty() {
            return None;
        }
        if cwd == root {
            return Some(String::new());
        }
        cwd.strip_prefix(root).and_then(|r| r.strip_prefix(['/', '\\'])).map(str::to_string)
    };
    let name = if let Some(rel) = within(tmp) {
        if rel.is_empty() { "-tmp".to_string() } else { format!("-tmp-{}", enc(&rel)) }
    } else if let Some(rel) = within(home) {
        format!("-{}", enc(&rel))
    } else {
        let c = cwd.strip_prefix('/').or_else(|| cwd.strip_prefix('\\')).unwrap_or(cwd);
        format!("--{}--", enc(c))
    };
    format!("{sessions}/{name}")
}

/// pi's file among `(path, mtime, first line)`: a `session` header with this cwd, started or written at or after
/// `after` (2 s slack), not claimed; the newest by mtime. `rivals`: start times of the other pi in this cwd; a header
/// at or after a later rival's start is that rival's file.
pub fn pi_pick(
    files: &[(String, Date, Vec<u8>)],
    cwd: &str,
    after: Date,
    rivals: &[Date],
    claimed: impl Fn(&str) -> bool,
) -> Option<String> {
    let later: Vec<Date> = rivals.iter().copied().filter(|r| *r > after).collect();
    let want = standardize_path(cwd);
    let lower = after - Duration::seconds(2);
    let ok = files.iter().filter(|(path, mtime, data)| {
        // omp writes a fixed-width `title` slot before the header
        let mut rest: &[u8] = data;
        let mut header = None;
        for _ in 0..2 {
            let nl = rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len());
            let Ok(Value::Object(o)) = serde_json::from_slice::<Value>(&rest[..nl]) else { return false };
            if o.get("type").and_then(|v| v.as_str()) != Some("title") {
                header = Some(o);
                break;
            }
            rest = &rest[(nl + 1).min(rest.len())..];
        }
        let Some(o) = header else { return false };
        if o.get("type").and_then(|v| v.as_str()) != Some("session") {
            return false;
        }
        let Some(c) = o.get("cwd").and_then(|v| v.as_str()) else { return false };
        if standardize_path(c) != want {
            return false;
        }
        let started = o.get("timestamp").and_then(|v| v.as_str()).and_then(parse_iso);
        if let Some(t) = started {
            if later.iter().any(|r| t >= *r) {
                return false;
            }
        }
        (started.is_some_and(|t| t >= lower) || *mtime >= lower) && !claimed(path)
    });
    max_by_first(ok, |a, b| (a.1, &a.0) < (b.1, &b.0)).map(|f| f.0.clone())
}

#[cfg(test)]
mod tests;
