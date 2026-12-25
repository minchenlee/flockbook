//! Swift: `QuestionAdapter+ClaudeAsk.swift`. Claude Code's newer question picker (seen live in 2.1.346 to 2.1.358;
//! 2.1.330 still draws the older one): an "Ask" bar, every line two columns in, no separator and no "Chat about
//! this" row, and a lower-case key line. This file reads the frame, the bar and the review screen; the rows go
//! through `claude_exact` and `claude_parse` as in the older picker. Anything else on screen is not this picker.

use super::claude_exact::{cand_parts, cands_for_question, match_parts_at, validate_answer_caps, validate_question_caps, Form};
use super::*;

/// The Other row while empty.
pub const ASK_PLACEHOLDER: &str = "Type something else";
/// On the review screen, and nowhere on a question.
pub const ASK_REVIEW: &str = "1. Submit answers";

re!(ask_bar_re, r"^\s*Ask(?: ·|  )\s*\S");
re!(ask_action_re, r"^(?:enter to (?:select|submit|confirm)|space to toggle)$");
re!(ask_editor_re, r"^ctrl\+g to edit in \S.*$");
re!(ask_header_re, r#""[^"]*"|\S+(?: \S+)*"#);

/// The picker's frame: its bar (one line, more in a narrow pane) and the lines between the bar and the key line.
pub struct AskScreen<'a> {
    pub bar: Vec<&'a str>,
    pub body: Vec<&'a str>,
    /// The bar down to the key line.
    pub all: Vec<&'a str>,
    /// The pane's width, from the rule above the bar; 0 when there is none.
    pub width: usize,
}

/// The key line: these parts in this order. A narrow pane leaves parts out from the left; the one that says what
/// Enter or Space does must be there.
pub fn ask_key_line(line: &str) -> bool {
    let s = spacing_aside(line);
    let mut last = 0;
    let mut action = false;
    for p in s.split(" · ") {
        let rank = match p {
            "↑/↓ to navigate" => 1,
            "←/→ to switch" => 2,
            _ if ask_action_re().is_match(p) => 3,
            _ if ask_editor_re().is_match(p) => 4,
            "esc to cancel" => 5,
            _ => return false,
        };
        if rank <= last {
            return false;
        }
        action |= rank == 3;
        last = rank;
    }
    action && last == 5
}

/// The newer picker (a question or its review) is open: its key line is the screen's last line, its bar above it.
pub fn ask_screen(screen: &str) -> Option<AskScreen<'_>> {
    let lines: Vec<&str> = screen.split('\n').collect();
    let foot = lines.iter().rposition(|l| !trim_ws(l).is_empty())?;
    if !ask_key_line(lines[foot]) {
        return None;
    }
    let head = lines[..foot].iter().rposition(|l| ask_bar_re().is_match(l))?;
    let end = head + lines[head..foot].iter().position(|l| trim_ws(l).is_empty())?;
    let rule = head.checked_sub(1).map(|i| trim_ws(lines[i])).filter(|t| !t.is_empty() && t.chars().all(|c| c == '─'));
    Some(AskScreen {
        bar: lines[head..end].to_vec(),
        body: lines[end..foot].to_vec(),
        all: lines[head..=foot].to_vec(),
        width: rule.map_or(0, claude_exact::display_width),
    })
}

impl AskScreen<'_> {
    /// The body without the picker's two-column margin. None when a line starts in it.
    pub(super) fn region(&self) -> Option<Vec<&str>> {
        self.body.iter().map(|l| if trim_ws(l).is_empty() { Some("") } else { l.strip_prefix("  ") }).collect()
    }

    /// The bar is `q`'s: "Ask · Header" for one question, else "Ask  A ✔   B   Submit" (✔: answered, Claude's own
    /// state). Returns the headers as shown: Claude puts one with two spaces in a row in quotes.
    pub(super) fn bar_of(&self, q: &QuestionRequest) -> Option<Vec<String>> {
        let b = bare(&self.bar.concat());
        let mut s = b.strip_prefix("Ask")?;
        let one = q.questions.len() == 1;
        if one {
            s = s.strip_prefix('·')?;
        }
        let mut shown = vec![];
        for k in &q.questions {
            let quoted = format!("\"{}\"", k.header);
            if let Some(r) = s.strip_prefix(bare(&k.header).as_str()) {
                s = r;
                shown.push(k.header.clone());
            } else {
                s = s.strip_prefix(bare(&quoted).as_str())?;
                shown.push(quoted);
            }
            if !one {
                s = s.strip_prefix('✔').unwrap_or(s);
            }
        }
        (s == if one { "" } else { "Submit" }).then_some(shown)
    }

    /// The bar's headers, for a request read from the screen.
    pub(super) fn headers(&self) -> Option<Vec<String>> {
        let bar = self.bar.join("   ");
        let rest = trim_ws(&bar).strip_prefix("Ask")?;
        if let Some(h) = rest.strip_prefix(" ·") {
            return Some(vec![trim_ws(h).to_string()]);
        }
        let mut out: Vec<String> = ask_header_re()
            .find_iter(rest)
            .map(|m| m.as_str())
            .filter(|h| *h != "✔")
            .map(|h| h.strip_suffix(" ✔").unwrap_or(h))
            .map(|h| h.strip_prefix('"').and_then(|x| x.strip_suffix('"')).filter(|x| x.contains("  ")).unwrap_or(h).to_string())
            .collect();
        (out.pop()? == "Submit" && !out.is_empty()).then_some(out)
    }
}

/// The newer review of `q` with `answers`: the bar, one row per question in order ("Header:", then the answer in a
/// column of its own, wrapped lines too), "1. Submit answers" and "2. Cancel". Every answer must read as the one
/// given and as no other choice.
pub fn ask_review_exact(q: &QuestionRequest, answers: &[QuestionAnswer], screen: &str) -> bool {
    let caps = q.agent == "claude"
        && answers.len() == q.questions.len()
        && q.questions.iter().all(validate_question_caps)
        && q.questions.iter().zip(answers).all(|(k, a)| validate_answer_caps(k, a).is_ok());
    let Some(a) = ask_screen(screen).filter(|_| caps && q.questions.len() > 1) else { return false };
    let (Some(headers), Some(region)) = (a.bar_of(q), a.region()) else { return false };
    let mut lines: Vec<&str> = region.iter().map(|l| l.trim_end()).collect();
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    let Some(at) = lines.len().checked_sub(3) else { return false };
    let buttons = &lines[at + 1..];
    let one_mark = *buttons == ["❯ 1. Submit answers", "  2. Cancel"] || *buttons == ["  1. Submit answers", "❯ 2. Cancel"];
    if !(lines[at].is_empty() && one_mark) {
        return false;
    }
    let widest = headers.iter().map(|h| claude_exact::display_width(h)).max().unwrap_or(0);
    let indent = " ".repeat(widest + 3); // "Header:" and two spaces
    let mut values: Vec<String> = vec![];
    for l in &lines[..at] {
        if let Some(more) = l.strip_prefix(indent.as_str()) {
            let Some(v) = values.last_mut() else { return false };
            v.push_str(&bare(more));
        } else {
            let Some(h) = headers.get(values.len()) else { return false };
            let start = format!("{h}:{}", " ".repeat(widest + 2 - claude_exact::display_width(h)));
            let Some(v) = l.strip_prefix(start.as_str()) else { return false };
            values.push(bare(v));
        }
    }
    values.len() == q.questions.len()
        && q.questions.iter().zip(answers).zip(&values).all(|((k, a), v)| {
            let Some((cands, Some(chosen))) = cands_for_question(k, Some(a)) else { return false };
            let reads = |i: usize| cand_parts(k, &cands[i], Form::Quoted).is_some_and(|p| match_parts_at(v, &p).contains(&v.len()));
            reads(chosen) && !(0..cands.len()).any(|i| i != chosen && reads(i))
        })
}
