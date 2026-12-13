//! GitHub Copilot CLI (`~/.copilot/session-state/<id>/events.jsonl`).
//!
//! Each line is `{type, data, id, timestamp, parentId[, agentId, checkpoint]}`. Lines with top-level `agentId` or
//! `checkpoint: true` are ignored. `user.message` with `data.source` absent, `null`, or `"user"` (and not
//! `data.isAutopilotContinuation: true`) is the owner's prompt; `assistant.message` with non-empty `data.content` is
//! the reply. `tool.execution_start` / `tool.execution_complete` open and close tool calls; `assistant.turn_end`,
//! `session.shutdown`, and `abort` close any still-open calls (`abort` emits `Interrupted`);
//! `session.compaction_complete` emits a compaction status row unless `data.success` is `false`.

use std::sync::OnceLock;

use serde_json::Value;

use super::{command_text, cut, label, pretty_json_cut, summary, text, ConversationParser};
use crate::model::{ConversationItem, ItemKind, ToolCall};
use crate::util::json::{self, Obj};

static EMPTY: OnceLock<Obj> = OnceLock::new();

fn empty() -> &'static Obj {
    EMPTY.get_or_init(Obj::new)
}

/// Copilot CLI events carry dotted `type` names (or `"abort"`), an object `data` field, and no `uuid`.
pub fn is_copilot(o: &Obj) -> bool {
    !o.contains_key("uuid")
        && json::obj(o.get("data")).is_some()
        && json::str_(o.get("type")).is_some_and(|t| t.contains('.') || t == "abort")
}

/// Copilot CLI's tools under Claude Code's names, so chips read the same.
pub fn copilot_tool(name: &str) -> String {
    match name {
        "bash" => "Bash".into(),
        "view" => "Read".into(),
        "edit" | "apply_patch" => "Edit".into(),
        "create" => "Write".into(),
        "rg" | "grep" => "Grep".into(),
        "glob" => "Glob".into(),
        "web_fetch" => "WebFetch".into(),
        "web_search" => "WebSearch".into(),
        "task" => "Agent".into(),
        _ => {
            if !name.starts_with("mcp__") {
                if let Some((server, tool)) = name.split_once('-') {
                    if !server.is_empty() && !tool.is_empty() {
                        return format!("mcp__{server}__{tool}");
                    }
                }
            }
            name.into()
        }
    }
}

impl ConversationParser {
    pub(super) fn feed_copilot(&mut self, o: &Obj, offset: Option<u64>) {
        if o.get("agentId").is_some_and(|v| !v.is_null())
            || json::bool_(o.get("checkpoint")) == Some(true)
        {
            return;
        }
        self.codex_seq += 1;
        let bid = json::str_(o.get("id"))
            .filter(|id| !id.is_empty())
            .map(|id| format!("cp-{id}"))
            .or_else(|| offset.map(|off| format!("cp@{off}")))
            .unwrap_or_else(|| format!("cp{}", self.codex_seq));
        let empty = empty();
        let data = json::obj(o.get("data")).unwrap_or(empty);
        match json::str_(o.get("type")) {
            Some("user.message") => {
                let ok_source = match data.get("source") {
                    None | Some(Value::Null) => true,
                    Some(Value::String(s)) => s == "user",
                    Some(_) => false,
                };
                if !ok_source || json::bool_(data.get("isAutopilotContinuation")) == Some(true) {
                    return;
                }
                let t = text::trim(json::str_(data.get("content")).unwrap_or(""));
                if t.is_empty() {
                    return;
                }
                self.flush();
                self.done.push(ConversationItem::new(
                    &bid,
                    ItemKind::UserText(t.into()),
                    self.line_ts,
                ));
            }
            Some("assistant.message") => {
                let t = text::trim(json::str_(data.get("content")).unwrap_or(""));
                if t.is_empty() {
                    return;
                }
                self.flush();
                self.done.push(ConversationItem::new(
                    &bid,
                    ItemKind::AssistantText(t.into()),
                    self.line_ts,
                ));
            }
            Some("tool.execution_start") => {
                let Some(id) = json::str_(data.get("toolCallId")).filter(|s| !s.is_empty()) else {
                    return;
                };
                let name = match (
                    json::str_(data.get("mcpServerName")).filter(|s| !s.is_empty()),
                    json::str_(data.get("mcpToolName")).filter(|s| !s.is_empty()),
                ) {
                    (Some(server), Some(tool)) => format!("mcp__{server}__{tool}"),
                    _ => copilot_tool(json::str_(data.get("toolName")).unwrap_or("tool")),
                };
                let parsed_args;
                let mut raw_arg = None;
                let input_obj = match data.get("arguments") {
                    Some(Value::Object(m)) => Some(m),
                    Some(Value::String(s)) => {
                        parsed_args = json::parse_obj(s);
                        if parsed_args.is_none() {
                            raw_arg = Some(s.as_str());
                        }
                        parsed_args.as_ref()
                    }
                    _ => Some(empty),
                };
                let (sum, input_str, cmd) = if let Some(m) = input_obj {
                    (
                        summary(&name, m),
                        pretty_json_cut(m),
                        command_text(&name, m),
                    )
                } else {
                    let raw = raw_arg.unwrap_or("");
                    let sum = text::first_line(raw)
                        .map(|l| text::prefix(text::trim(l), 200).to_string())
                        .filter(|l| !l.is_empty())
                        .unwrap_or_else(|| name.clone());
                    (sum.clone(), cut(raw), sum)
                };
                if self.run.is_empty() {
                    self.run_key = bid.clone();
                }
                let call = ToolCall::new(id, &name, &sum, &input_str);
                self.open_call(id, &name, label(&name), Some(cmd), call);
            }
            Some("tool.execution_complete") => {
                let Some(id) = json::str_(data.get("toolCallId")).filter(|s| !s.is_empty()) else {
                    return;
                };
                let success = json::bool_(data.get("success")).unwrap_or(true);
                let out = json::obj(data.get("result"))
                    .and_then(|r| {
                        json::str_(r.get("detailedContent"))
                            .filter(|s| !s.is_empty())
                            .or_else(|| json::str_(r.get("content")))
                    })
                    .or_else(|| {
                        json::obj(data.get("error")).and_then(|e| json::str_(e.get("message")))
                    })
                    .unwrap_or("");
                if let Some(c) = self.call_by_id.get_mut(id) {
                    c.output = Some(cut(out));
                    c.is_error = !success;
                } else {
                    self.late += 1;
                }
                self.close_call(id);
            }
            Some("assistant.turn_end") | Some("session.shutdown") => {
                for id in std::mem::take(&mut self.open_order) {
                    self.open_tool_uses.remove(&id);
                    self.open_details.remove(&id);
                }
            }
            Some("abort") => {
                for id in std::mem::take(&mut self.open_order) {
                    self.open_tool_uses.remove(&id);
                    self.open_details.remove(&id);
                }
                self.flush();
                self.done.push(ConversationItem::new(
                    &bid,
                    ItemKind::Status("Interrupted".into()),
                    self.line_ts,
                ));
            }
            Some("session.compaction_complete") => {
                if json::bool_(data.get("success")) == Some(false) {
                    return;
                }
                self.flush();
                self.done.push(ConversationItem::new(
                    &bid,
                    ItemKind::Status("Context compacted".into()),
                    self.line_ts,
                ));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copilot_detector_requires_data_object() {
        let obj = |s: &str| json::parse_obj(s).unwrap();
        assert!(!is_copilot(&obj(r#"{"type":"foo.bar"}"#)));
        assert!(!is_copilot(&obj(r#"{"type":"foo.bar","data":"text"}"#)));
        assert!(!is_copilot(&obj(r#"{"type":"foo.bar","data":null}"#)));
        assert!(is_copilot(&obj(
            r#"{"type":"user.message","data":{"content":"hi"}}"#
        )));
        assert!(!is_copilot(&obj(
            r#"{"type":"user.message","data":{},"uuid":"u1"}"#
        )));
        assert!(is_copilot(&obj(
            r#"{"type":"abort","data":{"reason":"user_initiated"}}"#
        )));
        assert!(!is_copilot(&obj(r#"{"type":"abort"}"#)));
        assert!(!is_copilot(&obj(
            r#"{"type":"abort","data":{"reason":"user_initiated"},"uuid":"u2"}"#
        )));
    }
}
