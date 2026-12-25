//! Windows process source on the `sysinfo` crate: pid, parent, start time (whole seconds, as `ps lstart`), the
//! command line and the environment (sysinfo reads it from the process; empty where access is denied), in the shape
//! `ps -E` prints, so [`super::agent_process`] works the same as on unix.
//!
//! Restart Manager verifies individual log owners for resumed Codex sessions.

use super::{Proc, ProcessSource};
use chrono::{DateTime, Utc};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

pub struct WindowsProcessSource;

impl ProcessSource for WindowsProcessSource {
    // TODO(windows): `ps -x` lists this user's processes only; sysinfo lists every process it can open. Another
    // user's environment cannot be read, so such a process carries no pane env and never matches a TUI pane.
    fn processes(&self) -> Vec<Proc> {
        let mut sys = System::new();
        let kind = ProcessRefreshKind::new().with_cmd(UpdateKind::Always).with_environ(UpdateKind::Always);
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        let join = |v: &[std::ffi::OsString]| v.iter().map(|s| s.to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ");
        sys.processes()
            .values()
            .filter_map(|p| {
                let start = DateTime::<Utc>::from_timestamp(p.start_time() as i64, 0)?;
                let argv: Vec<String> = p.cmd().iter().map(|s| s.to_string_lossy().into_owned()).collect();
                let cmd = argv.join(" ");
                let env = join(p.environ());
                let line = if env.is_empty() { cmd } else { format!("{cmd} {env}") };
                Some(Proc { pid: p.pid().as_u32() as i32, ppid: p.parent().map_or(0, |q| q.as_u32() as i32), start, line, argv })
            })
            .collect()
    }

    // No general handle enumeration. The lookup below needs a candidate filename.
    fn open_files(&self, _pids: &[i32]) -> Vec<String> {
        Vec::new()
    }
}

// Bound the day scan and expensive OS queries. Only logs updated since
// the agent started can be active. Refuse an ambiguous or incomplete lookup.
pub(super) fn resumed_rollout(dir: &str, cwd: &str, agent: &Proc) -> Option<String> {
    let now = Utc::now();
    let paths = super::codex_candidates_matching(dir, cwd, now - chrono::Duration::days(7), now, |path| {
        super::mtime(path).is_some_and(|mtime| DateTime::<Utc>::from(mtime).timestamp() >= agent.start.timestamp())
    });
    if paths.len() > 8 {
        return None;
    }
    let mut hit = None;
    for path in paths {
        if holds_file(&path, agent)? {
            if hit.is_some() {
                return None;
            }
            hit = Some(path);
        }
    }
    hit
}

fn holds_file(path: &str, agent: &Proc) -> Option<bool> {
    use std::ptr::null;
    use windows_sys::Win32::System::RestartManager::*;

    struct Session(u32);
    impl Drop for Session {
        fn drop(&mut self) {
            // SAFETY: only a successful start creates a Session, which owns the handle.
            unsafe { RmEndSession(self.0); }
        }
    }
    let file: Vec<u16> = path.replace('/', "\\").encode_utf16().chain([0]).collect();
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    let mut handle = 0;
    // SAFETY: key includes space for the NUL. The filename and output
    // buffer remain live for the calls. No process is stopped or restarted.
    unsafe {
        if RmStartSession(&mut handle, 0, key.as_mut_ptr()) != 0 {
            return None;
        }
        let session = Session(handle);
        if RmRegisterResources(session.0, 1, &file.as_ptr(), 0, null(), 0, null()) != 0 {
            return None;
        }
        let mut list: [RM_PROCESS_INFO; 16] = std::mem::zeroed();
        let mut count = list.len() as u32;
        let (mut needed, mut reasons) = (0, 0);
        if RmGetList(session.0, &mut needed, &mut count, list.as_mut_ptr(), &mut reasons) != 0 {
            return None;
        }
        Some(list[..count as usize].iter().any(|info| {
            let start = info.Process.ProcessStartTime;
            let ticks = ((start.dwHighDateTime as u64) << 32) | start.dwLowDateTime as u64;
            info.Process.dwProcessId == agent.pid as u32
                && (ticks / 10_000_000) as i64 - 11_644_473_600 == agent.start.timestamp()
        }))
    }
}
