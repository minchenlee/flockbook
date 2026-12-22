//! The search command (contract: herdr-app/docs/protocol.md, `hit`): messages that hold a text, newest first,
//! one part per call.

use chrono::{TimeZone, Utc};
use modfeedkit::protocol::JsonLines;
use modfeedkit::{feed, search};
use serde_json::{json, Value};
use std::path::Path;

fn ts(s: u32) -> String {
    format!("2026-11-03T01:{:02}:{:02}.000Z", 40 + s / 60, s % 60)
}
fn user(id: &str, t: u32, text: &str) -> String {
    json!({"type":"user","uuid":id,"timestamp":ts(t),"message":{"role":"user","content":text}}).to_string()
}
fn say(id: &str, t: u32, text: &str) -> String {
    json!({"type":"assistant","uuid":id,"timestamp":ts(t),"message":{"role":"assistant","content":[{"type":"text","text":text}]}}).to_string()
}
fn tool(id: &str, t: u32, call: &str, cmd: &str) -> String {
    json!({"type":"assistant","uuid":id,"timestamp":ts(t),"message":{"role":"assistant","content":[{"type":"tool_use","id":call,"name":"Bash","input":{"command":cmd}}]}}).to_string()
}
fn result(id: &str, t: u32, call: &str, out: &str) -> String {
    json!({"type":"user","uuid":id,"timestamp":ts(t),"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":call,"content":out}]}}).to_string()
}
fn thinking(id: &str, t: u32, text: &str) -> String {
    json!({"type":"assistant","uuid":id,"timestamp":ts(t),"message":{"role":"assistant","content":[{"type":"thinking","thinking":text,"signature":"x"}]}}).to_string()
}
fn write(lines: &[String]) -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("s.jsonl");
    std::fs::write(&p, lines.join("\n") + "\n").unwrap();
    (d, p)
}
fn hits(out: &JsonLines) -> Vec<Value> {
    out.lines.iter().map(|l| serde_json::from_str(l).unwrap()).collect()
}
/// Every call until the log's start: the hits in order, and how many calls it took.
fn all(path: &Path, q: &str, bytes: u64, whole: bool) -> (Vec<Value>, usize) {
    let (mut got, mut before, mut calls) = (vec![], None, 0);
    loop {
        let mut out = JsonLines::new();
        let d = search::run(path, q, before, bytes, search::LIMIT, whole, &mut out).unwrap();
        calls += 1;
        got.extend(hits(&out));
        if d.before == 0 {
            return (got, calls);
        }
        assert!(Some(d.before) < before.or(Some(u64::MAX)), "each call goes back");
        before = Some(d.before);
    }
}

#[test]
fn messages_only_newest_first() {
    let lines = vec![
        user("u1", 0, "Fix the Parser please"),
        tool("a1", 1, "c1", "grep parser src"),
        result("r1", 2, "c1", "src/parser.rs: parser"),
        thinking("a2", 3, "the parser is wrong"),
        say("a3", 4, "Fixed the parser. PARSER tests pass."),
        user("u2", 5, "<hc from=\"t2 docs\">parser notes updated</hc>"),
    ];
    let (_d, p) = write(&lines);
    let (h, calls) = all(&p, "parser", 1 << 20, false);
    assert_eq!(calls, 1);
    let rows: Vec<&str> = h.iter().map(|x| x["row"].as_str().unwrap()).collect();
    assert_eq!(rows, ["u2-0", "a3-0", "u1-0"], "newest first; no tool call, result or thinking: {h:?}");
    assert_eq!(h[0]["at"], json!([[0, 6]]), "a note: offsets in the text without its <hc> tag");
    assert_eq!(h[1]["at"], json!([[10, 16], [18, 24]]), "case-insensitive, every match in order");
    assert_eq!(h[1]["k"], "assistant");
    assert_eq!(h[2]["k"], "user");
    assert!(h[0]["ts"].as_i64().is_some());
    // `line` is the message's line; `upto` the next line's start.
    let starts: Vec<u64> = lines.iter().scan(0u64, |a, l| { let s = *a; *a += l.len() as u64 + 1; Some(s) }).collect();
    assert_eq!((h[1]["line"].as_u64(), h[1]["upto"].as_u64()), (Some(starts[4]), Some(starts[5])));
    let size = std::fs::metadata(&p).unwrap().len();
    assert_eq!(h[0]["upto"].as_u64(), Some(size), "the last line: the log's end");
}

#[test]
fn parts_give_what_one_read_gives() {
    let mut lines = vec![];
    for i in 0..300u32 {
        lines.push(user(&format!("u{i}"), i % 600, &format!("step {i} needle")));
        lines.push(tool(&format!("t{i}"), i % 600, &format!("c{i}"), "ls"));
        lines.push(result(&format!("r{i}"), i % 600, &format!("c{i}"), "needle in a result"));
        lines.push(say(&format!("a{i}"), i % 600, &format!("done {i}")));
    }
    let (_d, p) = write(&lines);
    let (one, _) = all(&p, "needle", 1 << 30, false);
    let (parts, calls) = all(&p, "needle", 4096, false);
    assert_eq!(one.len(), 300);
    assert!(calls > 10, "{calls} calls");
    assert_eq!(parts, one, "parts give the same hits in the same order");
    assert_eq!(parts[0]["row"], "u299-0");
    assert_eq!(parts[299]["row"], "u0-0");
    let (whole, calls) = all(&p, "needle", 4096, true);
    assert_eq!((whole, calls), (one, 1), "a log not read in parts: one call");
}

fn starts(lines: &[String]) -> Vec<u64> {
    lines.iter().scan(0u64, |a, l| { let s = *a; *a += l.len() as u64 + 1; Some(s) }).collect()
}

/// Grok writes a reply in pieces, one line each: the hit's `upto` is after the last piece, so `feed --before` shows
/// the whole reply.
#[test]
fn a_reply_in_pieces_ends_at_its_last_piece() {
    let g = |n: u32, u: &str| format!(r#"{{"timestamp":1792000100,"method":"session/update","params":{{"sessionId":"s","update":{u},"_meta":{{"eventId":"s-{n}","agentTimestampMs":{}}}}}}}"#, 1_792_000_100_000u64 + n as u64);
    let lines = vec![
        g(1, r#"{"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"Look for it."}}"#),
        g(2, r#"{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Found the nee"}}"#),
        g(3, r#"{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"dle here."}}"#),
        g(4, r#"{"sessionUpdate":"turn_completed","stop_reason":"end_turn"}"#),
    ];
    let (_d, p) = write(&lines);
    let (h, _) = all(&p, "needle", 1 << 20, true);
    assert_eq!(h.len(), 1, "{h:?}");
    let s = starts(&lines);
    assert_eq!((h[0]["line"].as_u64(), h[0]["upto"].as_u64()), (Some(s[1]), Some(s[3])), "from the first piece to after the last: {h:?}");
    assert_eq!(h[0]["at"], json!([[10, 16]]));
}

/// pi: going back to another branch rebuilds the items; a hit keeps the line its message is on.
#[test]
fn a_pi_branch_switch_keeps_each_message_line() {
    let m = |id: &str, parent: &str, role: &str, text: &str| {
        let parent = if parent.is_empty() { "null".to_string() } else { format!("\"{parent}\"") };
        format!(r#"{{"type":"message","id":"{id}","parentId":{parent},"timestamp":"2026-11-10T07:00:00.000Z","message":{{"role":"{role}","content":[{{"type":"text","text":"{text}"}}],"timestamp":1}}}}"#)
    };
    let lines = vec![
        r#"{"type":"session","version":3,"id":"s0","timestamp":"2026-11-10T07:00:00.000Z","cwd":"/tmp/app"}"#.to_string(),
        m("u1", "", "user", "Start."),
        m("a1", "u1", "assistant", "A needle on the first branch."),
        m("u2", "u1", "user", "Try again."),
        m("a2", "u2", "assistant", "Other branch."),
        m("u3", "a1", "user", "Back to the needle one."),
    ];
    let (_d, p) = write(&lines);
    let (h, _) = all(&p, "needle", 1 << 20, true);
    let s = starts(&lines);
    let size = std::fs::metadata(&p).unwrap().len();
    let got: Vec<(&str, u64, u64)> = h.iter().map(|x| (x["row"].as_str().unwrap(), x["line"].as_u64().unwrap(), x["upto"].as_u64().unwrap())).collect();
    assert_eq!(got, [("u3-0", s[5], size), ("a1-0", s[2], s[3])], "{h:?}");
}

/// omp: a reply written while another leaf is shown, and shown only when a later line switches to its branch: the
/// hit is at the reply's own line, not at the line that switched.
#[test]
fn an_omp_reply_shown_later_keeps_its_own_line() {
    let m = |id: &str, parent: &str, role: &str, text: &str, leaf: &str| {
        let parent = if parent.is_empty() { "null".to_string() } else { format!("\"{parent}\"") };
        format!(r#"{{"type":"message","id":"{id}","parentId":{parent},"activeLeafId":"{leaf}","timestamp":"2026-11-10T07:00:00.000Z","message":{{"role":"{role}","content":[{{"type":"text","text":"{text}"}}],"timestamp":1}}}}"#)
    };
    let mut lines = vec![
        r#"{"type":"session","version":3,"id":"s0","timestamp":"2026-11-10T07:00:00.000Z","cwd":"/tmp/app"}"#.to_string(),
        m("u1", "", "user", "Start.", "u1"),
        m("a1", "u1", "assistant", "First answer.", "a1"),
        // A reply on a side branch while a1 stays the leaf.
        m("b1", "u1", "assistant", "A needle on the side.", "a1"),
    ];
    for i in 0..5 {
        lines.push(m(&format!("x{i}"), if i == 0 { "a1" } else { "" }, "user", "filler", "a1").replace(r#""parentId":null"#, &format!(r#""parentId":"x{}""#, i.max(1) - 1)));
    }
    // The switch: b1 becomes the leaf.
    lines.push(r#"{"type":"label","id":"sw","parentId":"b1","activeLeafId":"b1","timestamp":"2026-11-10T07:00:00.000Z"}"#.to_string());
    let (_d, p) = write(&lines);
    let (h, _) = all(&p, "needle", 1 << 20, true);
    let s = starts(&lines);
    let got: Vec<(&str, u64, u64)> = h.iter().map(|x| (x["row"].as_str().unwrap(), x["line"].as_u64().unwrap(), x["upto"].as_u64().unwrap())).collect();
    let size = std::fs::metadata(&p).unwrap().len();
    assert_eq!(got, [("b1-0", s[3], size)], "{h:?}");
    // The page that ends at upto shows the reply.
    let mut out = JsonLines::new();
    feed::older(&p, size, false, &mut out, &Utc.timestamp_opt(1_793_670_000, 0).unwrap(), &Utc).unwrap();
    assert!(hits(&out).iter().any(|r| r["id"] == "b1-0"), "{:?}", hits(&out));
}

#[test]
fn upto_reads_the_message_with_feed_before() {
    let mut lines = vec![];
    for i in 0..200u32 {
        lines.push(user(&format!("u{i}"), i, &format!("ask {i}")));
        lines.push(say(&format!("a{i}"), i, &format!("answer {i}{}", if i == 17 { " with the word" } else { "" })));
    }
    let (_d, p) = write(&lines);
    let (h, _) = all(&p, "the word", 2048, false);
    assert_eq!(h.len(), 1);
    let mut out = JsonLines::new();
    feed::older(&p, h[0]["upto"].as_u64().unwrap(), false, &mut out, &Utc.timestamp_opt(1_793_670_000, 0).unwrap(), &Utc).unwrap();
    let rows = hits(&out);
    let ids: Vec<&str> = rows.iter().filter_map(|r| r["id"].as_str()).collect();
    assert_eq!(ids.iter().rev().nth(1), Some(&"a17-0"), "the message ends the page (then its turn's footer): {ids:?}");
    assert!(!ids.contains(&"u18-0"));
}

#[test]
fn limit_stops_the_search() {
    let lines: Vec<String> = (0..50).map(|i| say(&format!("a{i}"), i, "x x x")).collect();
    let (_d, p) = write(&lines);
    let mut out = JsonLines::new();
    let d = search::run(&p, "x", None, 1 << 20, 10, false, &mut out).unwrap();
    assert!(d.capped);
    assert_eq!(d.hits, 12, "the row that reaches the limit is given whole");
    assert_eq!(out.lines.len(), 4);
}

#[test]
fn cut_text_is_searched_as_drawn() {
    let long = format!("{}tail-word", "a".repeat(modfeedkit::rows::TEXT_CAP));
    let (_d, p) = write(&[say("a1", 0, &long), say("a2", 1, "CJK 中文搜尋 and 한국어 검색")]);
    assert!(all(&p, "tail-word", 1 << 20, false).0.is_empty(), "past TEXT_CAP the chat does not show it");
    let (h, _) = all(&p, "搜尋", 1 << 20, false);
    assert_eq!(h[0]["at"], json!([[6, 8]]));
    let (h, _) = all(&p, "검색", 1 << 20, false);
    assert_eq!(h[0]["at"], json!([[17, 19]]));
}

#[test]
fn codex_rows_have_line_ids() {
    let l1 = json!({"timestamp":"2026-11-03T01:40:00.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"find the bug"}]}}).to_string();
    let l2 = json!({"timestamp":"2026-11-03T01:40:05.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"The bug is fixed."}]}}).to_string();
    let (_d, p) = write(&[l1.clone(), l2]);
    let (h, _) = all(&p, "bug", 1 << 20, false);
    let rows: Vec<&str> = h.iter().map(|x| x["row"].as_str().unwrap()).collect();
    let at = l1.len() + 1;
    assert_eq!(rows.len(), 2, "{h:?}");
    assert!(rows[0].starts_with(&format!("cx@{at}")), "{rows:?}");
    assert_eq!(h[0]["line"].as_u64(), Some(at as u64));
}

// The jump window: `feed --before <upto>` then `feed --after <upto>` pages, until they meet the chat's tail.

fn ids(out: &JsonLines) -> Vec<String> {
    hits(out).iter().skip(1).filter_map(|r| r["id"].as_str().map(String::from)).filter(|i| !i.starts_with("f-") && !i.starts_with("s-")).collect()
}
fn now() -> chrono::DateTime<Utc> {
    Utc.timestamp_opt(1_793_670_000, 0).unwrap()
}

#[test]
fn read_after_pages_meet_a_whole_read() {
    let mut lines = vec![];
    for i in 0..120u32 {
        lines.push(user(&format!("u{i}"), i, &format!("ask {i}")));
        lines.push(say(&format!("a{i}"), i, &"word ".repeat((i as usize % 7) * 40)));
    }
    let (_d, p) = write(&lines);
    let size = std::fs::metadata(&p).unwrap().len();
    let (mut at, mut got) = (0u64, vec![]);
    loop {
        let (r, next) = modfeedkit::tail::read_after(&p, at, 3000, None).unwrap();
        got.extend(r.lines);
        if next >= size {
            break;
        }
        assert!(next > at);
        at = next;
    }
    assert_eq!(got, lines, "pages give every line once");
    // `until` ends a read there; a long line is read whole.
    let mid = lines[..50].iter().map(|l| l.len() as u64 + 1).sum::<u64>();
    let (r, next) = modfeedkit::tail::read_after(&p, 0, 1 << 30, Some(mid)).unwrap();
    assert_eq!((r.lines.len(), next), (50, mid));
    let (r, next) = modfeedkit::tail::read_after(&p, 0, 10, None).unwrap();
    assert_eq!((r.lines.len(), next), (1, lines[0].len() as u64 + 1), "one line longer than bytes: whole");
}

#[test]
fn read_after_leaves_a_line_being_written() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("s.jsonl");
    let a = say("a1", 0, "done");
    std::fs::write(&p, format!("{a}\n{{\"type\":\"assi")).unwrap();
    let (r, next) = modfeedkit::tail::read_after(&p, 0, 1 << 20, None).unwrap();
    assert_eq!((r.lines, next), (vec![a.clone()], a.len() as u64 + 1));
    let (r, next) = modfeedkit::tail::read_after(&p, next, 1 << 20, None).unwrap();
    assert!(r.lines.is_empty());
    assert_eq!(next, a.len() as u64 + 1, "no step past a line with no newline yet");
}

#[test]
fn jump_window_around_a_hit() {
    let mut lines = vec![];
    for i in 0..400u32 {
        lines.push(user(&format!("u{i}"), i, &format!("ask {i}{}", if i == 100 { " zebra" } else { "" })));
        lines.push(say(&format!("a{i}"), i, &format!("answer {i} {}", "x".repeat(4000))));
    }
    let (_d, p) = write(&lines);
    let (h, _) = all(&p, "zebra", 1 << 20, false);
    assert_eq!(h.len(), 1);
    let upto = h[0]["upto"].as_u64().unwrap();
    let mut before = JsonLines::new();
    feed::older(&p, upto, false, &mut before, &now(), &Utc).unwrap();
    assert_eq!(ids(&before).last().map(String::as_str), Some("u100-0"));
    // The chat's tail starts at the line of u300.
    let tail = lines[..600].iter().map(|l| l.len() as u64 + 1).sum::<u64>();
    let (mut at, mut after) = (upto, vec![]);
    loop {
        let mut out = JsonLines::new();
        feed::newer(&p, at, Some(tail), false, &mut out, &now(), &Utc).unwrap();
        let head = hits(&out)[0].clone();
        assert_eq!(head["type"], "newer");
        assert_eq!(head["start"].as_u64(), Some(at));
        after.extend(ids(&out));
        if !head["more"].as_bool().unwrap() {
            assert_eq!(head["end"].as_u64(), Some(tail), "the window meets the tail");
            break;
        }
        at = head["end"].as_u64().unwrap();
    }
    let want: Vec<String> = std::iter::once("a100-0".to_string()).chain((101..300).flat_map(|i| [format!("u{i}-0"), format!("a{i}-0")])).collect();
    assert_eq!(after, want, "the rows after the hit, to the tail, once each");
}

/// `all`, with what each part gave kept in `dir`. Each part gives what reading the same lines gives (a kept part
/// starts where it did when it was made, so a log that grew has other parts than without `dir`).
fn all_kept(path: &Path, q: &str, bytes: u64, dir: &Path) -> Vec<Value> {
    let (mut got, mut before) = (vec![], None);
    loop {
        let mut out = JsonLines::new();
        let d = search::run_in(path, q, before, bytes, search::LIMIT, false, Some(dir), &mut out).unwrap();
        let (mut plain, end) = (JsonLines::new(), before.unwrap_or(d.size));
        let span = (end - d.before).max(1) + u64::from(d.before > 0);
        let e = search::run(path, q, before, span, search::LIMIT, false, &mut plain).unwrap();
        if !q.is_empty() {
            assert_eq!((hits(&out), &d), (hits(&plain), &e), "{q} before {before:?}");
        }
        got.extend(hits(&out));
        if d.before == 0 {
            return got;
        }
        before = Some(d.before);
    }
}

/// Lines of a conversation that differ by `seed`: messages, calls with a late result, thinking, repeated ids.
fn mixed(seed: &mut u64, from: usize, n: usize, codex: bool) -> Vec<String> {
    let mut next = |m: u64| {
        *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (*seed >> 33) % m
    };
    let words = ["Parser", "İstanbul", "搜尋文字", "fix the bug", "ÉCOLE", "x", "zebra stripes", "😀 done", "a\"quoted\" word"];
    (from..from + n)
        .map(|i| {
            let t = (i % 1000) as u32;
            let text = format!("{} {} {}", words[next(9) as usize], words[next(9) as usize], "pad ".repeat(next(60) as usize));
            if codex {
                let (role, kind) = if next(3) == 0 { ("user", "input_text") } else { ("assistant", "output_text") };
                return json!({"timestamp":ts(t),"type":"response_item","payload":{"type":"message","role":role,"content":[{"type":kind,"text":text}]}}).to_string();
            }
            match next(9) {
                0 | 1 => user(&format!("u{i}"), t, &text),
                2..=4 => say(&format!("a{i}"), t, &text),
                5 | 6 => tool(&format!("t{i}"), t, &format!("c{}", i / 3), &text),
                7 => result(&format!("r{i}"), t, &format!("c{}", (i / 3).saturating_sub(next(2) as usize)), &text),
                _ => thinking(&format!("h{i}"), t, &text),
            }
        })
        .collect()
}

#[test]
fn kept_parts_give_the_same_hits() {
    let queries = ["parser", "i̇stanbul", "İSTANBUL", "搜尋", "搜", "école", "x", "zebra stripes", "😀", "\"quoted\"", "not there", "pad pad"];
    let mut used = 0;
    for round in 0..24u64 {
        let mut seed = round + 1;
        let codex = round % 4 == 3;
        let (d, p) = write(&mixed(&mut seed, 0, 80, codex));
        let dir = d.path().join("search");
        for step in 0..6 {
            for q in queries {
                all_kept(&p, q, 4096, &dir);
                let want = all(&p, q, 1 << 20, false).0;
                assert_eq!(all_kept(&p, q, 1 << 20, &dir), want, "round {round} step {step} {q}");
            }
            used += std::fs::read_dir(&dir).map_or(0, Iterator::count);
            let old = std::fs::read_to_string(&p).unwrap();
            match (round + step) % 4 {
                // More lines, the last one not whole yet.
                0 => std::fs::write(&p, format!("{old}{}\n{{\"type\":\"user\",\"uu", mixed(&mut seed, 200, 5, codex).join("\n"))).unwrap(),
                // The last line ends; more after it.
                1 => std::fs::write(&p, format!("{old}\n{}\n", mixed(&mut seed, 300, 30, codex).join("\n"))).unwrap(),
                // Another conversation at the path, shorter.
                2 => {
                    std::fs::remove_file(&p).unwrap();
                    std::fs::write(&p, mixed(&mut seed, 0, 40, codex).join("\n") + "\n").unwrap();
                }
                _ => std::fs::write(&p, format!("{old}{}", mixed(&mut seed, 400, 1, codex).join("\n"))).unwrap(),
            }
        }
    }
    assert!(used > 100, "parts were kept: {used}");
}

#[test]
fn kept_parts_are_really_used_and_hold_no_text() {
    let mut lines: Vec<String> = (0..200).map(|i| say(&format!("a{i}"), i, "some secretword here")).collect();
    lines.push(user("u1", 300, "last"));
    let (d, p) = write(&lines);
    let dir = d.path().join("search");
    all_kept(&p, "", 1 << 20, &dir);
    let files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(files.len(), 1, "an empty text makes the part ready: {files:?}");
    let made = std::fs::read(&files[0]).unwrap();
    assert!(!made.windows(10).any(|w| w == b"secretword"), "no message text in the kept part");
    let before = std::fs::metadata(&files[0]).unwrap().modified().unwrap();
    assert_eq!(all_kept(&p, "secretword", 1 << 20, &dir).len(), 200);
    assert_eq!(std::fs::metadata(&files[0]).unwrap().modified().unwrap(), before, "the kept part was used, not made again");
    // Cut short or not ours: read as if there was none.
    std::fs::write(&files[0], &made[..made.len() - 7]).unwrap();
    assert_eq!(all_kept(&p, "secretword", 1 << 20, &dir).len(), 200);
    std::fs::write(&files[0], b"junk\njunk").unwrap();
    assert_eq!(all_kept(&p, "secretword", 1 << 20, &dir).len(), 200);
}
