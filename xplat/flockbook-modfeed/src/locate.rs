//! Swift: `Locate.swift`. Finds the session log behind one herdr-core terminal, with a small file cache so most calls
//! skip the process scan.

use crate::feed;
use crate::opencode::{db, mirror, pick};
use herdr_core::resolver::{Need, SessionResolver};
use herdr_core::session_log;
use herdr_core::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub kind: String,
    pub cwd: String,
    pub pids: Vec<i32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub process: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub path: Option<String>,
    /// Seconds since 1970.
    pub checked: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Cache {
    #[serde(default)]
    pub entries: BTreeMap<String, Entry>,
    /// terminal → the rows the last `feed` printed.
    #[serde(default)]
    pub feeds: BTreeMap<String, feed::State>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub notes: BTreeMap<String, String>,
}

pub struct Found {
    pub pane: Pane,
    pub path: Option<String>,
    pub note: Option<String>,
    /// The cache was used (no process scan).
    pub cached: bool,
}

pub trait Sources {
    fn processes(&self) -> Vec<herdr_core::resolver::Proc>;
    fn db(&self, db_path: &Path) -> Box<dyn crate::opencode::db::Db>;
}

pub struct RealSources;

impl Sources for RealSources {
    fn processes(&self) -> Vec<herdr_core::resolver::Proc> {
        herdr_core::resolver::processes()
    }
    fn db(&self, db_path: &Path) -> Box<dyn crate::opencode::db::Db> {
        Box::new(crate::opencode::db::SqliteCliDb::new(db_path.to_path_buf()))
    }
}

/// A cached path is checked again after this long.
pub const RECHECK_S: f64 = 30.0;

#[derive(Debug)]
pub enum Failure {
    NoTerminal(String),
    NotAgent(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::NoTerminal(t) => write!(f, "no terminal {t} in herdr-core"),
            Failure::NotAgent(t) => write!(f, "terminal {t} runs no agent"),
        }
    }
}

/// The pane for a terminal address ("t7"), its pane id ("hc:t7").
pub fn pane<'a>(ws: &'a [Workspace], terminal: &str) -> Option<&'a Pane> {
    herdr_core::all_panes(ws)
        .into_iter()
        .find(|p| p.terminal_id == terminal || p.id == terminal || p.id == format!("hc:{terminal}"))
}

fn pane_process(pane: &Pane) -> Option<&str> {
    pane.agent.as_ref().and_then(|a| a.process.as_deref())
}

/// The cache entry still holds: same agent kind, processes, and resolved child identity, checked lately, and its log is still there.
pub fn fresh(e: Option<&Entry>, pane: &Pane, kind: &str, now_s: f64) -> bool {
    let Some(e) = e else { return false };
    if e.kind != kind
        || e.pids != pane.process_ids
        || e.process.as_deref() != pane_process(pane)
        || now_s - e.checked >= RECHECK_S
    {
        return false;
    }
    e.path.as_ref().is_some_and(|p| Path::new(p).exists())
}

pub fn read_cache(path: Option<&Path>) -> Cache {
    path.and_then(|p| std::fs::read(p).ok())
        .and_then(|d| serde_json::from_slice(&d).ok())
        .unwrap_or_default()
}

/// Written whole through a temp file, so a reader never sees half a file.
pub fn write_cache(c: &Cache, to: Option<&Path>) {
    write_json(c, to)
}

/// Any of the helper's kept files: written whole through a temp file, for the owner only.
pub fn write_json<T: Serialize>(c: &T, to: Option<&Path>) {
    if let Ok(d) = serde_json::to_vec(c) {
        write_bytes(&d, to);
    }
}

/// Writes `d` whole through a temp file, for the owner only: a reader sees the old file or the new one.
pub fn write_bytes(d: &[u8], to: Option<&Path>) {
    let Some(url) = to else { return };
    let dir = url.parent().unwrap_or(Path::new(""));
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    let _ = b.create(dir);
    let tmp = dir.join(format!(
        ".{}.{}",
        url.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        std::process::id()
    ));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let ok = o
        .open(&tmp)
        .and_then(|mut f| std::io::Write::write_all(&mut f, d))
        .is_ok();
    if !ok {
        let _ = std::fs::remove_file(&tmp);
        return;
    }
    if std::fs::rename(&tmp, url).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Claude goes on in a new log and herdr keeps the old id: both paths follow `continued-in`.
fn latest(p: Option<String>, kind: &str) -> Option<String> {
    let p = p?;
    if kind != "claude" {
        return Some(p);
    }
    Some(
        session_log::continued(Path::new(&p), None)
            .to_string_lossy()
            .into_owned(),
    )
}

/// The resolver gives a full path, or for some agents only a session id: look that up in the agent's folder.
fn absolute(v: Option<&String>, kind: &str) -> Option<String> {
    let v = v.filter(|v| !v.is_empty())?;
    if v.starts_with('/') || Path::new(v).is_absolute() {
        return Some(v.clone());
    }
    session_log::locate(kind, v, session_log::default_dir(kind))
        .map(|p| p.to_string_lossy().into_owned())
}

/// For a send: the log looked up now, never the cached one (`/clear` gives the same agent a new log and writes no
/// `continued-in`), and the entry the cache had for this terminal before (`was`). The cache is written again, so the
/// next `feed` reads the log found now.
pub fn recheck(
    terminal: &str,
    ws: &[Workspace],
    resolver: &mut SessionResolver,
    cache_path: Option<&Path>,
    now_s: f64,
) -> Result<(Found, Option<Entry>), Failure> {
    recheck_with(terminal, ws, resolver, cache_path, now_s, &RealSources)
}

pub fn recheck_with(
    terminal: &str,
    ws: &[Workspace],
    resolver: &mut SessionResolver,
    cache_path: Option<&Path>,
    now_s: f64,
    sources: &dyn Sources,
) -> Result<(Found, Option<Entry>), Failure> {
    let was = pane(ws, terminal)
        .and_then(|p| read_cache(cache_path).entries.get(&p.terminal_id).cloned());
    look(terminal, ws, resolver, cache_path, now_s, false, sources).map(|f| (f, was))
}

/// The cached entry `was` is this pane's agent process (same kind, processes, and resolved child identity), and it showed `path`: a log the
/// agent wrote. Proof that another log now is a new conversation of the same agent, not another agent.
pub fn same_agent(was: &Entry, pane: &Pane, kind: &str, path: &str) -> bool {
    was.kind == kind
        && !was.pids.is_empty()
        && was.pids == pane.process_ids
        && was.process.as_deref() == pane_process(pane)
        && latest(was.path.clone(), kind).as_deref() == Some(path)
}

/// Finds the log for `terminal`. On a cache miss it resolves every local agent pane in one pass, so two panes never
/// get the same log, and caches them all.
pub fn find(
    terminal: &str,
    ws: &[Workspace],
    resolver: &mut SessionResolver,
    cache_path: Option<&Path>,
    now_s: f64,
) -> Result<Found, Failure> {
    find_with(terminal, ws, resolver, cache_path, now_s, &RealSources)
}

pub fn find_with(
    terminal: &str,
    ws: &[Workspace],
    resolver: &mut SessionResolver,
    cache_path: Option<&Path>,
    now_s: f64,
    sources: &dyn Sources,
) -> Result<Found, Failure> {
    look(terminal, ws, resolver, cache_path, now_s, true, sources)
}

fn look(
    terminal: &str,
    ws: &[Workspace],
    resolver: &mut SessionResolver,
    cache_path: Option<&Path>,
    now_s: f64,
    use_cache: bool,
    sources: &dyn Sources,
) -> Result<Found, Failure> {
    let pane = pane(ws, terminal)
        .cloned()
        .ok_or_else(|| Failure::NoTerminal(terminal.into()))?;
    let kind = pane
        .agent
        .as_ref()
        .map(|a| a.kind.clone())
        .ok_or_else(|| Failure::NotAgent(terminal.into()))?;
    let mut cache = read_cache(cache_path);
    if let Some(e) = cache
        .entries
        .get(&pane.terminal_id)
        .cloned()
        .filter(|_| use_cache)
    {
        if fresh(Some(&e), &pane, &kind, now_s) {
            if kind == "opencode" {
                let (path, note) = refresh_opencode(
                    &pane.terminal_id,
                    &e,
                    &mut cache,
                    cache_path,
                    sources,
                    now_s,
                );
                return Ok(Found {
                    pane,
                    path,
                    note,
                    cached: true,
                });
            }
            let path = latest(e.path, &kind);
            return Ok(Found {
                pane,
                path,
                note: None,
                cached: true,
            });
        }
    }
    let (next, notes) = resolve_with(
        ws,
        resolver,
        &cache,
        cache_path,
        now_s,
        sources,
        Some(&pane.terminal_id),
    );
    if kind == "opencode" {
        let (path, note) = notes
            .get(&pane.terminal_id)
            .cloned()
            .unwrap_or((None, None));
        return Ok(Found {
            pane,
            path,
            note,
            cached: false,
        });
    }
    let path = next
        .entries
        .get(&pane.terminal_id)
        .filter(|_| !pane.terminal_id.contains('/'))
        .and_then(|e| e.path.clone());
    Ok(Found {
        pane,
        path,
        note: None,
        cached: false,
    })
}

fn sticky_opencode_path(was: Option<&Entry>, pane: &Pane) -> Option<String> {
    let was = was?;
    let wp = was.path.as_deref()?;
    same_agent(was, pane, "opencode", wp).then(|| wp.to_string())
}

fn refresh_opencode(
    tid: &str,
    entry: &Entry,
    cache: &mut Cache,
    cache_path: Option<&Path>,
    sources: &dyn Sources,
    now_s: f64,
) -> (Option<String>, Option<String>) {
    let Some(ep) = entry.path.as_deref() else {
        return (None, cache.notes.get(tid).cloned());
    };
    let now_ms = (now_s * 1000.0) as i64;
    let st = mirror::refresh(ep, cache_path, &|p| Ok(sources.db(p)), now_ms);
    let prev_note = cache.notes.get(tid).cloned();
    let next_note = if st.path.is_none() {
        st.note.clone()
    } else {
        None
    };
    if st.hard_error {
        if let Some(slot) = cache.entries.get_mut(tid) {
            slot.path = None;
        }
        match next_note {
            Some(n) => {
                cache.notes.insert(tid.to_string(), n);
            }
            None => {
                cache.notes.remove(tid);
            }
        }
        write_cache(cache, cache_path);
        return (None, st.note);
    }
    let path_changed = st.entry_path.as_deref() != Some(ep);
    let note_changed = prev_note != next_note;
    if path_changed || note_changed {
        if path_changed {
            if let Some(slot) = cache.entries.get_mut(tid) {
                slot.path = st.entry_path;
            }
        }
        match next_note {
            Some(n) => {
                cache.notes.insert(tid.to_string(), n);
            }
            None => {
                cache.notes.remove(tid);
            }
        }
        write_cache(cache, cache_path);
    }
    (st.path, st.note)
}

/// The terminals of the agent panes on this machine.
pub fn local_terminals(ws: &[Workspace]) -> Vec<String> {
    local_agents(ws)
        .into_iter()
        .map(|p| p.terminal_id.clone())
        .collect()
}

/// The agent panes on this machine.
fn local_agents(ws: &[Workspace]) -> Vec<&Pane> {
    herdr_core::all_panes(ws)
        .into_iter()
        .filter(|p| p.agent.is_some() && !p.terminal_id.contains('/'))
        .collect()
}

type OcResults = BTreeMap<String, (Option<String>, Option<String>)>;

/// Resolves every local agent pane in one pass, writes the cache (the feed states kept) and returns it.
fn resolve_with(
    ws: &[Workspace],
    resolver: &mut SessionResolver,
    cache: &Cache,
    cache_path: Option<&Path>,
    now_s: f64,
    sources: &dyn Sources,
    requested_terminal: Option<&str>,
) -> (Cache, OcResults) {
    let agents = local_agents(ws);
    let mut oc_agents: Vec<&Pane> = Vec::new();
    let mut other_agents: Vec<&Pane> = Vec::new();
    for p in &agents {
        if p.agent.as_ref().is_some_and(|a| a.kind == "opencode") {
            oc_agents.push(*p);
        } else {
            other_agents.push(*p);
        }
    }

    // Only OpenCode panes need the shared process table. Without one, the resolver lists processes through
    // its own source, exactly as before OpenCode support.
    let procs = if oc_agents.is_empty() {
        Vec::new()
    } else {
        sources.processes()
    };
    let other_needs: Vec<Need> = other_agents
        .iter()
        .map(|p| {
            Need::new(
                &p.id,
                &p.agent.as_ref().expect("agent checked").kind,
                &p.cwd,
                p.process_ids.clone(),
            )
        })
        .collect();
    let found = if other_needs.is_empty() {
        HashMap::new()
    } else {
        resolver.resolve_with(
            &other_needs,
            &HashSet::new(),
            &HashMap::new(),
            if oc_agents.is_empty() {
                None
            } else {
                Some(&procs)
            },
        )
    };

    let mut next = Cache {
        feeds: cache.feeds.clone(),
        ..Default::default()
    };
    let mut claimed: HashSet<String> = HashSet::new();
    for p in &other_agents {
        let k = &p.agent.as_ref().expect("agent checked").kind;
        let resolved = latest(absolute(found.get(&p.id), k), k);
        if let Some(ref r) = resolved {
            claimed.insert(r.clone());
        }
        next.entries.insert(
            p.terminal_id.clone(),
            Entry {
                kind: k.clone(),
                cwd: p.cwd.clone(),
                pids: p.process_ids.clone(),
                process: pane_process(p).map(String::from),
                path: resolved,
                checked: now_s,
            },
        );
    }

    let mut oc_results: OcResults = BTreeMap::new();
    if !oc_agents.is_empty() {
        resolve_opencode(
            &oc_agents,
            &procs,
            &claimed,
            cache,
            cache_path,
            now_s,
            sources,
            requested_terminal,
            &mut next,
            &mut oc_results,
        );
    }

    write_cache(&next, cache_path);
    (next, oc_results)
}

#[allow(clippy::too_many_arguments)]
fn resolve_opencode(
    oc_agents: &[&Pane],
    procs: &[herdr_core::resolver::Proc],
    claimed: &HashSet<String>,
    cache: &Cache,
    cache_path: Option<&Path>,
    now_s: f64,
    sources: &dyn Sources,
    requested_terminal: Option<&str>,
    next: &mut Cache,
    oc_results: &mut OcResults,
) {
    let Some(dir) = cache_path.and_then(mirror::mirror_dir) else {
        for p in oc_agents {
            next.entries.insert(
                p.terminal_id.clone(),
                Entry {
                    kind: "opencode".into(),
                    cwd: p.cwd.clone(),
                    pids: p.process_ids.clone(),
                    process: pane_process(p).map(String::from),
                    path: None,
                    checked: now_s,
                },
            );
            next.notes
                .insert(p.terminal_id.clone(), "needs a cache folder".into());
            oc_results.insert(
                p.terminal_id.clone(),
                (None, Some("needs a cache folder".into())),
            );
        }
        return;
    };

    let budget_start = Instant::now();
    let home = session_log::home_dir();
    let now_ms = (now_s * 1000.0) as i64;

    struct PaneMeta<'a> {
        pane: &'a Pane,
        agent_proc: Option<herdr_core::resolver::Proc>,
        db_path: Option<PathBuf>,
        prev_session: Option<String>,
    }

    let mut metas: Vec<PaneMeta<'_>> = Vec::with_capacity(oc_agents.len());
    for &p in oc_agents {
        let ap = if p.process_ids.is_empty() {
            None
        } else {
            herdr_core::resolver::hc_agent_process(&p.process_ids, "opencode", procs)
        };
        let dp = ap.as_ref().map(|a| db::db_path(&a.line, &home));
        let prev_session = sticky_opencode_path(cache.entries.get(&p.terminal_id), p)
            .and_then(|wp| mirror::parse_mirror_path(&wp).map(|(_, sid, _)| sid));
        metas.push(PaneMeta {
            pane: p,
            agent_proc: ap,
            db_path: dp,
            prev_session,
        });
    }

    // Query sessions per distinct DB path (typically one DB for all panes).
    let mut sessions_by_db: HashMap<PathBuf, Result<Vec<db::SessionRow>, db::DbError>> =
        HashMap::new();
    let mut all_sessions: Vec<db::SessionRow> = Vec::new();
    let mut seen_sids: HashSet<String> = HashSet::new();
    for m in &metas {
        let Some(ref dp) = m.db_path else { continue };
        if !sessions_by_db.contains_key(dp) {
            let res = sources.db(dp).sessions();
            if let Ok(ref rows) = res {
                for r in rows {
                    if seen_sids.insert(r.id.clone()) {
                        all_sessions.push(r.clone());
                    }
                }
            }
            sessions_by_db.insert(dp.clone(), res);
        }
    }

    let mut pick_inputs: Vec<pick::PaneInput> = Vec::new();
    let mut pick_indices: Vec<usize> = Vec::new();
    for (i, m) in metas.iter().enumerate() {
        if let Some(ref dp) = m.db_path {
            if let Some(Err(err)) = sessions_by_db.get(dp) {
                if err.is_transient() {
                    let sticky =
                        sticky_opencode_path(cache.entries.get(&m.pane.terminal_id), m.pane);
                    let existing = sticky.as_ref().filter(|ep| Path::new(ep).exists()).cloned();
                    let note = existing.is_none().then(|| "reading this chat…".to_string());
                    next.entries.insert(
                        m.pane.terminal_id.clone(),
                        Entry {
                            kind: "opencode".into(),
                            cwd: m.pane.cwd.clone(),
                            pids: m.pane.process_ids.clone(),
                            process: pane_process(m.pane).map(String::from),
                            path: sticky,
                            checked: now_s,
                        },
                    );
                    if let Some(ref n) = note {
                        next.notes.insert(m.pane.terminal_id.clone(), n.clone());
                    }
                    oc_results.insert(m.pane.terminal_id.clone(), (existing, note));
                } else {
                    let note = err.note().to_string();
                    next.entries.insert(
                        m.pane.terminal_id.clone(),
                        Entry {
                            kind: "opencode".into(),
                            cwd: m.pane.cwd.clone(),
                            pids: m.pane.process_ids.clone(),
                            process: pane_process(m.pane).map(String::from),
                            path: None,
                            checked: now_s,
                        },
                    );
                    next.notes.insert(m.pane.terminal_id.clone(), note.clone());
                    oc_results.insert(m.pane.terminal_id.clone(), (None, Some(note)));
                }
                continue;
            }
        }
        pick_inputs.push(pick::PaneInput {
            terminal_id: m.pane.terminal_id.clone(),
            cwd: m.pane.cwd.clone(),
            agent_proc: m.agent_proc.clone(),
            prev_session: m.prev_session.clone(),
        });
        pick_indices.push(i);
    }

    let picked = pick::pick_all(&pick_inputs, procs, &all_sessions, claimed);

    // Sync requested pane first; sync remaining picked panes while total elapsed time < 3 s (C4).
    let mut sync_order: Vec<usize> = (0..picked.len()).collect();
    sync_order
        .sort_by_key(|&k| usize::from(requested_terminal != Some(picked[k].terminal_id.as_str())));

    for &k in &sync_order {
        let m = &metas[pick_indices[k]];
        let res = &picked[k];
        let is_requested = requested_terminal == Some(res.terminal_id.as_str());
        let mut entry_path = None;
        let mut found_path = None;
        let mut note = res.note.clone();

        if let (Some(sid), Some(dp)) = (res.session_id.as_deref(), m.db_path.as_deref()) {
            if is_requested || budget_start.elapsed() < Duration::from_secs(3) {
                let db = sources.db(dp);
                let st = mirror::sync(sid, dp, &dir, db.as_ref(), now_ms);
                if st.hard_error {
                    entry_path = None;
                    found_path = None;
                    note = st.note;
                } else {
                    entry_path = st.entry_path;
                    found_path = st.path;
                    note = st.note;
                }
            } else {
                let intended = mirror::mark_picked(&dir, sid, dp);
                entry_path = Some(intended);
                found_path = None;
                note = Some("reading this chat…".into());
            }
        }

        next.entries.insert(
            m.pane.terminal_id.clone(),
            Entry {
                kind: "opencode".into(),
                cwd: m.pane.cwd.clone(),
                pids: m.pane.process_ids.clone(),
                process: pane_process(m.pane).map(String::from),
                path: entry_path,
                checked: now_s,
            },
        );
        if found_path.is_none() {
            if let Some(ref n) = note {
                next.notes.insert(m.pane.terminal_id.clone(), n.clone());
            }
        }
        oc_results.insert(m.pane.terminal_id.clone(), (found_path, note));
    }
}

/// As `fresh`, but an agent with no log yet also counts: `glance` asks for every agent, and one without a log must
/// not start a process scan on each call.
fn settled(e: Option<&Entry>, pane: &Pane, kind: &str, now_s: f64) -> bool {
    let Some(e) = e else { return false };
    if e.kind != kind
        || e.pids != pane.process_ids
        || e.process.as_deref() != pane_process(pane)
        || now_s - e.checked >= RECHECK_S
    {
        return false;
    }
    e.path.as_ref().is_none_or(|p| Path::new(p).exists())
}

/// Every agent pane on this machine with its log (`glance`). The cache answers while every entry holds; else one
/// pass resolves them all.
pub fn all(
    ws: &[Workspace],
    resolver: &mut SessionResolver,
    cache_path: Option<&Path>,
    now_s: f64,
) -> Vec<Found> {
    all_with(ws, resolver, cache_path, now_s, &RealSources)
}

pub fn all_with(
    ws: &[Workspace],
    resolver: &mut SessionResolver,
    cache_path: Option<&Path>,
    now_s: f64,
    sources: &dyn Sources,
) -> Vec<Found> {
    let agents = local_agents(ws);
    let kind = |p: &Pane| p.agent.as_ref().map(|a| a.kind.clone()).unwrap_or_default();
    let mut cache = read_cache(cache_path);
    let cached = agents
        .iter()
        .all(|p| settled(cache.entries.get(&p.terminal_id), p, &kind(p), now_s));
    if !cached {
        let (next, oc_results) =
            resolve_with(ws, resolver, &cache, cache_path, now_s, sources, None);
        return agents
            .into_iter()
            .map(|p| {
                let k = kind(p);
                if k == "opencode" {
                    let (path, note) = oc_results
                        .get(&p.terminal_id)
                        .cloned()
                        .unwrap_or((None, None));
                    Found {
                        pane: p.clone(),
                        path,
                        note,
                        cached: false,
                    }
                } else {
                    Found {
                        pane: p.clone(),
                        path: next
                            .entries
                            .get(&p.terminal_id)
                            .and_then(|e| latest(e.path.clone(), &k)),
                        note: None,
                        cached: false,
                    }
                }
            })
            .collect();
    }

    let budget_start = Instant::now();
    let mut out = Vec::with_capacity(agents.len());
    for p in agents {
        let k = kind(p);
        if k == "opencode" {
            let entry = cache.entries.get(&p.terminal_id).cloned();
            let (path, note) = match entry {
                Some(ref e) if e.path.is_some() => {
                    if budget_start.elapsed() < Duration::from_secs(3) {
                        refresh_opencode(&p.terminal_id, e, &mut cache, cache_path, sources, now_s)
                    } else {
                        let existing = e.path.clone().filter(|ep| Path::new(ep).exists());
                        let note = existing.is_none().then(|| "reading this chat…".into());
                        (existing, note)
                    }
                }
                _ => (None, cache.notes.get(&p.terminal_id).cloned()),
            };
            out.push(Found {
                pane: p.clone(),
                path,
                note,
                cached: true,
            });
        } else {
            out.push(Found {
                pane: p.clone(),
                path: cache
                    .entries
                    .get(&p.terminal_id)
                    .and_then(|e| latest(e.path.clone(), &k)),
                note: None,
                cached: true,
            });
        }
    }
    out
}

#[cfg(test)]
mod opencode_tests {
    use super::*;
    use crate::opencode::db::{Db, DbError, MessageRow, PartRow, SessionRow};
    use chrono::{TimeZone, Utc};
    use herdr_core::resolver::{NoProcessSource, PidsOnly, Proc};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct FakeData {
        procs: Vec<Proc>,
        sessions: Vec<SessionRow>,
        messages: Vec<MessageRow>,
        parts: Vec<PartRow>,
        fail_with: Option<DbError>,
    }

    struct FakeDb(Arc<Mutex<FakeData>>);
    impl Db for FakeDb {
        fn sessions(&self) -> Result<Vec<SessionRow>, DbError> {
            let d = self.0.lock().unwrap();
            if let Some(e) = &d.fail_with {
                return Err(e.clone());
            }
            Ok(d.sessions.clone())
        }
        fn session(&self, sid: &str) -> Result<Option<SessionRow>, DbError> {
            let d = self.0.lock().unwrap();
            if let Some(e) = &d.fail_with {
                return Err(e.clone());
            }
            Ok(d.sessions.iter().find(|s| s.id == sid).cloned())
        }
        fn message_seq(&self, _sid: &str, msg_id: &str) -> Result<Option<i64>, DbError> {
            let d = self.0.lock().unwrap();
            Ok(d.messages.iter().find(|m| m.id == msg_id).map(|m| m.seq))
        }
        fn messages_from(
            &self,
            _sid: &str,
            min_seq: i64,
            limit: usize,
        ) -> Result<Vec<MessageRow>, DbError> {
            let d = self.0.lock().unwrap();
            let mut out: Vec<_> = d
                .messages
                .iter()
                .filter(|m| m.seq >= min_seq)
                .cloned()
                .collect();
            out.sort_by_key(|m| m.seq);
            out.truncate(limit);
            Ok(out)
        }
        fn parts_in_seq_range(
            &self,
            _sid: &str,
            lo_seq: i64,
            hi_seq: i64,
        ) -> Result<Vec<PartRow>, DbError> {
            let d = self.0.lock().unwrap();
            let map: std::collections::HashMap<_, _> = d
                .messages
                .iter()
                .filter(|m| m.seq >= lo_seq && m.seq <= hi_seq)
                .map(|m| (m.id.as_str(), m.seq))
                .collect();
            Ok(d.parts
                .iter()
                .filter(|p| map.contains_key(p.message_id.as_str()))
                .cloned()
                .collect())
        }
        fn parts_by_keys(&self, keys: &[(String, i64)]) -> Result<Vec<PartRow>, DbError> {
            let d = self.0.lock().unwrap();
            Ok(d.parts
                .iter()
                .filter(|p| {
                    keys.iter()
                        .any(|(m, o)| m == &p.message_id && *o == p.ordinal)
                })
                .cloned()
                .collect())
        }
    }

    struct FakeSources {
        data: Arc<Mutex<FakeData>>,
        proc_calls: AtomicUsize,
    }
    impl FakeSources {
        fn new(d: FakeData) -> Self {
            Self {
                data: Arc::new(Mutex::new(d)),
                proc_calls: AtomicUsize::new(0),
            }
        }
    }
    impl Sources for FakeSources {
        fn processes(&self) -> Vec<Proc> {
            self.proc_calls.fetch_add(1, Ordering::Relaxed);
            self.data.lock().unwrap().procs.clone()
        }
        fn db(&self, _db_path: &Path) -> Box<dyn Db> {
            Box::new(FakeDb(Arc::clone(&self.data)))
        }
    }

    fn ws_with(panes: Vec<Pane>) -> Vec<Workspace> {
        vec![Workspace {
            id: "w1".into(),
            label: "w".into(),
            tabs: vec![Tab {
                id: "tab1".into(),
                label: "t".into(),
                number: 1,
                panes,
                status: AgentStatus::Idle,
            }],
        }]
    }

    fn oc_pane(tid: &str, cwd: &str, pid: i32) -> Pane {
        let mut a = Agent::new("OpenCode", "opencode", AgentStatus::Idle);
        a.process = Some(format!("{pid}@1000"));
        Pane {
            id: format!("hc:{tid}"),
            terminal_id: tid.into(),
            cwd: cwd.into(),
            agent: Some(a),
            label: None,
            backend: BackendKind::Hc,
            process_ids: if pid > 0 { vec![pid] } else { vec![] },
        }
    }

    fn fresh_resolver() -> SessionResolver {
        let mut r = SessionResolver::with_locator(Arc::new(PidsOnly));
        r.open_files = Box::new(|_| vec![]);
        r
    }

    fn proc(pid: i32, s: i64, line: &str) -> Proc {
        Proc {
            pid,
            ppid: 1,
            start: Utc.timestamp_opt(s, 0).unwrap(),
            line: line.into(),
            argv: vec![],
        }
    }

    fn user_msg(id: &str, seq: i64, text: &str) -> MessageRow {
        MessageRow {
            id: id.into(),
            seq,
            time_created: seq * 100,
            time_updated: seq * 100,
            kind: "user".into(),
            text: Some(text.into()),
            files: 0,
            msg_created: Some(seq * 100),
            completed: None,
            provider_id: None,
            model_id: None,
            status: None,
        }
    }

    #[test]
    fn without_an_opencode_pane_the_resolver_keeps_its_own_process_source() {
        // Other agents resolve exactly as before OpenCode support: the resolver lists processes through ITS source
        // (an injected one in tests), so `Sources::processes` is only used when an OpenCode pane needs the table.
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache.json");
        let src = FakeSources::new(FakeData::default());
        let mut a = Agent::new("Codex", "codex", AgentStatus::Idle);
        a.process = Some("200@1000".into());
        let pane = Pane {
            id: "hc:t9".into(),
            terminal_id: "t9".into(),
            cwd: "/w/x".into(),
            agent: Some(a),
            label: None,
            backend: BackendKind::Hc,
            process_ids: vec![200],
        };
        let ws = ws_with(vec![pane]);
        let _ = find_with("t9", &ws, &mut fresh_resolver(), Some(&cache), 2000.0, &src).unwrap();
        assert_eq!(
            src.proc_calls.load(Ordering::Relaxed),
            0,
            "a workspace without an OpenCode pane must not replace the resolver's process source"
        );
    }

    #[test]
    fn cache_hit_refreshes_rows_and_new_gen_keeps_checked() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache.json");
        let src = FakeSources::new(FakeData {
            procs: vec![proc(
                100,
                1000,
                "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
            )],
            sessions: vec![SessionRow {
                id: "ses_1".into(),
                parent_id: None,
                directory: "/w/repo".into(),
                time_created: 1_000_000,
                time_updated: 1_000_000,
                time_archived: None,
                time_busy: None,
                time_idle: None,
                revert: None,
            }],
            messages: vec![user_msg("msg_1", 10, "one")],
            ..Default::default()
        });
        let ws = ws_with(vec![oc_pane("t1", "/w/repo", 100)]);
        let f1 = find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2000.0, &src).unwrap();
        assert!(!f1.cached);
        let p1 = f1.path.clone().unwrap();
        assert_eq!(src.proc_calls.load(Ordering::Relaxed), 1);

        // Append message 2 and refresh on cache hit (within 30 s, after 1 s rate limit).
        src.data
            .lock()
            .unwrap()
            .messages
            .push(user_msg("msg_2", 20, "two"));
        let f2 = find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2002.0, &src).unwrap();
        assert!(f2.cached);
        assert_eq!(
            src.proc_calls.load(Ordering::Relaxed),
            1,
            "cache hit must not scan processes"
        );
        let raw = std::fs::read_to_string(f2.path.as_deref().unwrap()).unwrap();
        assert!(
            raw.contains("\"two\""),
            "refresh on cache hit must yield new rows: {raw}"
        );

        // Trigger revert -> new generation rewrites entry and keeps checked = 2000.0!
        src.data.lock().unwrap().sessions[0].revert = Some(r#"{"messageID":"msg_2"}"#.into());
        let f3 = find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2005.0, &src).unwrap();
        assert!(f3.cached);
        let p2 = f3.path.unwrap();
        assert_ne!(p2, p1);
        let c = read_cache(Some(&cache));
        assert_eq!(c.entries["t1"].path.as_deref(), Some(p2.as_str()));
        assert_eq!(c.entries["t1"].checked, 2000.0);
    }

    #[test]
    fn sticky_across_fresh_resolvers() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache.json");
        let ap = proc(
            100,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let ev = proc(
            200,
            1010,
            "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_1",
        );
        let outside = proc(300, 900, "opencode mini");
        let src = FakeSources::new(FakeData {
            procs: vec![ap.clone(), ev, outside.clone()],
            sessions: vec![SessionRow {
                id: "ses_1".into(),
                parent_id: None,
                directory: "/w/repo".into(),
                time_created: 900_000,
                time_updated: 1_010_000,
                time_archived: None,
                time_busy: None,
                time_idle: None,
                revert: None,
            }],
            messages: vec![user_msg("msg_1", 10, "hi")],
            ..Default::default()
        });
        let ws = ws_with(vec![oc_pane("t1", "/w/repo", 100)]);
        let f1 = find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2000.0, &src).unwrap();
        assert!(f1.path.as_deref().unwrap().contains("ses_1."));

        // Tool exits and 35 s pass -> cache expired, fresh resolver, sticky keeps ses_1 despite outside client!
        src.data.lock().unwrap().procs = vec![ap, outside];
        let f2 = find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2035.0, &src).unwrap();
        assert!(f2.path.as_deref().unwrap().contains("ses_1."));
    }

    #[test]
    fn no_cache_and_no_agent_process_give_notes() {
        let src = FakeSources::new(FakeData::default());
        let ws = ws_with(vec![oc_pane("t1", "/w/repo", 100)]);
        let f_nocache = find_with("t1", &ws, &mut fresh_resolver(), None, 2000.0, &src).unwrap();
        assert_eq!(f_nocache.path, None);
        assert_eq!(f_nocache.note.as_deref(), Some("needs a cache folder"));

        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache.json");
        let ws_empty_pids = ws_with(vec![oc_pane("t1", "/w/repo", 0)]);
        let f_noproc = find_with(
            "t1",
            &ws_empty_pids,
            &mut fresh_resolver(),
            Some(&cache),
            2000.0,
            &src,
        )
        .unwrap();
        assert_eq!(f_noproc.path, None);
        assert!(f_noproc.note.is_some());
    }

    #[test]
    fn no_sqlite3_settles_entry_so_second_glance_skips_process_scan() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache.json");
        let src = FakeSources::new(FakeData {
            procs: vec![proc(
                100,
                1000,
                "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
            )],
            fail_with: Some(DbError::NotFound),
            ..Default::default()
        });
        let ws = ws_with(vec![oc_pane("t1", "/w/repo", 100)]);
        let g1 = all_with(&ws, &mut fresh_resolver(), Some(&cache), 2000.0, &src);
        assert_eq!(g1[0].path, None);
        assert_eq!(g1[0].note.as_deref(), Some("sqlite3 was not found"));
        assert_eq!(src.proc_calls.load(Ordering::Relaxed), 1);
        assert_eq!(read_cache(Some(&cache)).entries["t1"].path, None);

        // Second glance within 30 s must NOT scan processes and must keep the cached note.
        let g2 = all_with(&ws, &mut fresh_resolver(), Some(&cache), 2005.0, &src);
        assert_eq!(g2[0].path, None);
        assert_eq!(g2[0].note.as_deref(), Some("sqlite3 was not found"));
        assert_eq!(src.proc_calls.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn other_kinds_resolve_when_opencode_pane_is_present() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache.json");
        let claude_cfg = dir.path().join("claude_cfg");
        let claude_sessions = claude_cfg.join("sessions");
        let claude_proj = claude_cfg.join("projects").join("-w-repo");
        std::fs::create_dir_all(&claude_sessions).unwrap();
        std::fs::create_dir_all(&claude_proj).unwrap();
        let log_file = claude_proj.join("c_ses.jsonl");
        std::fs::write(&log_file, "{}\n").unwrap();
        std::fs::write(
            claude_sessions.join("200.json"),
            r#"{"pid":200,"sessionId":"c_ses","procStart":"Thu Jan  1 00:16:40 1970"}"#,
        )
        .unwrap();
        let mut r = SessionResolver::with_locator(Arc::new(PidsOnly));
        r.open_files = Box::new(|_| vec![]);
        let _ = NoProcessSource;

        let mut ca = Agent::new("Claude", "claude", AgentStatus::Idle);
        ca.process = Some("200@1000".into());
        let cp = Pane {
            id: "hc:t2".into(),
            terminal_id: "t2".into(),
            cwd: "/w/repo".into(),
            agent: Some(ca),
            label: None,
            backend: BackendKind::Hc,
            process_ids: vec![200],
        };

        let src = FakeSources::new(FakeData {
            procs: vec![
                proc(
                    100,
                    1000,
                    "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
                ),
                proc(
                    200,
                    1000,
                    &format!("claude CLAUDE_CONFIG_DIR={}", claude_cfg.display()),
                ),
            ],
            sessions: vec![SessionRow {
                id: "ses_1".into(),
                parent_id: None,
                directory: "/w/repo".into(),
                time_created: 1_000_000,
                time_updated: 1_000_000,
                time_archived: None,
                time_busy: None,
                time_idle: None,
                revert: None,
            }],
            messages: vec![user_msg("msg_1", 10, "hi")],
            ..Default::default()
        });
        let ws = ws_with(vec![oc_pane("t1", "/w/repo", 100), cp]);
        let all = all_with(&ws, &mut r, Some(&cache), 2000.0, &src);
        assert_eq!(all.len(), 2);
        assert!(all[0].path.as_deref().unwrap().contains("ses_1."));
        assert_eq!(
            all[1].path.as_deref(),
            Some(log_file.to_string_lossy().as_ref())
        );
    }

    #[test]
    fn loading_returns_note_and_keeps_intended_entry_path() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache.json");
        let mdir = crate::opencode::mirror::mirror_dir(&cache).unwrap();
        std::fs::create_dir_all(&mdir).unwrap();
        // Pre-seed an in-progress .tmp file and state (as if 20-page bound paused mid-build).
        let state = crate::opencode::mirror::State {
            gen: 0,
            len: 0,
            seq: -1,
            ord: -1,
            msg_done: false,
            open: vec![],
            late: vec![],
            revert: None,
            db: "/tmp/oc.db".into(),
            last_sync_ms: 0,
            building: Some(crate::opencode::mirror::BuildProgress {
                gen: 1,
                next_seq: 100,
                page_size: 2,
                last_seq: -1,
                last_ord: -1,
                last_msg_done: false,
                open: vec![],
                late: vec![],
                revert: None,
                tmp_len: 0,
            }),
        };
        write_json(&state, Some(&mdir.join("ses_1.state")));
        std::fs::write(mdir.join("ses_1.1.jsonl.tmp"), "").unwrap();

        let src = FakeSources::new(FakeData {
            procs: vec![proc(
                100,
                1000,
                "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
            )],
            sessions: vec![SessionRow {
                id: "ses_1".into(),
                parent_id: None,
                directory: "/w/repo".into(),
                time_created: 1_000_000,
                time_updated: 1_000_000,
                time_archived: None,
                time_busy: None,
                time_idle: None,
                revert: None,
            }],
            // Still > 20 pages of size 2 remaining (45 messages from seq 100).
            messages: (100..145)
                .map(|s| user_msg(&format!("msg_{s}"), s, "hi"))
                .collect(),
            ..Default::default()
        });
        let ws = ws_with(vec![oc_pane("t1", "/w/repo", 100)]);
        let f1 = find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2000.0, &src).unwrap();
        assert_eq!(f1.path, None);
        assert_eq!(f1.note.as_deref(), Some("reading this chat…"));
        let entry = read_cache(Some(&cache)).entries["t1"].clone();
        assert_eq!(
            entry.path.as_deref(),
            Some(mdir.join("ses_1.1.jsonl").to_str().unwrap())
        );
        assert!(!fresh(
            Some(&entry),
            &ws[0].tabs[0].panes[0],
            "opencode",
            2001.0
        ));
    }

    #[test]
    fn transient_sqlite_error_keeps_sticky_path_while_hard_errors_drop_it() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache.json");
        let ap = proc(
            100,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let ev = proc(
            200,
            1010,
            "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_1",
        );
        let outside = proc(300, 900, "opencode mini");
        let src = FakeSources::new(FakeData {
            procs: vec![ap.clone(), ev, outside.clone()],
            sessions: vec![SessionRow {
                id: "ses_1".into(),
                parent_id: None,
                directory: "/w/repo".into(),
                time_created: 900_000,
                time_updated: 1_010_000,
                time_archived: None,
                time_busy: None,
                time_idle: None,
                revert: None,
            }],
            messages: vec![user_msg("msg_1", 10, "hi")],
            ..Default::default()
        });
        let ws = ws_with(vec![oc_pane("t1", "/w/repo", 100)]);
        let f1 = find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2000.0, &src).unwrap();
        let p1 = f1.path.unwrap();

        // Tool exits and sqlite3 times out (transient OpenFailed):
        // 1) Cache hit (refresh_opencode) keeps the sticky path.
        {
            let mut d = src.data.lock().unwrap();
            d.procs = vec![ap, outside];
            d.fail_with = Some(DbError::OpenFailed("sqlite3 timed out".into()));
        }
        let f2 = find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2002.0, &src).unwrap();
        assert_eq!(f2.path.as_deref(), Some(p1.as_str()));
        assert_eq!(
            read_cache(Some(&cache)).entries["t1"].path.as_deref(),
            Some(p1.as_str())
        );

        // 2) Cache expires -> resolve_opencode sessions() fails transiently -> sticky path STILL kept.
        let f3 = find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2035.0, &src).unwrap();
        assert_eq!(f3.path.as_deref(), Some(p1.as_str()));
        assert_eq!(
            read_cache(Some(&cache)).entries["t1"].path.as_deref(),
            Some(p1.as_str())
        );

        // 3) Once DB recovers, sticky still resolves ses_1 despite outside client and no tool process.
        src.data.lock().unwrap().fail_with = None;
        let f4 = find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2070.0, &src).unwrap();
        assert_eq!(f4.path.as_deref(), Some(p1.as_str()));

        // 4) Hard error (SQL schema error / missing DB file) drops the sticky path with note.
        src.data.lock().unwrap().fail_with =
            Some(DbError::OpenFailed("Parse error: no such column: x".into()));
        let f_sql =
            find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2072.0, &src).unwrap();
        assert_eq!(f_sql.path, None);
        assert_eq!(
            f_sql.note.as_deref(),
            Some("cannot open OpenCode's database")
        );
        assert_eq!(read_cache(Some(&cache)).entries["t1"].path, None);

        src.data.lock().unwrap().fail_with =
            Some(DbError::OpenFailed("database file does not exist".into()));
        let f5 = find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2075.0, &src).unwrap();
        assert_eq!(f5.path, None);
        assert_eq!(f5.note.as_deref(), Some("cannot open OpenCode's database"));
        assert_eq!(read_cache(Some(&cache)).entries["t1"].path, None);
    }

    #[test]
    fn recheck_with_bypasses_cache_and_returns_previous_entry() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache.json");
        let ap = proc(
            100,
            1000,
            "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
        );
        let ev1 = proc(
            200,
            1010,
            "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_1",
        );
        let src = FakeSources::new(FakeData {
            procs: vec![ap.clone(), ev1],
            sessions: vec![
                SessionRow {
                    id: "ses_1".into(),
                    parent_id: None,
                    directory: "/w/repo".into(),
                    time_created: 900_000,
                    time_updated: 1_010_000,
                    time_archived: None,
                    time_busy: None,
                    time_idle: None,
                    revert: None,
                },
                SessionRow {
                    id: "ses_2".into(),
                    parent_id: None,
                    directory: "/w/repo".into(),
                    time_created: 1_020_000,
                    time_updated: 1_025_000,
                    time_archived: None,
                    time_busy: None,
                    time_idle: None,
                    revert: None,
                },
            ],
            messages: vec![user_msg("msg_1", 10, "hi")],
            ..Default::default()
        });
        let ws = ws_with(vec![oc_pane("t1", "/w/repo", 100)]);
        let f1 = find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2000.0, &src).unwrap();
        let p1 = f1.path.unwrap();
        assert!(p1.contains("ses_1."));

        // New tool evidence switches session to ses_2 while cache is still within 30 s.
        let ev2 = proc(
            201,
            1025,
            "sh HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock OPENCODE_SESSION_ID=ses_2",
        );
        src.data.lock().unwrap().procs = vec![ap, ev2];
        let (f_recheck, was) =
            recheck_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2005.0, &src).unwrap();
        assert!(!f_recheck.cached);
        assert!(f_recheck.path.as_deref().unwrap().contains("ses_2."));
        assert_eq!(was.and_then(|e| e.path).as_deref(), Some(p1.as_str()));
        assert_eq!(src.proc_calls.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn loading_new_generation_keeps_showing_previous_path() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache.json");
        let mdir = crate::opencode::mirror::mirror_dir(&cache).unwrap();
        std::fs::create_dir_all(&mdir).unwrap();
        let gen1 = mdir.join("ses_1.1.jsonl");
        std::fs::write(
            &gen1,
            "{\"oc\":1,\"k\":\"user\",\"id\":\"msg_1\",\"ts\":100,\"text\":\"hi\",\"files\":0}\n",
        )
        .unwrap();
        let gen1_len = std::fs::metadata(&gen1).unwrap().len();
        let revert = Some(r#"{"messageID":"msg_none"}"#.to_string());
        let state = crate::opencode::mirror::State {
            gen: 1,
            len: gen1_len,
            seq: 10,
            ord: -1,
            msg_done: true,
            open: vec![],
            late: vec![],
            revert: revert.clone(),
            db: "/tmp/oc.db".into(),
            last_sync_ms: 0,
            building: Some(crate::opencode::mirror::BuildProgress {
                gen: 2,
                next_seq: 100,
                page_size: 2,
                last_seq: -1,
                last_ord: -1,
                last_msg_done: false,
                open: vec![],
                late: vec![],
                revert: revert.clone(),
                tmp_len: 0,
            }),
        };
        write_json(&state, Some(&mdir.join("ses_1.state")));
        std::fs::write(mdir.join("ses_1.2.jsonl.tmp"), "").unwrap();

        let src = FakeSources::new(FakeData {
            procs: vec![proc(
                100,
                1000,
                "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
            )],
            sessions: vec![SessionRow {
                id: "ses_1".into(),
                parent_id: None,
                directory: "/w/repo".into(),
                time_created: 1_000_000,
                time_updated: 1_000_000,
                time_archived: None,
                time_busy: None,
                time_idle: None,
                revert,
            }],
            messages: (100..145)
                .map(|s| user_msg(&format!("msg_{s}"), s, "hi"))
                .collect(),
            ..Default::default()
        });
        let ws = ws_with(vec![oc_pane("t1", "/w/repo", 100)]);
        let f1 = find_with("t1", &ws, &mut fresh_resolver(), Some(&cache), 2000.0, &src).unwrap();
        assert_eq!(f1.path.as_deref(), Some(gen1.to_str().unwrap()));
        assert_eq!(f1.note, None);
        assert_eq!(
            read_cache(Some(&cache)).entries["t1"].path.as_deref(),
            Some(mdir.join("ses_1.2.jsonl").to_str().unwrap())
        );
    }

    #[test]
    fn budget_exhausted_non_opencode_request_does_not_sync_pane_zero() {
        struct SlowDb {
            inner: FakeDb,
            delay_sessions_ms: u64,
            delay_session_ms: u64,
        }
        impl Db for SlowDb {
            fn sessions(&self) -> Result<Vec<SessionRow>, DbError> {
                if self.delay_sessions_ms > 0 {
                    std::thread::sleep(Duration::from_millis(self.delay_sessions_ms));
                }
                self.inner.sessions()
            }
            fn session(&self, sid: &str) -> Result<Option<SessionRow>, DbError> {
                if self.delay_session_ms > 0 {
                    std::thread::sleep(Duration::from_millis(self.delay_session_ms));
                }
                self.inner.session(sid)
            }
            fn message_seq(&self, sid: &str, msg_id: &str) -> Result<Option<i64>, DbError> {
                self.inner.message_seq(sid, msg_id)
            }
            fn messages_from(
                &self,
                sid: &str,
                min_seq: i64,
                limit: usize,
            ) -> Result<Vec<MessageRow>, DbError> {
                self.inner.messages_from(sid, min_seq, limit)
            }
            fn parts_in_seq_range(
                &self,
                sid: &str,
                lo_seq: i64,
                hi_seq: i64,
            ) -> Result<Vec<PartRow>, DbError> {
                self.inner.parts_in_seq_range(sid, lo_seq, hi_seq)
            }
            fn parts_by_keys(&self, keys: &[(String, i64)]) -> Result<Vec<PartRow>, DbError> {
                self.inner.parts_by_keys(keys)
            }
        }
        struct SlowSources {
            data: Arc<Mutex<FakeData>>,
            delay_sessions_ms: u64,
            delay_session_ms: u64,
        }
        impl Sources for SlowSources {
            fn processes(&self) -> Vec<Proc> {
                self.data.lock().unwrap().procs.clone()
            }
            fn db(&self, _db_path: &Path) -> Box<dyn Db> {
                Box::new(SlowDb {
                    inner: FakeDb(Arc::clone(&self.data)),
                    delay_sessions_ms: self.delay_sessions_ms,
                    delay_session_ms: self.delay_session_ms,
                })
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache.json");
        let mdir = crate::opencode::mirror::mirror_dir(&cache).unwrap();

        // Setup a Claude pane and an OpenCode pane.
        let claude_cfg = dir.path().join("claude_cfg");
        let claude_sessions = claude_cfg.join("sessions");
        let claude_proj = claude_cfg.join("projects").join("-w-c");
        std::fs::create_dir_all(&claude_sessions).unwrap();
        std::fs::create_dir_all(&claude_proj).unwrap();
        std::fs::write(claude_proj.join("c_ses.jsonl"), "{}\n").unwrap();
        std::fs::write(
            claude_sessions.join("200.json"),
            r#"{"pid":200,"sessionId":"c_ses","procStart":"Thu Jan  1 00:16:40 1970"}"#,
        )
        .unwrap();
        let mut ca = Agent::new("Claude", "claude", AgentStatus::Idle);
        ca.process = Some("200@1000".into());
        let cp = Pane {
            id: "hc:t_claude".into(),
            terminal_id: "t_claude".into(),
            cwd: "/w/c".into(),
            agent: Some(ca),
            label: None,
            backend: BackendKind::Hc,
            process_ids: vec![200],
        };

        let src = SlowSources {
            data: Arc::new(Mutex::new(FakeData {
                procs: vec![
                    proc(
                        100,
                        1000,
                        "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
                    ),
                    proc(
                        200,
                        1000,
                        &format!("claude CLAUDE_CONFIG_DIR={}", claude_cfg.display()),
                    ),
                ],
                sessions: vec![SessionRow {
                    id: "ses_1".into(),
                    parent_id: None,
                    directory: "/w/repo".into(),
                    time_created: 1_000_000,
                    time_updated: 1_000_000,
                    time_archived: None,
                    time_busy: None,
                    time_idle: None,
                    revert: None,
                }],
                messages: vec![user_msg("msg_1", 10, "hi")],
                ..Default::default()
            })),
            delay_sessions_ms: 3100,
            delay_session_ms: 0,
        };
        let ws = ws_with(vec![oc_pane("t1", "/w/repo", 100), cp]);
        let _ = find_with(
            "t_claude",
            &ws,
            &mut fresh_resolver(),
            Some(&cache),
            2000.0,
            &src,
        )
        .unwrap();
        assert!(
            !mdir.join("ses_1.1.jsonl").exists(),
            "pane 0 must NOT sync unconditionally when requested pane is not OpenCode and 3 s budget is spent"
        );
        assert!(crate::opencode::mirror::in_progress(&mdir, "ses_1"));

        // Requesting t2 (OpenCode) syncs t2 first even past 3 s, while t1 is deferred via mark_picked.
        let dir2 = tempfile::tempdir().unwrap();
        let cache2 = dir2.path().join("cache.json");
        let mdir2 = crate::opencode::mirror::mirror_dir(&cache2).unwrap();
        let src2 = SlowSources {
            data: Arc::new(Mutex::new(FakeData {
                procs: vec![
                    proc(
                        100,
                        1000,
                        "opencode HC_TERMINAL_ID=t1 HC_TERMINAL_SOCKET=/s.sock",
                    ),
                    proc(
                        101,
                        1001,
                        "opencode HC_TERMINAL_ID=t2 HC_TERMINAL_SOCKET=/s.sock",
                    ),
                ],
                sessions: vec![
                    SessionRow {
                        id: "ses_1".into(),
                        parent_id: None,
                        directory: "/w/r1".into(),
                        time_created: 1_000_000,
                        time_updated: 1_000_000,
                        time_archived: None,
                        time_busy: None,
                        time_idle: None,
                        revert: None,
                    },
                    SessionRow {
                        id: "ses_2".into(),
                        parent_id: None,
                        directory: "/w/r2".into(),
                        time_created: 1_001_000,
                        time_updated: 1_001_000,
                        time_archived: None,
                        time_busy: None,
                        time_idle: None,
                        revert: None,
                    },
                ],
                messages: vec![user_msg("msg_1", 10, "hi")],
                ..Default::default()
            })),
            delay_sessions_ms: 0,
            delay_session_ms: 3100,
        };
        let ws2 = ws_with(vec![
            oc_pane("t1", "/w/r1", 100),
            oc_pane("t2", "/w/r2", 101),
        ]);
        let f_t2 = find_with(
            "t2",
            &ws2,
            &mut fresh_resolver(),
            Some(&cache2),
            2000.0,
            &src2,
        )
        .unwrap();
        assert!(f_t2.path.as_deref().unwrap().contains("ses_2."));
        assert!(mdir2.join("ses_2.1.jsonl").exists());
        assert!(
            !mdir2.join("ses_1.1.jsonl").exists(),
            "t1 must be deferred after 3 s budget"
        );
        assert!(crate::opencode::mirror::in_progress(&mdir2, "ses_1"));
    }
}
