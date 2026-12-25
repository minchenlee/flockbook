use herdr_core::parse_lines;
use modfeedkit::rows::row;
use serde_json::json;

#[test]
fn claude_shell_history_keeps_only_the_literal_user_command() {
    let command = "printf '%s' '<a>' | cat\npwd";
    let input = format!("<bash-input>{command}</bash-input>");
    let lines = [
        json!({"type":"user","uuid":"a","message":{"content":"before"}}),
        json!({"type":"user","uuid":"b","message":{"content":input}}),
        json!({"type":"user","uuid":"c","message":{"content":"<bash-stdout>hidden</bash-stdout><bash-stderr></bash-stderr>"}}),
        json!({"type":"api-request-blob","uuid":"d","message":{"content":input}}),
        json!({"type":"user","uuid":"e","isMeta":true,"message":{"content":input}}),
        json!({"type":"user","uuid":"f","message":{"content":"<bash-input>unfinished"}}),
        json!({"type":"user","uuid":"g","message":{"content":"<bash-input> </bash-input>"}}),
        json!({"type":"user","uuid":"h","message":{"content":"! ordinary text"}}),
    ].map(|value| value.to_string());
    let items = parse_lines(&lines);
    let rows: Vec<_> = items.iter().map(row).collect();
    assert_eq!(rows.iter().map(|r| r.k.as_str()).collect::<Vec<_>>(), ["user", "shell", "user"]);
    assert_eq!(rows[1].text.as_deref(), Some(command));
    assert_eq!(rows[1].id, "b-0");
}
