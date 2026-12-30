//! The commands; returns the whole answer as text.
//!
//!   flockbook-modfeed version
//!   flockbook-modfeed feed   --terminal <addr> [--cursor <c>] [--cache <file>]
//!   flockbook-modfeed feed   --terminal <addr> --before <start> --path <log>   (older rows; no cache change)
//!   flockbook-modfeed feed   --terminal <addr> --after <start> [--until <end>] --path <log>   (newer rows from start; no cache change)
//!   flockbook-modfeed status --terminal <addr> [--cache <file>]
//!   flockbook-modfeed card   --terminal <addr> [--all] [--answers <json>] [--cache <file>]   (--all: load every question; sends keys;
//!                            --answers: the answers so far, for the `blocked` line)
//!   flockbook-modfeed approve --terminal <addr> --request <id> --allow|--deny [--cache <file>]
//!   flockbook-modfeed answer --terminal <addr> --request <id> --answers <json> [--cache <file>]
//!   flockbook-modfeed queue  --terminal <addr> [--cache <file>]   (the agent's own queue: one `queued` line; read only)
//!   flockbook-modfeed glance [--cache <file>]   (every agent on this machine: one `glance` line each; read only)
//!   flockbook-modfeed summary --terminal <addr> [--cache <file>]   (two lines by the agent's small model; only with summaries on)
//!   flockbook-modfeed paste-image --dir <folder>   (copied files, else the clipboard's image as a PNG there; path null when none)
//!   flockbook-modfeed picture --log <file> --pic <json> --dir <folder> (--box <w>x<h> | --view | --full)   (one row
//!                            picture as a file: a PNG thumbnail that fits the box, the viewer's size (2048), or the
//!                            picture as it is; one `picture` line)
//!   flockbook-modfeed resources --terminal <addr> [--since <cursor>]   (what the agent pointed to: one `res` line each; read only)
//!   flockbook-modfeed search --terminal <addr> --q <text> [--before <offset> --path <log>] [--bytes <n>] [--limit <n>]
//!                            (messages that hold the text, newest first, one part per call; read only)
//!   flockbook-modfeed open-check --path <file>   (the real file a doc opens, links followed; one `openable` line; read only)
//!   flockbook-modfeed send   --terminal <addr> --text <s> [--file <path>]... [--expect-kind <k>] [--expect-path <log>]
//!   flockbook-modfeed helper install --machine <m> --sha256 <hex>   (the helper on another machine; after the user's yes)
//!   flockbook-modfeed helper remove --machine <m>
//!   flockbook-modfeed statusline [state|on|off]   (Flockbook's status line wrapper in Claude Code's settings, for its
//!                            usage; on/off only on the person's click; one `statusline` line)
//!   flockbook-modfeed update-check --home <herdr-app home> [--dismiss <version>]   (a newer release? once a day)
//!
//! Every command takes `--home <herdr-app home>` (the mod passes it): its flockbook/config.json has the
//! settings the helper follows. Without it, the folder this helper is in when that is <home>/flockbook/bin.
//!
//! A terminal `m/tN` on another machine: the command runs there, in the helper there (`remote`). Rust only.

use crate::protocol::{JsonLines, PROTOCOL_VERSION, SIDECAR_VERSION};
use crate::{cards, config, feed, glance, histindex, history, locate, paste, phone, prstatus, queue, quota, remote, status, statusline, summary, update};
use herdr_core::hc::{HcClient, HcSession};
use herdr_core::PaneScreen;
use herdr_core::resolver::SessionResolver;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

struct Run {
    t0: Instant,
    out: JsonLines,
}

impl Run {
    fn finish(mut self, ok: bool) -> String {
        let ms = self.t0.elapsed().as_millis() as i64;
        self.out.emit_value(json!({"type": "end", "ok": ok, "ms": ms}));
        self.out.text()
    }
    /// The end line with more fields (`resources`: `cursor`, `full`).
    fn finish_with(mut self, extra: serde_json::Value) -> String {
        let ms = self.t0.elapsed().as_millis() as i64;
        let mut end = json!({"type": "end", "ok": true, "ms": ms});
        if let (Some(e), Some(x)) = (end.as_object_mut(), extra.as_object()) {
            e.extend(x.clone());
        }
        self.out.emit_value(end);
        self.out.text()
    }
    fn fail(mut self, code: &str, message: &str) -> String {
        self.out.emit_value(json!({"type": "error", "code": code, "message": message}));
        self.finish(false)
    }
}

/// Where a search text is (the value after `--q`, `search` only): never taken for an option, so "find --before"
/// is a text. Other commands parse as before (a `send` text that says "--q" must not hide `--expect-kind`).
fn text_slot(cmd: &str, args: &[String]) -> Option<usize> {
    if cmd != "search" {
        return None;
    }
    args.iter().position(|a| a == "--q").map(|i| i + 1)
}

/// The value after the first `name` that is not at `text`.
fn opt_in(args: &[String], name: &str, text: Option<usize>) -> Option<String> {
    let i = args.iter().enumerate().position(|(j, a)| a == name && Some(j) != text)?;
    args.get(i + 1).cloned()
}

/// `flockbook-modfeed --help`: plain text for a person.
pub const HELP: &str = "\
flockbook-modfeed: the helper of Flockbook for the Herdr app.

For you:
  install      Install or update the Flockbook layout, mod, themes, keys and helper (install --help)
  uninstall    Remove Flockbook from the herdr-app home (uninstall --help)
  --version    Print the Flockbook version
  --help       This text

For the mod (JSON Lines on stdout, docs/protocol.md in the mod folder):
  version, feed, status, card, approve, answer, send, paste-image, helper, update-check, queue,
  phone, commands, glance, summary, summary-models, summary-usage, resources, open-check, search,
  picture, interrupt, serve
";

pub fn run(argv: &[String]) -> String {
    let cmd = argv.first().cloned().unwrap_or_default();
    let args: Vec<String> = argv.iter().skip(1).cloned().collect();
    let text = text_slot(&cmd, &args);
    let opt = |name: &str| opt_in(&args, name, text);
    let has = |name: &str| args.iter().any(|a| a == name);
    // The mod puts --home last; the last one counts, so a text that says "--home" is not taken for it.
    let home = || args.iter().rposition(|a| a == "--home").and_then(|i| args.get(i + 1).cloned());
    let mut r = Run { t0: Instant::now(), out: JsonLines::new() };
    r.out.emit_value(json!({"type": "header", "protocol": PROTOCOL_VERSION, "sidecar": SIDECAR_VERSION, "cmd": cmd}));
    match cmd.as_str() {
        "version" => {
            r.out.emit_value(json!({"type": "version", "commands": ["version", "feed", "status", "card", "approve", "answer", "send", "paste-image", "helper", "update-check", "queue", "phone", "commands", "glance", "summary", "summary-models", "summary-usage", "resources", "open-check", "search", "picture", "quota", "history", "history-show", "pr-status", "statusline", "interrupt", "seen"], "release": update::release()}));
            r.finish(true)
        }
        "open-check" => {
            let Some(path) = opt("--path") else { return r.fail("usage", "open-check needs --path <file>") };
            match crate::resources::openable(Path::new(&path)) {
                // A real path that is not UTF-8 (Linux): the path sent would not be the one checked; do not open.
                Ok(real) => match real.to_str() {
                    Some(p) => r.out.emit_value(json!({"type": "openable", "ok": true, "path": p})),
                    None => r.out.emit_value(json!({"type": "openable", "ok": false, "why": "The file name is not plain text."})),
                },
                Err(why) => r.out.emit_value(json!({"type": "openable", "ok": false, "why": why})),
            }
            r.finish(true)
        }
        "picture" => {
            let (Some(log), Some(pic), Some(dir)) = (opt("--log"), opt("--pic"), opt("--dir")) else {
                return r.fail("usage", "picture needs --log <file>, --pic <json> and --dir <folder>");
            };
            let Some(re) = serde_json::from_str::<serde_json::Value>(&pic).ok().as_ref().and_then(crate::picture::pic_ref) else {
                return r.fail("usage", "picture: --pic is not a row picture");
            };
            let full = has("--full");
            let view = has("--view");
            let (bw, bh) = match opt("--box").as_deref().and_then(|b| b.split_once('x')).and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))) {
                Some(b) => b,
                None if full || view => (0, 0),
                None => return r.fail("usage", "picture needs --box <w>x<h>, --view or --full"),
            };
            let made = if view && !full {
                crate::picture::make_view(&re, Path::new(&log), Path::new(&dir))
            } else {
                crate::picture::make(&re, Path::new(&log), bw, bh, full, Path::new(&dir))
            };
            match made {
                Ok(m) => r.out.emit_value(json!({"type": "picture", "ok": true, "path": m.path.to_string_lossy(), "width": m.width, "height": m.height})),
                Err(why) => r.out.emit_value(json!({"type": "picture", "ok": false, "why": why})),
            }
            r.finish(true)
        }
        "paste-image" => {
            let Some(dir) = opt("--dir") else { return r.fail("usage", "paste-image needs --dir <folder>") };
            let png = match paste::clipboard() {
                paste::Clip::Files(paths) => {
                    // Finder or a file manager: attach these. `image` stays for a mod that reads only that line.
                    r.out.emit_value(json!({"type": "files", "paths": paths}));
                    r.out.emit_value(json!({"type": "image", "path": null}));
                    return r.finish(true);
                }
                paste::Clip::Image(png) => png,
                paste::Clip::Nothing => {
                    r.out.emit_value(json!({"type": "image", "path": null}));
                    return r.finish(true);
                }
            };
            match paste::save(&png, Path::new(&dir), SystemTime::now()) {
                Ok(p) => {
                    r.out.emit_value(json!({"type": "image", "path": p}));
                    r.finish(true)
                }
                Err(e) => r.fail("write", &format!("cannot save the image: {e}")),
            }
        }
        "update-check" => {
            let dir = config::dir(home().as_deref());
            let now = SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            r.out.emit_value(update::check(dir.as_deref(), now, opt("--dismiss").as_deref()));
            r.finish(true)
        }
        "phone" => {
            let dir = config::dir(home().as_deref());
            let cfg = config::load(dir.as_deref());
            let env = phone::Env::from_process();
            let done = match args.first().map(String::as_str) {
                Some("status") => Ok(()),
                Some("on") => phone::on(&env, &cfg),
                Some("off") => phone::off(&env),
                _ => return r.fail("usage", "phone needs status, on or off"),
            };
            r.out.emit_value(phone::status(&env, &cfg, dir.as_deref()));
            match done {
                Ok(()) => r.finish(true),
                Err((code, message)) => r.fail(code, &message),
            }
        }
        "helper" => {
            let (Some(what), Some(machine)) = (args.first().cloned(), opt("--machine")) else {
                return r.fail("usage", "helper needs install or remove, and --machine <m>");
            };
            if config::load(config::dir(home().as_deref()).as_deref()).remote_never {
                return r.fail("remote-off", config::REMOTE_OFF);
            }
            let session = HcSession::resolve_env();
            if !session.is_available() {
                return r.fail("no-core", "herdr-core is not running");
            }
            let client = HcClient::new(session, 8, 22);
            let cache = opt("--cache").map(PathBuf::from);
            let done = match (what.as_str(), opt("--sha256")) {
                ("install", Some(sha)) => remote::install(&client, &mut r.out, &machine, &sha, cache.as_deref()),
                ("remove", _) => remote::remove(&client, &mut r.out, &machine, cache.as_deref()),
                _ => return r.fail("usage", "helper install needs --sha256 <hex> (the one the user said yes to)"),
            };
            match done {
                Ok(()) => r.finish(true),
                Err((code, message)) => r.fail(code, &message),
            }
        }
        "history" | "history-show" => {
            // The conversations Claude Code and Codex kept on this computer. Files are only read.
            let dir = config::dir(home().as_deref());
            if !config::load(dir.as_deref()).history {
                if let Some(d) = &dir {
                    histindex::forget(d);
                }
                return r.fail("history-off", history::HISTORY_OFF);
            }
            let env = herdr_core::hc::session::process_env();
            if cmd == "history" && has("--index") {
                // Started by a `history` that found logs not in the index (`histindex::start`); nobody reads the answer.
                if let Some(d) = &dir {
                    history::index(&env, d);
                }
                return r.finish(true);
            }
            if cmd == "history" {
                let limit = opt("--limit").and_then(|l| l.parse().ok()).unwrap_or(history::DEFAULT_LIMIT);
                let part = opt("--scan").and_then(|n| n.parse::<usize>().ok()).map(|n| (opt("--from").and_then(|f| f.parse().ok()).unwrap_or(0), n.max(1)));
                let behind = history::run(&env, dir.as_deref(), opt("--folder").as_deref(), opt("--agent").as_deref(), limit, opt("--query").as_deref().filter(|q| !q.trim().is_empty()), part, &mut r.out);
                if let Some(d) = dir.as_deref().filter(|_| behind) {
                    histindex::start(d);
                }
                return r.finish(true);
            }
            let Some(path) = opt("--path") else { return r.fail("usage", "history-show needs --path <log>") };
            match history::show(&env, dir.as_deref(), Path::new(&path), opt("--query").as_deref().filter(|q| !q.trim().is_empty()), &mut r.out) {
                Ok(()) => r.finish(true),
                Err(why) => r.fail("read", why),
            }
        }
        "pr-status" => {
            // One pull request's checks and reviews, read by the person's own `gh`. Nothing is written or stored.
            if !config::load(config::dir(home().as_deref()).as_deref()).pr_status {
                return r.fail("pr-status-off", prstatus::PR_STATUS_OFF);
            }
            let Some(url) = opt("--url") else { return r.fail("usage", "pr-status needs --url <pull request>") };
            if prstatus::parse_url(&url).is_none() {
                return r.fail("bad-url", "Not a GitHub pull request address.");
            }
            // The agent on another machine: the helper there asks its own `gh` (the login that agent works with).
            if let Some(terminal) = opt("--terminal") {
                if let Ok(Some((machine, there))) = remote::split(&terminal) {
                    if config::load(config::dir(home().as_deref()).as_deref()).remote_never {
                        return r.fail("remote-off", config::REMOTE_OFF);
                    }
                    let session = HcSession::resolve_env();
                    if !session.is_available() {
                        return r.fail("no-core", "herdr-core is not running");
                    }
                    let client = HcClient::new(session, 8, 22);
                    return remote::forward(&client, &cmd, &args, &machine, &there, opt("--cache").map(PathBuf::from).as_deref());
                }
            }
            match prstatus::run(&url) {
                Ok(line) => {
                    r.out.emit_value(line);
                    r.finish(true)
                }
                Err((code, message)) => r.fail(code, &message),
            }
        }
        "quota" => {
            // How much of each subscription is left, from files the agents wrote. Nothing is sent or asked anywhere.
            if !config::load(config::dir(home().as_deref()).as_deref()).quota {
                return r.fail("quota-off", quota::QUOTA_OFF);
            }
            quota::run(&herdr_core::hc::session::process_env(), &mut r.out, SystemTime::now());
            r.finish(true)
        }
        "statusline" => {
            // Flockbook's status line wrapper in Claude Code's settings (the mod's "Turn on", for Claude Code's usage).
            // `state` only reads; `on` and `off` change the settings file, on the person's click.
            let what = args.first().filter(|a| !a.starts_with("--")).cloned().unwrap_or_default();
            match statusline::run(&herdr_core::hc::session::process_env(), &what, SystemTime::now()) {
                Ok(line) => {
                    r.out.emit_value(line);
                    r.finish(true)
                }
                Err((code, message)) => r.fail(code, &message),
            }
        }
        "summary-usage" => {
            // How many times a model ran for a summary, and how much text went and came. Reads a count; nothing is sent.
            let since: Vec<i64> = args.iter().enumerate().filter(|(_, a)| *a == "--since").filter_map(|(i, _)| args.get(i + 1)?.parse().ok()).collect();
            for l in summary::usage(opt("--cache").map(PathBuf::from).as_deref(), if since.is_empty() { &[0] } else { &since }) {
                r.out.emit_value(l);
            }
            r.finish(true)
        }
        "summary-models" => {
            // The models a program can run for a summary, for the settings' list. Nothing of an agent is read or sent.
            let by = opt("--by").unwrap_or_default();
            let client = HcClient::new(HcSession::resolve_env(), 8, 22);
            match summary::models(&client, &by) {
                Ok(l) => {
                    r.out.emit_value(l);
                    r.finish(true)
                }
                Err((code, message)) => r.fail(code, &message),
            }
        }
        "seen" => {
            // The chat of a finished agent is on screen (`HcClient::mark_seen`). A label; nothing goes to the agent.
            let Some(t) = opt("--terminal").filter(|t| !t.is_empty()) else { return r.fail("usage", "seen needs --terminal <address>") };
            let session = HcSession::resolve_env();
            if !session.is_available() {
                return r.fail("no-core", "herdr-core is not running");
            }
            match HcClient::new(session, 8, 22).mark_seen(&t) {
                Ok(noted) => {
                    r.out.emit_value(json!({"type": "done", "result": if noted { "seen" } else { "nothing" }}));
                    r.finish(true)
                }
                Err(e) => r.fail("core", &e.to_string()),
            }
        }
        "glance" => {
            // What each agent's last turn did, by rules, from its log. Reads only: no key and no text goes to an agent.
            let session = HcSession::resolve_env();
            if !session.is_available() {
                return r.fail("no-core", "herdr-core is not running");
            }
            let client = HcClient::new(session.clone(), 8, 22);
            let ws = match client.snapshot() {
                Ok(ws) => ws,
                Err(e) => return r.fail("core", &format!("herdr-core: {e}")),
            };
            let now_s = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let mut resolver = SessionResolver::new(&session.socket_path);
            for l in glance::all(&ws, &mut resolver, opt("--cache").map(PathBuf::from).as_deref(), now_s) {
                r.out.emit_value(l);
            }
            r.finish(true)
        }
        "feed" | "status" | "card" | "approve" | "answer" | "send" | "interrupt" | "queue" | "commands" | "summary" | "resources" | "search" => {
            let Some(terminal) = opt("--terminal") else { return r.fail("usage", &format!("{cmd} needs --terminal <addr>")) };
            let cache_path = opt("--cache").map(PathBuf::from);
            let cache_url = cache_path.as_deref();
            // Another machine, and the person chose Never: nothing runs there, not even a look.
            if matches!(remote::split(&terminal), Ok(Some(_))) && config::load(config::dir(home().as_deref()).as_deref()).remote_never {
                return r.fail("remote-off", config::REMOTE_OFF);
            }
            if cmd == "summary" {
                // Nothing is read and no model runs unless the person turned summaries on.
                if !config::load(config::dir(home().as_deref()).as_deref()).summaries {
                    return r.fail("summaries-off", config::SUMMARIES_OFF);
                }
                if matches!(remote::split(&terminal), Ok(Some(_))) {
                    return r.fail("summary-unsupported", "No summary for a terminal on another machine yet.");
                }
            }
            let session = HcSession::resolve_env();
            if !session.is_available() {
                return r.fail("no-core", "herdr-core is not running");
            }
            match remote::split(&terminal) {
                Err(()) => return r.fail("bad_terminal", &format!("not a terminal address: {terminal}")),
                // On another machine: the helper there answers, and its lines go back as they are.
                // exec gives the sidecar 30 s; a send that waits longer reports `unconfirmed`.
                Ok(Some((machine, there))) => {
                    let client = HcClient::new(session, 8, 22);
                    return remote::forward(&client, &cmd, &args, &machine, &there, cache_url);
                }
                Ok(None) => {}
            }
            // A send looks the log up again: the chat's log may be a conversation the agent left (`/clear`).
            let (found, was, client, live) = match find(&terminal, cache_url, cmd == "send" || cmd == "interrupt") {
                Ok(x) => x,
                Err((code, message)) => return r.fail(code, &message),
            };
            let kind = found.pane.agent.as_ref().map(|a| a.kind.clone()).unwrap_or_else(|| "agent".into());
            let url = found.path.as_ref().map(PathBuf::from);
            let log = url.as_deref();
            match cmd.as_str() {
                "search" => {
                    // Reads only. `--before` (from the last answer) needs `--path`: the log it was read from.
                    // `--ready`: no text yet; what a search reads is made ready, so the first one is quick.
                    let Some(q) = opt("--q").filter(|q| !q.is_empty()).or_else(|| has("--ready").then(String::new)) else { return r.fail("usage", "search needs --q <text>") };
                    let before = match opt("--before").map(|b| b.parse::<u64>()) {
                        None => None,
                        Some(Ok(b)) => Some(b),
                        Some(Err(_)) => return r.fail("usage", "search --before needs a number"),
                    };
                    let Some(url) = log else {
                        return r.finish_with(json!({"path": null, "before": 0, "size": 0, "hits": 0, "more": false, "capped": false}));
                    };
                    if before.is_some() && opt("--path").as_deref() != Some(&*url.to_string_lossy()) {
                        return r.fail("moved", "the agent now writes another log");
                    }
                    let bytes = opt("--bytes").and_then(|b| b.parse().ok()).unwrap_or(crate::search::BYTES);
                    let limit = opt("--limit").and_then(|b| b.parse().ok()).unwrap_or(crate::search::LIMIT).max(1);
                    let whole = !crate::resources::in_parts(&kind);
                    return match crate::search::run_in(url, &q, before, bytes, limit, whole, cache_url.and_then(|c| crate::resources::state_dir_named(c, "search")).as_deref(), &mut r.out) {
                        Ok(d) => r.finish_with(json!({"path": url.to_string_lossy(), "before": d.before, "size": d.size, "hits": d.hits, "more": d.before > 0 && !d.capped, "capped": d.capped})),
                        Err(e) => r.fail("read", &format!("cannot read the log: {e}")),
                    };
                }
                "summary" => {
                    let cfg = config::load(config::dir(home().as_deref()).as_deref());
                    return match summary::run(&client, &found.pane.terminal_id, &kind, &cfg.summary_by, cfg.summary_model.as_deref(), log, cache_url, &live) {
                        Ok(l) => {
                            r.out.emit_value(l);
                            r.finish(true)
                        }
                        Err((code, message)) => r.fail(code, &message),
                    };
                }
                "commands" => {
                    // Per agent kind (Claude Code, Codex, pi, agy, omp, grok); other agents get an empty list. Files only, in the
                    // terminal's folder and the user's home (HOME); nothing goes to the agent. `screens`: the
                    // built-ins left out because sent bare they open a screen and they take no value.
                    let home = std::env::var_os("HOME").map(PathBuf::from);
                    let list = home.as_deref().map(|h| crate::commands::list(&kind, h, Path::new(&found.pane.cwd))).unwrap_or_default();
                    let screens = crate::commands::screens(&kind, home.as_deref());
                    r.out.emit_value(json!({"type": "commands", "agent": kind, "commands": list, "screens": screens}));
                    return r.finish(true);
                }
                "status" => {
                    let env = herdr_core::hc::session::process_env();
                    status::run(&kind, log, &status::default_settings(&env), &mut r.out, SystemTime::now());
                    return r.finish(true);
                }
                "queue" => {
                        let screen = found.pane.agent.as_ref().filter(|a| a.status == herdr_core::AgentStatus::Working && queue::reads(&a.kind)).and_then(|_| client.visible_text(&found.pane.id).ok());
                        let q = screen.and_then(|s| {
                            let qlog = if kind == "claude" { queue::log_at(log) } else { Default::default() };
                            queue::read(found.pane.agent.as_ref(), Some(&s), &qlog)
                        });
                        r.out.emit_value(queue::line(q.as_ref()));
                        return r.finish(true);
                    }
                "card" => {
                    // `--answers` (optional): the picks and own answers so far, for `blocked`. Unreadable: the labels only.
                    // `--question` (optional): the full question set kept from an earlier `--all`, to re-check `blocked` without keys.
                    let answers = opt("--answers").and_then(|a| cards::parse_answers(&a)).unwrap_or_default();
                    let full = opt("--question").and_then(|q| cards::parse_question(&q));
                    let c = cards::card_with_question(&found.pane, &client, log, has("--all"), cache_url, &answers, full.as_ref());
                    r.out.emit(&c);
                    return r.finish(true);
                }
                "approve" => {
                    let (Some(request), true) = (opt("--request"), has("--allow") != has("--deny")) else {
                        return r.fail("usage", "approve needs --request <id> and one of --allow, --deny");
                    };
                    let d = cards::approve(&found.pane, &client, log, &request, has("--allow"), cache_url);
                    r.out.emit(&d);
                    return r.finish(true);
                }
                "answer" => {
                    let (Some(request), Some(answers)) = (opt("--request"), opt("--answers").and_then(|a| cards::parse_answers(&a))) else {
                        return r.fail("usage", "answer needs --request <id> and --answers <json>");
                    };
                    let d = cards::answer(&found.pane, &client, log, &request, &answers);
                    r.out.emit(&d);
                    return r.finish(true);
                }
                "send" => {
                    let Some(text) = opt("--text").filter(|t| !t.is_empty()) else { return r.fail("usage", "send needs --text <s>") };
                    let files: Vec<String> =
                        args.iter().enumerate().filter(|(i, a)| *a == "--file" && *i + 1 < args.len()).map(|(i, _)| args[i + 1].clone()).collect();
                    let d = cards::send(&found.pane, &client, &text, &files, log, opt("--expect-kind").as_deref(), opt("--expect-path").as_deref(), was.as_ref());
                    r.out.emit(&d);
                    return r.finish(true);
                }
                "interrupt" => {
                    r.out.emit(&crate::interrupt::run(&found.pane, &client, log, opt("--expect-kind").as_deref(), opt("--expect-path").as_deref()));
                    return r.finish(true);
                }
                "resources" => {
                    // Read only. `~/` is this machine's home (the agent's: a terminal elsewhere runs this there).
                    let Some(path) = log else { return r.finish_with(json!({"cursor": null, "full": true})) };
                    let user_home = std::env::var_os("HOME").map(PathBuf::from);
                    // What the last call kept (resources/<hash of the terminal>.json beside the cache): only the new lines are parsed.
                    let kept_at = cache_url.and_then(crate::resources::state_dir).map(|d| d.join(format!("{}.json", crate::protocol::fnv1a(&found.pane.terminal_id))));
                    let kept: Option<crate::resources::Kept> = kept_at.as_deref().and_then(|p| std::fs::read(p).ok()).and_then(|d| serde_json::from_slice(&d).ok());
                    let linear = matches!(kind.as_str(), "claude" | "codex" | "cursor" | "grok");
                    // The pane's folder: where a relative doc path in a reply opens (when the log names none that has it).
                    let cwd = Some(found.pane.cwd.as_str()).filter(|c| !c.is_empty()).map(PathBuf::from);
                    // `--chunk <bytes>` (optional): a long log read for the first time is read in parts, newest first.
                    // The load's state is a file of its own beside the kept one (another name: a helper before this one
                    // never reads it as a kept state).
                    let part_at = cache_url.and_then(crate::resources::state_dir).map(|d| d.join(format!("{}.json", crate::protocol::fnv1a(&format!("part:{}", found.pane.terminal_id)))));
                    // Only where the load's state can be kept (with --cache): a part's cursor asks for the state.
                    let chunk = opt("--chunk").and_then(|c| c.parse::<u64>().ok()).filter(|&c| c > 0 && part_at.is_some() && crate::resources::in_parts(&kind));
                    let part: Option<crate::resources::Part> = match chunk {
                        Some(_) => part_at.as_deref().and_then(|p| std::fs::read(p).ok()).and_then(|d| serde_json::from_slice(&d).ok()),
                        None => None,
                    };
                    let mut got = crate::resources::answer_parts(path, opt("--since").as_deref(), user_home.as_deref(), cwd.as_deref(), kept.as_ref(), part.as_ref(), linear, chunk);
                    // The load's state could not be written (a folder that cannot be written): its cursor would ask for
                    // the same part again and again. One read instead.
                    if let (Ok((_, _, Some(p))), Some(at)) = (&got, part_at.as_deref()) {
                        let d = serde_json::to_vec(p).unwrap_or_default();
                        crate::locate::write_bytes(&d, Some(at));
                        if std::fs::read(at).ok().as_deref() != Some(&d[..]) {
                            got = crate::resources::answer_parts(path, opt("--since").filter(|c| !c.starts_with("p1.")).as_deref(), user_home.as_deref(), cwd.as_deref(), kept.as_ref(), None, linear, None);
                        }
                    }
                    return match got {
                        Ok((a, next, next_part)) => {
                            if let Some(at) = kept_at.as_deref().filter(|_| next.as_ref().map(|k| (k.size, k.at)) != kept.as_ref().map(|k| (k.size, k.at))) {
                                match &next {
                                    Some(k) => crate::resources::keep(k, at),
                                    None => _ = std::fs::remove_file(at),
                                }
                            }
                            if let Some(at) = part_at.as_deref().filter(|_| chunk.is_some()) {
                                // A part's state is written above.
                                if next_part.is_none() && (part.is_some() || at.exists()) {
                                    _ = std::fs::remove_file(at);
                                }
                            }
                            for it in &a.items {
                                r.out.emit(it);
                            }
                            match a.more {
                                Some((read, size)) => r.finish_with(json!({"cursor": a.cursor, "full": a.full, "more": true, "read": read, "size": size})),
                                None => r.finish_with(json!({"cursor": a.cursor, "full": a.full})),
                            }
                        }
                        Err(e) => r.fail("read", &format!("cannot read the log: {e}")),
                    };
                }
                _ => {}
            }
            let tz = chrono::Local;
            let now = chrono::Utc::now();
            if let Some(a) = opt("--after") {
                let until = match opt("--until").map(|u| u.parse::<u64>()) {
                    None => None,
                    Some(Ok(u)) => Some(u),
                    Some(Err(_)) => return r.fail("usage", "feed --until needs a number"),
                };
                let (Ok(after), Some(want)) = (a.parse::<u64>(), opt("--path")) else {
                    return r.fail("usage", "feed --after needs a number and --path <log>");
                };
                let Some(url) = log.filter(|u| u.to_string_lossy() == want) else { return r.fail("moved", "the agent now writes another log") };
                return match feed::newer(url, after, until, has("--pictures"), &mut r.out, &now, &tz) {
                    Ok(()) => r.finish(true),
                    Err(e) => r.fail("read", &format!("cannot read the log: {e}")),
                };
            }
            if let Some(b) = opt("--before") {
                let (Ok(before), Some(want)) = (b.parse::<u64>(), opt("--path")) else {
                    return r.fail("usage", "feed --before needs a number and --path <log>");
                };
                let Some(url) = log.filter(|u| u.to_string_lossy() == want) else { return r.fail("moved", "the agent now writes another log") };
                return match feed::older(url, before, has("--pictures"), &mut r.out, &now, &tz) {
                    Ok(()) => r.finish(true),
                    Err(e) => r.fail("read", &format!("cannot read the log: {e}")),
                };
            }
            let mut cache = locate::read_cache(cache_url);
            let tid = found.pane.terminal_id.clone();
            match feed::run(log, &kind, opt("--cursor").as_deref(), cache.feeds.get(&tid), has("--pictures"), &mut r.out, &now, &tz) {
                Ok(state) => {
                    if cache_url.is_some() && cache.feeds.get(&tid) != state.as_ref() {
                        match state {
                            Some(s) => cache.feeds.insert(tid, s),
                            None => cache.feeds.remove(&tid),
                        };
                        locate::write_cache(&cache, cache_url);
                    }
                    r.finish(true)
                }
                Err(e) => r.fail("read", &format!("cannot read the log: {e}")),
            }
        }
        // `queue` is serve's own, not offered to the mod.
        _ => r.fail("usage", "unknown command; flockbook-modfeed --help lists them"),
    }
}

/// herdr-core's client and the agent in `terminal` (with its session log), or the error line's code and message.
/// `recheck`: as `locate::recheck` (a send), with the entry the cache had; else `locate::find`.
/// Also the terminals of every agent on this machine (`summary` drops what it kept for the others).
fn find(terminal: &str, cache: Option<&Path>, recheck: bool) -> Result<(locate::Found, Option<locate::Entry>, HcClient, Vec<String>), (&'static str, String)> {
    let session = HcSession::resolve_env();
    if !session.is_available() {
        return Err(("no-core", "herdr-core is not running".into()));
    }
    // exec gives the sidecar 30 s; a send that waits longer reports `unconfirmed`.
    let client = HcClient::new(session.clone(), 8, 22);
    let ws = client.snapshot().map_err(|e| ("core", format!("herdr-core: {e}")))?;
    let now_s = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let mut resolver = SessionResolver::new(&session.socket_path);
    let found = if recheck { locate::recheck(terminal, &ws, &mut resolver, cache, now_s) } else { locate::find(terminal, &ws, &mut resolver, cache, now_s).map(|f| (f, None)) };
    match found {
        Ok((f, was)) => Ok((f, was, client, locate::local_terminals(&ws))),
        Err(e @ locate::Failure::NoTerminal(_)) => Err(("no-terminal", e.to_string())),
        Err(e) => Err(("not-agent", e.to_string())),
    }
}

/// A key command with its values typed, never parsed from arguments: `serve` passes the page's values here, so a
/// prompt id, an answer or a text can never be read as an option (`--allow`, `--terminal`).
pub enum Keys {
    Approve { request: String, allow: bool },
    Answer { request: String, answers: Vec<herdr_core::QuestionAnswer> },
    /// `expect_kind`, `expect_path`: as `send --expect-kind`, `--expect-path`.
    Send { text: String, expect_kind: Option<String>, expect_path: Option<String> },
}

/// Runs `keys` on the agent in `terminal`: the `done` line, or the `error` line (as `run` prints them). `home`: as
/// `--home` (the herdr-app home whose settings apply).
pub fn keys(terminal: &str, cache: Option<&Path>, home: Option<&str>, keys: Keys) -> serde_json::Value {
    let error = |code: &str, message: &str| json!({"type": "error", "code": code, "message": message});
    match remote::split(terminal) {
        Err(()) => return error("bad_terminal", &format!("not a terminal address: {terminal}")),
        Ok(Some((machine, there))) => return remote_keys(&machine, &there, cache, home, keys).unwrap_or_else(|(c, m)| error(c, &m)),
        Ok(None) => {}
    }
    let (found, was, client, _) = match find(terminal, cache, matches!(keys, Keys::Send { .. })) {
        Ok(x) => x,
        Err((code, message)) => return json!({"type": "error", "code": code, "message": message}),
    };
    let log = found.path.as_ref().map(PathBuf::from);
    let log = log.as_deref();
    let d = match keys {
        Keys::Approve { request, allow } => cards::approve(&found.pane, &client, log, &request, allow, cache),
        Keys::Answer { request, answers } => cards::answer(&found.pane, &client, log, &request, &answers),
        Keys::Send { text, expect_kind, expect_path } => cards::send(&found.pane, &client, &text, &[], log, expect_kind.as_deref(), expect_path.as_deref(), was.as_ref()),
    };
    serde_json::to_value(&d).unwrap_or_else(|_| json!({"type": "done", "result": "failed"}))
}

/// `keys` on another machine: the same command the mod's sidecar forwards (`send --terminal m/tN`), so the helper
/// there checks the prompt, the agent and the conversation. Its argv is built here from typed values. Only the text
/// may start with `-` (it is the last value, after `--text`, and `forward` passes it as one argument); any other value
/// that does would be read as an option there, so it is refused and nothing runs.
fn remote_keys(machine: &str, there: &str, cache: Option<&Path>, home: Option<&str>, keys: Keys) -> Result<serde_json::Value, (&'static str, String)> {
    if config::load(config::dir(home).as_deref()).remote_never {
        return Err(("remote-off", config::REMOTE_OFF.into()));
    }
    let session = HcSession::resolve_env();
    if !session.is_available() {
        return Err(("no-core", "herdr-core is not running".into()));
    }
    let terminal = format!("{machine}/{there}");
    let (cmd, mut args): (&str, Vec<String>) = match keys {
        Keys::Approve { request, allow } => ("approve", vec!["--request".into(), request, if allow { "--allow" } else { "--deny" }.into()]),
        Keys::Answer { request, answers } => {
            // As `cards::parse_answers` reads it there: one {picks, other} per question.
            let a = serde_json::Value::Array(answers.iter().map(|a| json!({"picks": a.picks, "other": a.other})).collect()).to_string();
            ("answer", vec!["--request".into(), request, "--answers".into(), a])
        }
        Keys::Send { text, expect_kind, expect_path } => {
            let mut a = vec![];
            for (o, v) in [("--expect-kind", expect_kind), ("--expect-path", expect_path)] {
                if let Some(v) = v {
                    a.extend([o.to_string(), v]);
                }
            }
            a.extend(["--text".into(), text]);
            ("send", a)
        }
    };
    // Option, value pairs (approve ends with its flag); the text is the last value of send.
    let text_at = (cmd == "send").then(|| args.len() - 1);
    for (i, v) in args.iter().enumerate().skip(1).step_by(2) {
        if Some(i) != text_at && (v.starts_with('-') || v.is_empty()) {
            return Err(("usage", format!("{cmd}: a value that starts with '-' cannot go to {machine}")));
        }
    }
    args.splice(0..0, ["--terminal".to_string(), terminal]);
    let client = HcClient::new(session, 8, 22);
    let text = remote::forward(&client, cmd, &args, machine, there, cache);
    let lines: Vec<serde_json::Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    if let Some(e) = lines.iter().find(|l| l["type"] == "error") {
        return Ok(e.clone());
    }
    Ok(lines.into_iter().find(|l| l["type"] == "done").unwrap_or_else(|| json!({"type": "error", "code": "remote_failed", "message": format!("The helper on {machine} gave no answer.")})))
}

/// Pulls the queue of the agent in `terminal` (this machine only) back (`queue::run`): `keep` gets the text before the
/// first Ctrl-U. Err: the error line's code and message. A terminal on another machine is refused: if the link to it
/// dropped mid-pull, the text could leave the agent's box and never come back.
pub fn pull(terminal: &str, cache: Option<&Path>, keep: &mut dyn FnMut(&str) -> bool) -> Result<queue::Outcome, (&'static str, String)> {
    match remote::split(terminal) {
        Err(()) => return Err(("bad_terminal", format!("not a terminal address: {terminal}"))),
        Ok(Some((machine, _))) => {
            return Ok(queue::Outcome::Refused(format!("Flockbook pulls back queued messages on this machine only. Edit it in the agent's terminal on {machine}. Nothing was sent.")))
        }
        Ok(None) => {}
    }
    let (found, _, client, _) = find(terminal, cache, false)?;
    let Some(agent) = found.pane.agent.clone() else { return Err(("not-agent", format!("terminal {terminal} runs no agent"))) };
    let log = queue::log_at(found.path.as_deref().map(Path::new));
    let mut io = queue::Live { client: &client, pane_id: found.pane.id.clone() };
    Ok(queue::run(&agent, &log, &mut io, keep))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn only_a_search_text_is_skipped() {
        let a = v(&["--q", "--before", "--before", "9"]);
        assert_eq!(opt_in(&a, "--before", text_slot("search", &a)).as_deref(), Some("9"));
        // A send text "--q": the option after it is still read.
        let s = v(&["--text", "--q", "--expect-kind", "claude"]);
        assert_eq!(opt_in(&s, "--expect-kind", text_slot("send", &s)).as_deref(), Some("claude"));
    }
}
