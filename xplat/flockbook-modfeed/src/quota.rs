//! `quota`: how much of each subscription's allowance is left (Swift: `Usage.swift`, in the kit). Only numbers the
//! provider reports are shown (herdr-core `usage`): Claude Code's from the status line records Flockbook's wrapper
//! saves, Codex's from its rollout logs. Reads files only: nothing goes to an agent, and nothing is asked on a network.

use crate::protocol::JsonLines;
use crate::status;
use herdr_core::usage::{self, UsageReading};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

/// What `quota` says while the setting is off.
pub const QUOTA_OFF: &str = "Usage is off. To change it: Flockbook settings, Usage: On.";

fn windows(w: &[usage::UsageWindow], now: i64) -> Vec<Value> {
    w.iter()
        .map(|w| {
            json!({
                "minutes": w.minutes,
                "label": w.label(),
                "used": w.used,
                "left": w.left(),
                "level": w.level(),
                "resets_at": w.resets_at,
                "resets_in": w.resets_at.map(|t| usage::countdown(t, now)),
            })
        })
        .collect()
}

fn reading(r: &UsageReading, now: i64) -> Value {
    let windows = windows(&r.windows, now);
    json!({"type": "quota", "agent": r.agent, "source": r.source, "at": r.at, "age": (now - r.at).max(0), "tightest": r.tightest().map(|w| w.minutes), "windows": windows})
}

fn none(agent: &str, why: &str) -> Value {
    json!({"type": "quota", "agent": agent, "source": "none", "why": why, "windows": []})
}

/// One `quota` line per agent this computer has: Claude Code (when `~/.claude` or `$CLAUDE_CONFIG_DIR` is there) and
/// Codex (when `~/.codex/sessions` is). `why` when there is no reading: `statusline-off` (Flockbook's status line
/// wrapper is not Claude Code's status line command) or `no-reading` (no session reported limits lately: an API key,
/// a plan without them, or no turn yet).
pub fn run(env: &HashMap<String, String>, out: &mut JsonLines, now: SystemTime) {
    let n = now.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let settings = status::default_settings(env);
    if settings.parent().is_some_and(Path::is_dir) {
        out.emit_value(match status::folder(&settings) {
            None => none("claude", "statusline-off"),
            Some(dir) => usage::claude_latest(&dir, now).map(|r| reading(&r, n)).unwrap_or_else(|| none("claude", "no-reading")),
        });
    }
    let codex = herdr_core::session_log::default_dir_in("codex", env, Path::new(&herdr_core::hc::session::home_dir(env)));
    if codex.is_dir() {
        let mut line = usage::codex_latest(&codex, now).map(|r| reading(&r, n)).unwrap_or_else(|| none("codex", "no-reading"));
        // The limits that are one model's own, beside the account's.
        let models: Vec<Value> = usage::codex_models(&codex, now)
            .iter()
            .map(|m| json!({"id": m.id, "name": m.name, "at": m.at, "age": (n - m.at).max(0), "windows": windows(&m.windows, n)}))
            .collect();
        if !models.is_empty() {
            line["models"] = Value::Array(models);
        }
        out.emit_value(line);
    }
}
