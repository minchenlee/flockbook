//! `statusline`: Flockbook's status line wrapper in Claude Code's settings, for people who use the mod without the
//! Mac app (Linux, or a Mac without it). Claude Code reports what is left of its limits only to its status line
//! command, so the `quota` line for Claude Code needs the wrapper there. Same layout and rules as the Mac app's
//! wrapper on another host (Swift: `RemoteStatusLine` in RemoteHooks.swift, `ClaudeStatusLineSetting`):
//!
//! - the wrapper `~/.config/flockbook/statusline/flockbook-statusline` (POSIX sh, `statusline.sh`, mode 700);
//! - it saves what Claude Code gives it in `~/.config/flockbook/statusline/lines` and runs the person's own
//!   statusLine command (kept there as `.original-command`, with the whole line in `.original`) with the same
//!   input, so Claude Code shows what it showed before;
//! - Claude Code's settings file changes only on the person's click: a backup next to it first
//!   (`settings.json.flockbook-statusline-<time>.bak`, the first and the newest 4 kept), read again right before
//!   the write, written whole with the old mode, a linked file refused. Off puts their line back.

use crate::status;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const SCRIPT: &str = include_str!("statusline.sh");
pub const WRAPPER_NAME: &str = "flockbook-statusline";
const BACKUPS: &str = "flockbook-statusline";
const KEPT_BACKUPS: usize = 5;
const MAX_SETTINGS: u64 = 4 << 20;

/// Where the wrapper, its folder and Claude Code's settings are.
#[derive(Clone, Debug, PartialEq)]
pub struct Paths {
    pub settings: PathBuf,
    pub wrapper: PathBuf,
    pub dir: PathBuf,
}

impl Paths {
    pub fn of(env: &HashMap<String, String>) -> Paths {
        let home = PathBuf::from(herdr_core::hc::session::home_dir(env));
        let base = home.join(".config/flockbook/statusline");
        Paths { settings: status::default_settings(env), wrapper: base.join(WRAPPER_NAME), dir: base.join("lines") }
    }
    /// The statusLine command: the wrapper and the folder, each in single quotes.
    pub fn command(&self) -> String {
        format!("{} --dir {}", quoted(&self.wrapper.to_string_lossy()), quoted(&self.dir.to_string_lossy()))
    }
    fn original(&self) -> PathBuf {
        self.dir.join(".original")
    }
    fn original_command(&self) -> PathBuf {
        self.dir.join(".original-command")
    }
}

/// `s` between single quotes for a POSIX shell (a `'` written `'\''`).
pub fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The wrapper path and the folder of a command `Paths::command` made; None for another shape.
fn parts(command: &str) -> Option<(String, String)> {
    let words = status::shell_words(command);
    (words.len() == 3 && words[1] == "--dir").then(|| (words[0].clone(), words[2].clone()))
}

fn command_of(line: Option<&Value>) -> Option<&str> {
    line?.get("command")?.as_str()
}

fn is_ours(line: Option<&Value>, command: &str) -> bool {
    command_of(line) == Some(command)
}

/// An older copy's command: another wrapper path named like ours, with the same folder.
fn is_moved(line: Option<&Value>, command: &str) -> bool {
    let Some(c) = command_of(line).filter(|c| *c != command) else { return false };
    match (parts(command), parts(c)) {
        (Some(ours), Some(theirs)) => theirs.1 == ours.1 && theirs.0.ends_with(&format!("/{WRAPPER_NAME}")),
        _ => false,
    }
}

/// "on", "moved", "replaced" (ours was on and the person set another line since), "elsewhere" (another
/// Flockbook's wrapper is in: the Mac app's; Claude Code's usage is read through it already) or "off".
pub fn state_of(settings: &Map<String, Value>, command: &str, was_on: bool) -> &'static str {
    let line = settings.get("statusLine");
    if is_ours(line, command) {
        "on"
    } else if is_moved(line, command) {
        "moved"
    } else if command_of(line).is_some_and(|c| c.contains(WRAPPER_NAME)) {
        "elsewhere"
    } else if was_on {
        "replaced"
    } else {
        "off"
    }
}

/// A JSON object: Claude Code's settings, or a statusLine in them.
pub type Obj = Map<String, Value>;

/// `settings` with ours in, and the person's line to keep (None: none, or ours is in already).
pub fn enabling(settings: &Obj, command: &str) -> Result<(Obj, Option<Obj>), String> {
    let old = settings.get("statusLine");
    if is_ours(old, command) {
        return Ok((settings.clone(), None));
    }
    let mut s = settings.clone();
    if is_moved(old, command) {
        let mut line = old.and_then(Value::as_object).cloned().unwrap_or_default();
        line.insert("command".into(), json!(command));
        s.insert("statusLine".into(), Value::Object(line));
        return Ok((s, None));
    }
    if let Some(c) = command_of(old).filter(|c| c.contains(WRAPPER_NAME)) {
        return Err(format!("Claude Code's status line runs another copy of Flockbook ({c}); turn it off there first, or set your own with /statusline"));
    }
    let theirs = match old {
        None | Some(Value::Null) => None,
        Some(Value::Object(o)) => Some(o.clone()),
        Some(_) => return Err("\"statusLine\" in Claude Code's settings is not an object; change it by hand".into()),
    };
    let mut line = theirs.clone().unwrap_or_default();
    line.insert("type".into(), json!("command"));
    line.insert("command".into(), json!(command));
    s.insert("statusLine".into(), Value::Object(line));
    Ok((s, theirs))
}

/// `settings` without ours: the person's line back (with the padding and refresh they set meanwhile), or none.
pub fn disabling(settings: &Map<String, Value>, original: Option<&Map<String, Value>>) -> Map<String, Value> {
    let mut s = settings.clone();
    match original {
        Some(o) => {
            let mut back = o.clone();
            if let Some(now) = settings.get("statusLine").and_then(Value::as_object) {
                for (k, v) in now.iter().filter(|(k, _)| *k != "type" && *k != "command") {
                    back.insert(k.clone(), v.clone());
                }
            }
            s.insert("statusLine".into(), Value::Object(back));
        }
        None => {
            s.remove("statusLine");
        }
    }
    s
}

/// The person's own command in a kept line: a command line that is not a Flockbook wrapper.
fn own_command(line: Option<&Map<String, Value>>) -> Option<String> {
    let o = line?;
    if o.get("type").and_then(Value::as_str).unwrap_or("command") != "command" {
        return None;
    }
    let c = o.get("command")?.as_str()?;
    (!c.trim().is_empty() && !c.contains(WRAPPER_NAME)).then(|| c.to_string())
}

/// The settings file's bytes and mode; None when there is none. Err: a link, not a file, too big.
fn read_settings(path: &Path) -> Result<Option<(Vec<u8>, u32)>, String> {
    let m = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    if m.file_type().is_symlink() {
        return Err("Claude Code's settings file is a link; change it by hand".into());
    }
    if !m.is_file() {
        return Err("Claude Code's settings file is not a regular file".into());
    }
    if m.len() > MAX_SETTINGS {
        return Err("Claude Code's settings file is over 4 MB".into());
    }
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some((data, mode_of(&m))))
}

#[cfg(unix)]
fn mode_of(m: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    m.permissions().mode() & 0o7777
}
#[cfg(not(unix))]
fn mode_of(_m: &std::fs::Metadata) -> u32 {
    0o600
}

fn parse(data: Option<&[u8]>) -> Result<Map<String, Value>, String> {
    match data {
        None => Ok(Map::new()),
        Some(d) if d.iter().all(u8::is_ascii_whitespace) => Ok(Map::new()),
        Some(d) => match serde_json::from_slice::<Value>(d) {
            Ok(Value::Object(o)) => Ok(o),
            _ => Err("Claude Code's settings file is not a JSON object; fix it first".into()),
        },
    }
}

/// Written whole: a temp file next to `to`, then renamed over it, with `mode`.
fn write_file(to: &Path, data: &[u8], mode: u32) -> Result<(), String> {
    let dir = to.parent().ok_or("no folder")?;
    make_dir(dir, 0o700)?;
    let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let tmp = dir.join(format!(".tmp.{}.{nanos:08x}", std::process::id()));
    let r = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(mode);
        }
        o.open(&tmp)?.write_all(data)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode))?;
        }
        std::fs::rename(&tmp, to)
    })();
    if let Err(e) = r {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{}: {e}", to.display()));
    }
    Ok(())
}

fn make_dir(dir: &Path, mode: u32) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(mode).create(dir).map_err(|e| format!("{}: {e}", dir.display()))
    }
    #[cfg(not(unix))]
    {
        let _ = mode;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))
    }
}

/// The kept `.original`: (`on`, the line). None: nothing kept.
fn kept(paths: &Paths) -> Option<(bool, Option<Map<String, Value>>)> {
    let d = std::fs::read(paths.original()).ok()?;
    let o: Value = serde_json::from_slice(&d).ok()?;
    let line = o.get("statusLine")?;
    Some((o.get("on").and_then(Value::as_bool) == Some(true), line.as_object().cloned()))
}

fn save_kept(paths: &Paths, line: Option<&Map<String, Value>>, on: bool) -> Result<(), String> {
    // The command first: the wrapper reads it.
    write_file(&paths.original_command(), own_command(line).unwrap_or_default().as_bytes(), 0o600)?;
    let o = json!({"on": on, "statusLine": line.map(|l| Value::Object(l.clone())).unwrap_or(Value::Null)});
    write_file(&paths.original(), o.to_string().as_bytes(), 0o600)
}

fn forget_kept(paths: &Paths) {
    let _ = std::fs::remove_file(paths.original());
    let _ = std::fs::remove_file(paths.original_command());
}

/// The state now (read only).
pub fn state(paths: &Paths) -> Result<&'static str, String> {
    let s = parse(read_settings(&paths.settings)?.as_ref().map(|(d, _)| d.as_slice()))?;
    Ok(state_of(&s, &paths.command(), kept(paths).is_some_and(|k| k.0)))
}

/// `settings.json.flockbook-statusline-<time>.bak` (`-2`, `-3`… when taken); the first and the newest kept.
fn backup(paths: &Paths, data: &[u8], mode: u32, now: SystemTime) -> Result<PathBuf, String> {
    let dir = paths.settings.parent().ok_or("no folder")?;
    let name = paths.settings.file_name().and_then(|n| n.to_str()).unwrap_or("settings.json");
    let stamp = chrono::DateTime::<chrono::Local>::from(now).format("%Y%m%d-%H%M%S").to_string();
    let base = format!("{name}.{BACKUPS}-{stamp}");
    let mut b = dir.join(format!("{base}.bak"));
    let mut n = 2;
    while std::fs::symlink_metadata(&b).is_ok() {
        b = dir.join(format!("{base}-{n}.bak"));
        n += 1;
    }
    write_file(&b, data, mode)?;
    prune(dir, name, &b);
    Ok(b)
}

fn prune(dir: &Path, name: &str, keeping: &Path) {
    let prefix = format!("{name}.{BACKUPS}-");
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut baks: Vec<String> = rd
        .filter_map(|e| e.ok()?.file_name().to_str().map(String::from))
        .filter(|n| n.starts_with(&prefix) && n.ends_with(".bak") && Some(n.as_str()) != keeping.file_name().and_then(|k| k.to_str()))
        .collect();
    // By the time in the name, then the number after it.
    let key = |n: &str| {
        let rest = &n[prefix.len()..n.len() - 4];
        let (t, k) = rest.split_at(rest.len().min(15));
        (t.to_string(), k.trim_start_matches('-').parse::<u32>().unwrap_or(1))
    };
    baks.sort_by_key(|n| key(n));
    if baks.len() < KEPT_BACKUPS {
        return;
    }
    let drop = baks.len() + 1 - KEPT_BACKUPS;
    for n in baks.iter().skip(1).take(drop) {
        let _ = std::fs::remove_file(dir.join(n));
    }
}

/// Rewrites the settings file with `change` (None: nothing to write). The file is read again right before the
/// write and left alone when it changed since. Returns the backup (None: no file before, or nothing written).
fn rewrite(
    paths: &Paths,
    now: SystemTime,
    before_write: impl FnOnce() -> Result<(), String>,
    change: impl FnOnce(&Map<String, Value>) -> Result<Option<Map<String, Value>>, String>,
) -> Result<Option<PathBuf>, String> {
    let first = read_settings(&paths.settings)?;
    let Some(new) = change(&parse(first.as_ref().map(|(d, _)| d.as_slice()))?)? else { return Ok(None) };
    let mut data = serde_json::to_vec_pretty(&Value::Object(new)).map_err(|e| e.to_string())?;
    data.push(b'\n');
    before_write()?;
    if read_settings(&paths.settings)? != first {
        return Err("Claude Code's settings file changed meanwhile; try again".into());
    }
    let (b, mode) = match &first {
        Some((old, mode)) => (Some(backup(paths, old, *mode, now)?), *mode),
        None => (None, 0o600),
    };
    write_file(&paths.settings, &data, mode)?;
    Ok(b)
}

/// On: the wrapper written, then ours in Claude Code's settings in place of the person's line (kept for the
/// wrapper and for Off). Returns the backup of the settings file.
pub fn turn_on(paths: &Paths, now: SystemTime) -> Result<Option<PathBuf>, String> {
    if !cfg!(unix) {
        return Err("The status line wrapper needs a POSIX shell; this system has none".into());
    }
    write_file(&paths.wrapper, SCRIPT.as_bytes(), 0o700)?;
    make_dir(&paths.dir, 0o700)?;
    let command = paths.command();
    let before = kept(paths);
    let mut keep: Option<Option<Map<String, Value>>> = None;
    let r = rewrite(
        paths,
        now,
        || Ok(()),
        |old| {
            if is_ours(old.get("statusLine"), &command) {
                return Ok(None);
            }
            let moved = is_moved(old.get("statusLine"), &command);
            let (new, theirs) = enabling(old, &command)?;
            if !moved {
                // The wrapper finds the person's command from the moment ours is in.
                save_kept(paths, theirs.as_ref(), false)?;
                keep = Some(theirs);
            }
            Ok(Some(new))
        },
    );
    match r {
        Ok(b) => {
            match (&keep, &before) {
                (Some(line), _) => save_kept(paths, line.as_ref(), true)?,
                (None, Some((_, line))) => save_kept(paths, line.as_ref(), true)?,
                (None, None) => {}
            }
            Ok(b)
        }
        Err(e) => {
            if keep.is_some() {
                match &before {
                    Some((on, line)) => {
                        let _ = save_kept(paths, line.as_ref(), *on);
                    }
                    None => forget_kept(paths),
                }
            }
            Err(e)
        }
    }
}

/// Off: the person's line back (or no statusLine when they had none). Ours not in: only the kept note goes.
pub fn turn_off(paths: &Paths, now: SystemTime) -> Result<Option<PathBuf>, String> {
    let command = paths.command();
    let before = kept(paths);
    let b = rewrite(
        paths,
        now,
        || Ok(()),
        |old| {
            let line = old.get("statusLine");
            if !is_ours(line, &command) && !is_moved(line, &command) {
                return Ok(None);
            }
            let Some((_, original)) = &before else {
                return Err("Flockbook's copy of your own status line is gone, so it cannot be put back; set it again with /statusline in Claude Code".into());
            };
            Ok(Some(disabling(old, original.as_ref())))
        },
    )?;
    forget_kept(paths);
    Ok(b)
}

/// `statusline [state|on|off]`: one `statusline` line (the state after it, the files).
pub fn run(env: &HashMap<String, String>, what: &str, now: SystemTime) -> Result<Value, (&'static str, String)> {
    let paths = Paths::of(env);
    let backup = match what {
        "state" | "" => None,
        "on" => turn_on(&paths, now).map_err(|e| ("statusline", e))?,
        "off" => turn_off(&paths, now).map_err(|e| ("statusline", e))?,
        _ => return Err(("usage", "statusline takes state, on or off".into())),
    };
    let st = state(&paths).map_err(|e| ("statusline", e))?;
    Ok(json!({"type": "statusline", "state": st, "settings": paths.settings.to_str(), "wrapper": paths.wrapper.to_str(),
        "dir": paths.dir.to_str(), "backup": backup.as_deref().and_then(Path::to_str)}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn commands_and_states() {
        let p = Paths { settings: "/h/.claude/settings.json".into(), wrapper: "/h/.config/flockbook/statusline/flockbook-statusline".into(), dir: "/h/.config/flockbook/statusline/lines".into() };
        let c = p.command();
        assert_eq!(c, "'/h/.config/flockbook/statusline/flockbook-statusline' --dir '/h/.config/flockbook/statusline/lines'");
        assert_eq!(quoted("it's"), "'it'\\''s'");
        assert_eq!(state_of(&obj(json!({"statusLine": {"type": "command", "command": c}})), &c, false), "on");
        assert_eq!(state_of(&obj(json!({"statusLine": {"command": "'/old/flockbook-statusline' --dir '/h/.config/flockbook/statusline/lines'"}})), &c, false), "moved");
        assert_eq!(state_of(&obj(json!({"statusLine": {"command": "'/Applications/Flockbook.app/Contents/MacOS/flockbook-statusline' --dir '/x'"}})), &c, false), "elsewhere");
        assert_eq!(state_of(&obj(json!({"statusLine": {"command": "my-line"}})), &c, true), "replaced");
        assert_eq!(state_of(&obj(json!({})), &c, false), "off");
    }

    #[test]
    fn on_keeps_their_line_and_off_puts_it_back() {
        let c = "'/w/flockbook-statusline' --dir '/d'";
        let s = obj(json!({"model": "x", "statusLine": {"type": "command", "command": "ccline", "padding": 0}}));
        let (on, theirs) = enabling(&s, c).unwrap();
        assert_eq!(on["statusLine"], json!({"type": "command", "command": c, "padding": 0}));
        assert_eq!(theirs.as_ref().map(|t| t["command"].clone()), Some(json!("ccline")));
        let mut changed = on.clone();
        changed["statusLine"]["padding"] = json!(2);
        let off = disabling(&changed, theirs.as_ref());
        assert_eq!(off["statusLine"], json!({"type": "command", "command": "ccline", "padding": 2}), "their padding change stays");
        assert_eq!(off["model"], json!("x"));
        let (on, theirs) = enabling(&obj(json!({})), c).unwrap();
        assert!(theirs.is_none());
        assert!(!disabling(&on, None).contains_key("statusLine"), "none before: none after");
        assert!(enabling(&obj(json!({"statusLine": {"command": "'/Applications/F.app/flockbook-statusline' --dir '/x'"}})), c).is_err(), "the Mac app's is in");
        assert!(enabling(&obj(json!({"statusLine": "text"})), c).is_err());
        assert_eq!(own_command(theirs.as_ref()), None);
        assert_eq!(own_command(Some(&obj(json!({"command": "ccline"})))), Some("ccline".into()));
    }
}
