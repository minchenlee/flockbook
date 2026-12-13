//! OpenCode mirror lines (`<cache>/opencode/<sid>.<gen>.jsonl`). Each line carries `"oc": 1` and `"k"`
//! (`user`, `text`, `tool`, `result`, `status`), written by `flockbook-modfeed`.

use serde_json::Value;

use super::{cut, label, pretty_json_cut, summary, text, ConversationParser, ToolLabel};
use crate::model::{ConversationItem, ItemKind, ToolCall};
use crate::util::json::{self, Obj};

pub fn is_opencode(o: &Obj) -> bool {
    o.get("oc").and_then(Value::as_i64) == Some(1)
}

pub fn opencode_tool(name: &str) -> &str {
    match name {
        "shell" | "bash" => "Bash",
        "read" => "Read",
        "write" => "Write",
        "edit" | "patch" => "Edit",
        "grep" => "Grep",
        "glob" => "Glob",
        "webfetch" => "WebFetch",
        "websearch" => "WebSearch",
        "subagent" | "task" => "Agent",
        "skill" => "Skill",
        "execute" => "Execute",
        "question" => "Question",
        _ => name,
    }
}

fn opencode_label(name: &str) -> ToolLabel {
    if name == "Execute" {
        ToolLabel::new("terminal", "Ran a command", Some("Ran %d commands"))
    } else {
        label(name)
    }
}

fn first_non_empty<'a>(obj: &'a Obj, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| json::str_(obj.get(*k)).filter(|s| !s.is_empty()))
}

pub fn opencode_summary(raw_name: &str, mapped: &str, input: Option<&Value>) -> String {
    if let Some(obj) = json::obj(input) {
        let picked = match mapped {
            "Bash" => first_non_empty(obj, &["command"]).map(str::to_string),
            "Read" | "Write" => first_non_empty(obj, &["path", "file_path"]).map(str::to_string),
            "Edit" => first_non_empty(obj, &["path", "file_path"])
                .map(str::to_string)
                .or_else(|| {
                    (raw_name == "patch" || obj.contains_key("patchText")).then(|| "patch".into())
                }),
            "Grep" | "Glob" => first_non_empty(obj, &["pattern"]).map(str::to_string),
            "WebFetch" => first_non_empty(obj, &["url"]).map(str::to_string),
            "WebSearch" => first_non_empty(obj, &["query"]).map(str::to_string),
            "Agent" => first_non_empty(obj, &["description", "prompt"]).map(str::to_string),
            "Skill" => first_non_empty(obj, &["id", "name"]).map(str::to_string),
            "Execute" => json::str_(obj.get("code"))
                .and_then(|c| text::first_line(text::trim(c)))
                .filter(|l| !l.is_empty())
                .map(|l| text::prefix(l, 200).to_string()),
            "Question" => first_non_empty(obj, &["prompt", "question", "text"])
                .map(str::to_string)
                .or_else(|| {
                    json::objs(obj.get("questions"))
                        .and_then(|qs| {
                            qs.first()
                                .and_then(|q| first_non_empty(q, &["question", "text", "header"]))
                        })
                        .map(str::to_string)
                }),
            _ => None,
        };
        if let Some(s) = picked {
            return s;
        }
        return summary(mapped, obj);
    }
    if raw_name == "patch" {
        return "patch".into();
    }
    if let Some(s) = json::str_(input) {
        let trimmed = text::trim(s);
        if !trimmed.is_empty() && !trimmed.starts_with('{') && !trimmed.starts_with('[') {
            if let Some(first) = text::first_line(trimmed).filter(|l| !l.is_empty()) {
                return text::prefix(first, 200).to_string();
            }
        }
    }
    mapped.to_string()
}

impl ConversationParser {
    pub(super) fn feed_opencode(&mut self, o: &Obj) {
        self.line_ts = json::f64_(o.get("ts"))
            .map(|ms| ms / 1000.0)
            .filter(|t| t.is_finite());
        let Some(k) = json::str_(o.get("k")) else {
            return;
        };
        let Some(id) = json::str_(o.get("id")) else {
            return;
        };
        let item_id = format!("oc-{id}");
        match k {
            "user" => {
                let t = text::trim(json::str_(o.get("text")).unwrap_or(""));
                if t.is_empty() {
                    return;
                }
                self.flush();
                self.done.push(ConversationItem::new(
                    &item_id,
                    ItemKind::UserText(t.into()),
                    self.line_ts,
                ));
            }
            "text" => {
                let t = text::trim(json::str_(o.get("text")).unwrap_or(""));
                if t.is_empty() {
                    return;
                }
                self.flush();
                self.done.push(ConversationItem::new(
                    &item_id,
                    ItemKind::AssistantText(t.into()),
                    self.line_ts,
                ));
            }
            "status" => {
                let t = text::trim(json::str_(o.get("text")).unwrap_or(""));
                if t.is_empty() {
                    return;
                }
                self.flush();
                self.done.push(ConversationItem::new(
                    &item_id,
                    ItemKind::Status(t.into()),
                    self.line_ts,
                ));
            }
            "tool" => {
                let raw_name = json::str_(o.get("name")).unwrap_or("tool");
                let name = opencode_tool(raw_name).to_string();
                let input_val = o.get("input");
                let sum = opencode_summary(raw_name, &name, input_val);
                let input_str = match input_val {
                    Some(Value::Object(obj)) => pretty_json_cut(obj),
                    Some(Value::String(s)) => cut(s),
                    _ => String::new(),
                };
                if self.run.is_empty() {
                    self.run_key = item_id.clone();
                }
                let call = ToolCall::new(&item_id, &name, &sum, &input_str);
                self.open_call(&item_id, &name, opencode_label(&name), Some(sum), call);
            }
            "result" => {
                if let Some(c) = self.call_by_id.get_mut(&item_id) {
                    c.output = Some(cut(json::str_(o.get("output")).unwrap_or("")));
                    c.is_error = json::bool_(o.get("ok")) == Some(false);
                } else {
                    self.late += 1;
                }
                self.close_call(&item_id);
            }
            _ => {}
        }
    }
}
