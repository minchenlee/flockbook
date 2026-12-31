//! Swift: `Cards.swift`. `card`, `approve`, `answer`, `send`: the approval and question cards and the composer.
//!
//! Reading is safe any time. Keys go out only on the owner's action (`approve`, `answer`), and only after a fresh
//! read shows the same request the mod showed: the mod passes the card's `request` id back, and a different card on
//! screen is refused with `changed`, nothing sent.

use crate::answered::{Claim, FeedAnswered};
use crate::rows::{self, FeedQuestion};
use crate::tail;
use herdr_core::approval::{self, PaneState};
use herdr_core::hc::HcClient;
use herdr_core::keygate::{self, KeyGate};
use herdr_core::*;
use herdr_core::question;
use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct Card {
    #[serde(rename = "type")]
    pub t: &'static str,
    /// "approval", "question", or None (no card).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The id to pass back to `approve` / `answer`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<FeedQuestion>,
    /// Questions known only by their header. `answer` reads them first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unread: Option<usize>,
    /// An approval this sidecar already answered that is still on screen: no buttons.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answered: Option<bool>,
    /// Question: why `answer` would refuse these answers before any key (`review_note`). The mod turns Send off and
    /// shows this with a button that opens the terminal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked: Option<String>,
}

impl Card {
    pub fn none() -> Card {
        Card { t: "card", ..Default::default() }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Done {
    #[serde(rename = "type")]
    pub t: &'static str,
    /// "sent", "unconfirmed", "changed", "no-identity", "answered", "failed", "opens_screen" (`send`: a screen
    /// command sent bare; nothing was sent), "box_not_empty" (`send`: the agent's input box has text; nothing was
    /// sent).
    pub result: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Done {
    pub fn new(result: &str, message: Option<&str>) -> Done {
        Done { t: "done", result: result.into(), message: message.map(String::from) }
    }
}

/// As the hub gates a paired device's keys: before each key the pane must still show the agent read now (same kind
/// and the same program). No agent: fail closed.
pub fn gate(pane: &Pane) -> KeyGate {
    let has = pane.agent.is_some();
    KeyGate::new(pane.agent.clone(), Some(Arc::new(move || has)))
}

pub fn agent_changed() -> Done {
    Done::new("changed", Some("another agent is in this pane now; nothing was sent"))
}
/// The same agent, in another log: the mod and the page show the new one.
pub fn new_conversation() -> Done {
    Done::new("changed", Some("the agent started a new conversation; the chat now shows it; nothing was sent"))
}
pub fn no_identity() -> Done {
    Done::new(
        "no-identity",
        Some("Flockbook cannot tell this agent from another program in this terminal, so it sends nothing. Use the terminal."),
    )
}
/// Claude Code's prompt suggestions are on (its default) unless its user settings say `"promptSuggestionEnabled": false`.
pub fn claude_suggests(home: Option<&Path>) -> bool {
    let v = home.and_then(|h| std::fs::read(h.join(".claude/settings.json")).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    v.and_then(|v| v["promptSuggestionEnabled"].as_bool()).unwrap_or(true)
}

/// How long `send` looks at a pane's first paint for a dim suggestion.
pub const LOOK_LIMIT: std::time::Duration = std::time::Duration::from_millis(500);

/// Claude Code's box shows text that may be its dim prompt suggestion, not typed text (issue #11, item 2; issue #79).
/// One watch-only look at the first paint (no keys, no resize; detached at once, `LOOK_LIMIT` at most): true only when
/// it reads the same text, all dim, with the cursor at the box start. Any error or doubt: false (refused).
fn dim_suggestion(client: &HcClient, pane_id: &str, screen: &str) -> bool {
    let Some(text) = crate::queue::claude_box_text(screen) else { return false };
    client.first_paint(pane_id, LOOK_LIMIT).is_ok_and(|p| crate::queue::claude_suggestion_in_paint(&p, &text))
}

pub const BOX_NOT_EMPTY: &str = "The agent's box has text in it. Clear it in the terminal first. Nothing was sent.";
pub fn box_not_empty() -> Done {
    Done::new("box_not_empty", Some(BOX_NOT_EMPTY))
}
pub const MENU_OPEN: &str = "Codex shows a menu in the terminal. Answer it there first. Nothing was sent.";
/// The note for a box that cannot take the message: Codex's menu, or text.
fn not_free(client: &HcClient, pane: &Pane, kind: &str) -> Done {
    if kind == "codex" && client.visible_text(&pane.id).is_ok_and(|s| crate::queue::codex_menu(&s)) {
        return Done::new("box_not_empty", Some(MENU_OPEN));
    }
    box_not_empty()
}
/// Claude Code keeps one text set aside: another would replace it (`room`).
pub const TWO_DRAFTS: &str = "The agent's box has text in it, and it keeps another text set aside. Send or clear the one in the box first. Nothing was sent.";
/// Why the gate said no: the agent changed, or it has no identity to check, which no retry fixes.
pub fn refused(pane: &Pane) -> Done {
    if pane.agent.as_ref().map(KeyGate::has_identity) == Some(true) {
        agent_changed()
    } else {
        no_identity()
    }
}
/// An answer the key gate stopped. Another agent, or no identity: as `refused`. The same agent with another screen
/// (a render that never came, or another question): its own result, and "nothing was sent" only when no key went.
pub fn answer_stop(pane: &Pane, e: &HerdrError) -> Done {
    match e {
        HerdrError::ScreenStop { keys_sent: false } => {
            Done::new("screen_changed", Some("The question on screen changed before the answer went in. Nothing was sent."))
        }
        HerdrError::ScreenStop { keys_sent: true } => Done::new(
            "screen_changed",
            Some("The question on screen changed while answering. Some keys may already be in: check the terminal."),
        ),
        HerdrError::KeyGateStopSent => agent_changed_after_keys(),
        _ => refused(pane),
    }
}
/// Another agent (or the input level) stopped the keys after some went in: the screen may have moved.
pub fn agent_changed_after_keys() -> Done {
    Done::new("changed", Some("Another agent is in this pane now. Some keys may already be in: check the terminal."))
}
pub fn already_answered() -> Done {
    Done::new("answered", Some("this approval was already answered; waiting for the agent to move on"))
}
/// Another press of this prompt (another view, or a double key) was being handled: nothing went out from this one.
pub fn busy() -> Done {
    Done::new("busy", Some("Another press was being handled at the same moment, so this one sent nothing. Press again."))
}

pub enum Current {
    /// `pending`: the log's pending call, passed to `respond_if_open` (which matches it with the box again).
    Approval { id: String, title: String, command: String, tool: String, pending: Option<PermissionRequest> },
    Question(QuestionRequest),
}

pub fn current<S: PaneScreen + ?Sized>(pane: &Pane, screen: &S, log: Option<&Path>) -> Option<Current> {
    look(pane, screen, log).0
}

/// `.1`: the screen was read and the approval rules ran on it (a failed read is no evidence of anything).
/// The items of the log's end, as the chat shows it first; none when it cannot be read.
pub fn log_items(log: &Path) -> Vec<ConversationItem> {
    tail::read_last(log, tail::items_of).map(|(_, items)| items).unwrap_or_default()
}

pub fn look<S: PaneScreen + ?Sized>(pane: &Pane, screen: &S, log: Option<&Path>) -> (Option<Current>, bool) {
    let Some(agent) = &pane.agent else { return (None, false) };
    let items = log.map(log_items).unwrap_or_default();
    let (mut perm, mut question): (Option<PermissionRequest>, Option<QuestionRequest>) = (None, None);
    for it in items.iter().rev() {
        match &it.kind {
            ItemKind::PermissionRequest(p) if perm.is_none() && p.state == PermState::Pending => perm = Some(p.clone()),
            ItemKind::Question(q) if question.is_none() && q.state == QuestionState::Pending => question = Some(q.clone()),
            _ => {}
        }
    }
    // The app's rules: the card is the prompt box on screen; the log's call only when it is that box (same tool and
    // command). A log that lags the screen still names the call before, and its id must never answer the next prompt.
    let mut read = false;
    if approval::check_approval(Some(agent), perm.is_some()) {
        if let Ok(text) = screen.visible_text(&pane.id) {
            read = true;
            let state = PaneState {
                agent_kind: agent.kind.clone(),
                blocked: agent.status == AgentStatus::Blocked,
                pending_tool_use_id: perm.as_ref().map(|p| p.tool_use_id.clone()),
                screen: text.clone(),
                pending_tool: perm.as_ref().map(|p| p.tool_name.clone()),
                pending_command: perm.as_ref().map(|p| p.command.clone()),
            };
            if approval::prompt(&state, true).is_some() {
                let on_screen = approval::screen_request(&text, &agent.kind);
                if let Some(card) = approval::card_request(perm.as_ref(), on_screen.as_ref()) {
                    let title = if card.title.is_empty() { "Approval needed".to_string() } else { card.title.clone() };
                    return (
                        Some(Current::Approval { id: card.tool_use_id, title, command: card.command, tool: card.tool_name, pending: perm }),
                        true,
                    );
                }
            }
        }
    }
    // A question in the log: answered by a message (Codex async) any time, or by keys while the agent waits.
    if let Some(q) = question {
        if q.delivery == Delivery::Message || agent.status == AgentStatus::Blocked {
            return (Some(Current::Question(q)), read);
        }
    }
    if approval::read_question(Some(agent)) {
        if let Ok(Some(q)) = question::pending_question(screen, &pane.id) {
            return (Some(Current::Question(q)), read);
        }
    }
    (None, read)
}

/// The card's `blocked` line (`question::review_blocked`, the rule `answer` refuses with): Some when two distinct
/// answers would look identical on the terminal's review screen. None while questions are unread (`answer` reads them
/// first).
pub const REVIEW_LABELS: &str = "Two answers here would look identical on the review screen. Answer in the terminal.";
pub const REVIEW_PICKS: &str = "This selection looks the same as another choice on the review screen. Change a selection, or answer in the terminal.";
pub const REVIEW_OWN: &str = "Your own answer would look the same as another choice on the review screen. Change it, or answer in the terminal.";
pub const REVIEW_CUT: &str = "An option is too long for one line on the screen, so the review screen cannot be checked. Answer in the terminal.";

pub fn review_note(q: &QuestionRequest, answers: &[QuestionAnswer]) -> Option<String> {
    if q.unread() > 0 {
        return None;
    }
    question::review_collision(q, answers).map(|kind| {
        match kind {
            question::CollisionKind::Labels => REVIEW_LABELS,
            question::CollisionKind::Picks => REVIEW_PICKS,
            question::CollisionKind::Own => REVIEW_OWN,
            question::CollisionKind::Cut => REVIEW_CUT,
        }
        .into()
    })
}

/// `all`: for a question with more behind it, walk the picker's tabs first (keys, on the owner's click).
pub fn card<S: PaneScreen + ?Sized>(pane: &Pane, screen: &S, log: Option<&Path>, all: bool, cache: Option<&Path>) -> Card {
    card_with_question(pane, screen, log, all, cache, &[], None)
}

/// `card`, with the answers the mod has so far (`card --answers`): `blocked` covers the person's own answers too.
pub fn card_with<S: PaneScreen + ?Sized>(pane: &Pane, screen: &S, log: Option<&Path>, all: bool, cache: Option<&Path>, answers: &[QuestionAnswer]) -> Card {
    card_with_question(pane, screen, log, all, cache, answers, None)
}

/// `card`, optionally reusing a full question set kept from an earlier "Show all" (`--question`) so `blocked`
/// can be re-evaluated against `answers` without sending keys to walk tabs again.
pub fn card_with_question<S: PaneScreen + ?Sized>(
    pane: &Pane,
    screen: &S,
    log: Option<&Path>,
    all: bool,
    cache: Option<&Path>,
    answers: &[QuestionAnswer],
    full: Option<&FeedQuestion>,
) -> Card {
    let (mut now, read) = look(pane, screen, log);
    if all {
        if let Some(Current::Question(q)) = &now {
            if q.unread() > 0 {
                if let Ok(Some(full_q)) = question::load_all_questions(screen, &pane.id, Some(&gate(pane)), Some(q)) {
                    now = Some(Current::Question(full_q));
                }
            }
        }
    } else if let (Some(Current::Question(q)), Some(fq)) = (&now, full) {
        if q.unread() > 0 {
            if let Some(restored) = restore_full_question(q, fq) {
                now = Some(Current::Question(restored));
            }
        }
    }
    // The claims of prompts that surely left the screen go (only after a read that worked); one still there shows
    // as answered.
    let answered = FeedAnswered::new(cache);
    let blocked = pane.agent.as_ref().is_some_and(|a| a.status == AgentStatus::Blocked);
    if read {
        match &now {
            Some(Current::Approval { command, tool, .. }) => answered.seen(&pane.id, Some((tool, command))),
            _ => answered.seen(&pane.id, None),
        }
    }
    match now {
        Some(Current::Approval { id, title, command, tool, .. }) => {
            let claimed = answered.is_claimed(&pane.id, &id, &tool, &command, blocked, SystemTime::now());
            Card {
                t: "card",
                kind: Some("approval".into()),
                request: Some(id),
                title: Some(title),
                command: Some(rows::cut(&command, rows::TEXT_CAP)),
                tool: Some(tool),
                answered: claimed.then_some(true),
                ..Default::default()
            }
        }
        Some(Current::Question(q)) => {
            let row = rows::row(&ConversationItem { id: q.tool_use_id.clone(), kind: ItemKind::Question(q.clone()), ..Default::default() });
            Card {
                t: "card",
                kind: Some("question".into()),
                request: Some(q.tool_use_id.clone()),
                question: row.question,
                unread: Some(q.unread()),
                blocked: review_note(&q, answers),
                ..Default::default()
            }
        }
        None => Card::none(),
    }
}

pub fn approve<S: PaneScreen + ?Sized>(pane: &Pane, screen: &S, log: Option<&Path>, request: &str, allow: bool, cache: Option<&Path>) -> Done {
    let changed = || Done::new("changed", Some("the approval on screen is not the one shown"));
    let Some(agent) = &pane.agent else { return changed() };
    let Some(Current::Approval { id, command, tool, pending, .. }) = current(pane, screen, log) else { return changed() };
    if id != request {
        return changed();
    }
    if !keygate::passes(screen, Some(&gate(pane)), &pane.id, None, None) {
        return refused(pane);
    }
    // One answer per prompt, across runs and views: claimed before the key; kept when the key went out or may still
    // land; given back when nothing went out.
    let answered = FeedAnswered::new(cache);
    let blocked = agent.status == AgentStatus::Blocked;
    match answered.claim(&pane.id, &id, &tool, &command, blocked, SystemTime::now()) {
        Claim::Got => {}
        Claim::Taken => return already_answered(),
        Claim::Busy => return busy(),
    }
    // The screen is read again right before the key, and the key goes only while the box is still this id.
    match approval::respond_if_open(screen, &pane.id, &id, allow, &agent.kind, blocked, pending.as_ref(), Some(&gate(pane))) {
        Ok(true) => Done::new("sent", None),
        Ok(false) => {
            answered.release(&pane.id, &id);
            Done::new("changed", Some("the prompt on screen is not the one shown"))
        }
        Err(HerdrError::KeyGateStopSent) => {
            // A grok Down went, then the gate said no before Enter: nothing was answered, but the focus moved.
            answered.release(&pane.id, &id);
            agent_changed_after_keys()
        }
        Err(HerdrError::Timeout(_)) => {
            // hc may still hold the key for its typing-quiet rule: not "nothing sent". The claim stays while blocked.
            answered.hold(&pane.id, &id);
            Done::new("unconfirmed", Some("no answer in time; the key may still arrive"))
        }
        Err(_) => {
            answered.release(&pane.id, &id);
            Done::new("failed", Some("herdr-core did not take the keys"))
        }
    }
}

/// `[{"picks":[0]}, {"picks":[], "other":"text"}]`: one per question, option indexes from 0.
pub fn parse_answers(json: &str) -> Option<Vec<QuestionAnswer>> {
    let v: Value = serde_json::from_str(json).ok()?;
    let a = v.as_array()?;
    let mut out = vec![];
    for o in a {
        let o = o.as_object()?;
        let picks = match o.get("picks") {
            None => vec![],
            Some(p) => {
                let arr = p.as_array()?;
                let mut v = vec![];
                for x in arr {
                    // Swift `as? [Int]`: whole numbers only. A negative index is out of range, as Swift then finds it
                    // (no option has it): it maps to `usize::MAX`, which every answer path refuses. Nothing is sent.
                    let n = x.as_i64().or_else(|| x.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))?;
                    v.push(usize::try_from(n).unwrap_or(usize::MAX));
                }
                v
            }
        };
        let other = o.get("other").and_then(Value::as_str).map(String::from);
        out.push(QuestionAnswer { picks, other });
    }
    Some(out)
}

pub fn parse_question(raw: &str) -> Option<FeedQuestion> {
    serde_json::from_str::<FeedQuestion>(raw).ok()
}

fn restore_full_question(q: &QuestionRequest, fq: &FeedQuestion) -> Option<QuestionRequest> {
    if fq.tool_use_id != q.tool_use_id || fq.questions.is_empty() || fq.questions.len() < q.questions.len() {
        return None;
    }
    if !q.headers.is_empty() && !fq.questions.iter().map(|x| x.header.as_str()).eq(q.headers.iter().map(String::as_str)) {
        return None;
    }
    let visible_matches = q.questions.iter().all(|vis| {
        fq.questions.iter().any(|x| {
            x.text == vis.text
                && x.multi == vis.multi_select
                && x.options.len() == vis.options.len()
                && x.options.iter().zip(&vis.options).all(|(a, b)| a.label == b.label && a.recommended == b.recommended)
        })
    });
    if !visible_matches {
        return None;
    }
    Some(QuestionRequest {
        tool_use_id: q.tool_use_id.clone(),
        agent: q.agent.clone(),
        delivery: q.delivery,
        headers: if q.headers.is_empty() {
            fq.questions.iter().map(|x| x.header.clone()).collect()
        } else {
            q.headers.clone()
        },
        state: q.state.clone(),
        questions: fq
            .questions
            .iter()
            .map(|x| Question {
                id: if x.id.is_empty() { x.text.clone() } else { x.id.clone() },
                header: x.header.clone(),
                text: x.text.clone(),
                options: x
                    .options
                    .iter()
                    .map(|o| QOption { label: o.label.clone(), detail: o.detail.clone(), recommended: o.recommended })
                    .collect(),
                multi_select: x.multi,
                cut_labels: x.cut_labels,
            })
            .collect(),
    })
}

pub fn answer<S: PaneScreen + ?Sized>(pane: &Pane, screen: &S, log: Option<&Path>, request: &str, answers: &[QuestionAnswer]) -> Done {
    let Some(Current::Question(mut q)) = current(pane, screen, log) else {
        return Done::new("changed", Some("the question on screen is not the one shown"));
    };
    if q.tool_use_id != request {
        return Done::new("changed", Some("the question on screen is not the one shown"));
    }
    let g = gate(pane);
    let r = (|| -> Result<Option<Done>, HerdrError> {
        if q.unread() > 0 {
            match question::load_all_questions(screen, &pane.id, Some(&g), Some(&q))? {
                Some(all) => q = all,
                None => return Ok(Some(Done::new("changed", Some("the question went away")))),
            }
        }
        if answers.len() != q.questions.len() {
            return Ok(Some(Done::new("failed", Some(&format!("{} answers for {} questions", answers.len(), q.questions.len())))));
        }
        question::answer_question(screen, &pane.id, &q, answers, Some(&g))?;
        Ok(None)
    })();
    match r {
        Ok(Some(d)) => d,
        Ok(None) => Done::new("sent", None),
        Err(e @ (HerdrError::KeyGateStop | HerdrError::KeyGateStopSent | HerdrError::ScreenStop { .. })) => answer_stop(pane, &e),
        Err(HerdrError::Question(QuestionFailure::NotOnScreen)) => Done::new("changed", Some("the question is not on screen")),
        Err(e) => Done::new("failed", Some(&e.to_string())),
    }
}

/// The composer: the text, with each file in `files` named in it. `was`: the locate cache entry this terminal had
/// before the send looked its log up again.
#[allow(clippy::too_many_arguments)]
pub fn send(pane: &Pane, client: &HcClient, text: &str, files: &[String], log: Option<&Path>, expect_kind: Option<&str>, expect_path: Option<&str>, was: Option<&crate::locate::Entry>) -> Done {
    // The agent the owner was reading: another agent, or a new conversation, in this terminal now gets nothing.
    if let Some(k) = expect_kind {
        if Some(k) != pane.agent.as_ref().map(|a| a.kind.as_str()) {
            return agent_changed();
        }
    }
    if let Some(p) = expect_path {
        if Some(p.to_string()) != log.map(|l| l.to_string_lossy().into_owned()) {
            // The same agent process wrote the log the chat showed (`/clear`, `/resume`), and a log was found now: a new
            // conversation. Still nothing is sent: the text was written for the conversation the chat showed.
            let kind = pane.agent.as_ref().map(|a| a.kind.as_str()).unwrap_or("");
            if log.is_some() && was.is_some_and(|w| crate::locate::same_agent(w, pane, kind, p)) {
                return new_conversation();
            }
            return Done::new("changed", Some("another agent or conversation is in this pane now; nothing was sent"));
        }
    }
    // A screen command sent bare ("/model"): the chat cannot show its screen, so it is not sent (the mod checks too;
    // this covers the phone page and other callers). With files the text is not bare.
    if files.is_empty() {
        if let Some(note) = pane.agent.as_ref().and_then(|a| crate::commands::opens_screen(&a.kind, text, std::env::var_os("HOME").map(std::path::PathBuf::from).as_deref())) {
            return Done::new("opens_screen", Some(&note));
        }
    }
    if !keygate::passes(client, Some(&gate(pane)), &pane.id, None, None) {
        return refused(pane);
    }
    // The text would go after what is in the agent's box ("/" + "/status" = "//status"): that is set aside first, or
    // the send is refused (`room`). A box not found, an agent not read, or no screen: it goes as before.
    let kind = pane.agent.as_ref().map(|a| a.kind.as_str()).unwrap_or("");
    let suggests = || kind == "claude" && claude_suggests(std::env::var_os("HOME").map(std::path::PathBuf::from).as_deref());
    let typed = |screen: &str| match crate::queue::box_has_text(kind, screen) {
        _ if kind == "codex" && crate::queue::codex_menu(screen) => Some(true),
        None if kind == "claude" && crate::queue::claude_shell(screen) => Some(true),
        Some(true) => Some(!(suggests() && dim_suggestion(client, &pane.id, screen))),
        other => other,
    };
    let room = match crate::room::make(client, pane, &typed) {
        Ok(r) => r,
        Err(crate::room::No::Agent) => return refused(pane),
        Err(crate::room::No::Text) => {
            let two = kind == "claude" && client.visible_text(&pane.id).is_ok_and(|s| crate::room::set_aside(&s));
            return if two { Done::new("box_not_empty", Some(TWO_DRAFTS)) } else { not_free(client, pane, kind) };
        }
    };
    // That took time: another agent may have come in meanwhile. Gate again before typing.
    if !keygate::passes(client, Some(&gate(pane)), &pane.id, None, None) {
        return refused(pane);
    }
    let failed = || Done::new("failed", Some("herdr-core did not take the text"));
    let once = |text: &str| {
        if kind == "codex" && files.is_empty() {
            return crate::codex_send::send(client, pane, text);
        }
        match client.send(text, &pane.id) {
            Ok(()) => Done::new("sent", None),
            Err(HerdrError::Timeout(_)) => Done::new("unconfirmed", Some("no answer in time; the text may still arrive")),
            Err(e) if e.still_starting() => starting(),
            Err(_) => failed(),
        }
    };
    let done = client.placed(text, &pane.id, files).map_or_else(failed, |text| {
        let until = Instant::now() + STARTING;
        loop {
            let d = once(&text);
            if d.result != "starting" {
                return d;
            }
            if Instant::now() >= until {
                return Done::new("failed", Some(STILL_STARTING));
            }
            // Nothing was typed. Once more in a moment, when it is still the same agent with an empty box.
            std::thread::sleep(STARTING_AGAIN);
            if !keygate::passes(client, Some(&gate(pane)), &pane.id, None, None) {
                return refused(pane);
            }
            if client.visible_text(&pane.id).is_ok_and(|s| typed(&s) == Some(true)) {
                return not_free(client, pane, kind);
            }
        }
    });
    // Not after "unconfirmed": the message may still be on its way into the box.
    if room == crate::room::Room::Kept && done.result != "unconfirmed" {
        crate::room::give_back(client, pane);
    }
    done
}

/// A program that just started (Codex 0.180.0: about 5 s): hc waits some seconds itself, then says so. The send tries
/// again this long; the caller waits 30 s at most.
const STARTING: Duration = Duration::from_secs(10);
const STARTING_AGAIN: Duration = Duration::from_millis(500);
const STILL_STARTING: &str = "The agent is still starting. Nothing was sent. Try again in a moment.";
/// `send`'s own word for it, never its answer.
pub(crate) fn starting() -> Done {
    Done::new("starting", Some(STILL_STARTING))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hooked(questions: Value) -> QuestionRequest {
        let mut q = question::claude("toolu_R", json!({ "questions": questions }).as_object().unwrap()).unwrap();
        q.headers = vec![];
        q
    }
    fn two(a: &str, b: &str) -> QuestionRequest {
        hooked(json!([{"question":"First?","header":"One","multiSelect":true,"options":[{"label":a,"description":""},{"label":b,"description":""}]},
            {"question":"Second?","header":"Two","multiSelect":false,"options":[{"label":"C","description":""},{"label":"D","description":""}]}]))
    }
    fn own(text: &str) -> Vec<QuestionAnswer> {
        vec![QuestionAnswer { picks: vec![], other: Some(text.into()) }, QuestionAnswer::default()]
    }

    // Issue #11, item 4: the card says so before Send, with the rule `answer` refuses with.
    #[test]
    fn review_note_before_send() {
        let three = hooked(json!([
            {"question":"First?","header":"One","multiSelect":true,"options":[{"label":"x, y","description":""},{"label":"x","description":""},{"label":"y","description":""}]},
            {"question":"Second?","header":"Two","multiSelect":false,"options":[{"label":"C","description":""},{"label":"D","description":""}]}
        ]));
        assert_eq!(review_note(&three, &[]).as_deref(), Some(REVIEW_LABELS), "a comma label with split siblings: blocked from the start");
        assert_eq!(review_note(&two("A B", "AB"), &own("fine")), None, "own('fine') does not collide with colliding option labels");
        assert_eq!(review_note(&two("A", "B"), &[]), None, "clean labels: Send stays on");
        assert_eq!(review_note(&two("A", "B"), &own("x, y")), None, "own answer with non-colliding comma is allowed");
        assert_eq!(review_note(&two("A", "B"), &own("A, B")).as_deref(), Some(REVIEW_OWN), "own answer colliding with [A, B]");
        assert_eq!(review_note(&two("A", "B"), &own("  B ")).as_deref(), Some(REVIEW_OWN), "own answer alike an option");
        assert_eq!(review_note(&two("A", "B"), &own("olive")), None, "a clean own answer");
        // It is the answer's refusal: the same answers, the same verdict.
        for (q, a) in [(three.clone(), vec![]), (two("A", "B"), own("A, B")), (two("A", "B"), own("olive"))] {
            assert_eq!(review_note(&q, &a).is_some(), question::review_blocked(&q, &a));
        }
        // Round 5 P2 (1): a screen read whose labels may be cut (a wrapped label).
        let mut cut = two("A", "B");
        cut.questions[0].cut_labels = true;
        assert_eq!(review_note(&cut, &[]).as_deref(), Some(REVIEW_CUT), "a cut label: blocked from the start");
        let mut unread = two("A B", "AB");
        unread.headers = vec!["One".into(), "Two".into(), "Three".into()];
        assert_eq!(review_note(&unread, &[]), None, "questions unread: answer reads them first");
    }

    // Codex R1 on round 5: the full question set kept by "Show all" goes back through `--question` on the next
    // poll; a cut label must still block there, as `answer` does.
    #[test]
    fn full_question_keeps_cut_labels() {
        let mut cut = two("A", "B");
        cut.questions[0].cut_labels = true;
        let raw = serde_json::to_string(&crate::rows::question(&cut)).unwrap();
        let fq = parse_question(&raw).unwrap();
        let back = restore_full_question(&cut, &fq).unwrap();
        assert!(back.questions[0].cut_labels && !back.questions[1].cut_labels, "the flag goes there and back");
        assert_eq!(review_note(&back, &[]).as_deref(), Some(REVIEW_CUT), "still blocked after the poll");
        let plain = crate::rows::question(&two("A", "B"));
        assert!(!serde_json::to_string(&plain).unwrap().contains("cutLabels"), "no cut label: the JSON is as before");
    }

    #[test]
    fn review_note_exact_cases_red() {
        // Screen 2: multi-select comma option + split siblings
        let red_blue = hooked(json!([
            {"question":"Pick?","header":"C","multiSelect":true,"options":[{"label":"Red, Blue","description":""},{"label":"Red","description":""},{"label":"Blue","description":""}]},
            {"question":"More?","header":"M","multiSelect":false,"options":[{"label":"X","description":""},{"label":"Y","description":""}]}
        ]));
        assert_eq!(
            review_note(&red_blue, &[QuestionAnswer { picks: vec![0], other: None }, QuestionAnswer { picks: vec![0], other: None }]),
            None,
            "Screen 2: picking quoted 'Red, Blue' alone must clear blocked note"
        );
        // Round 3 P2 conservative pre-flight
        assert_eq!(
            review_note(&red_blue, &[QuestionAnswer { picks: vec![1, 2], other: None }, QuestionAnswer { picks: vec![0], other: None }]).as_deref(),
            Some(REVIEW_PICKS),
            "Round 3 P2: [Red, Blue] stays conservatively blocked as REVIEW_PICKS"
        );

        // screen- request must not bypass review_note
        let mut screen_ab = two("A B", "AB");
        screen_ab.tool_use_id = "screen-ab".into();
        assert_eq!(review_note(&screen_ab, &[]).as_deref(), Some(REVIEW_LABELS), "screen- request with colliding labels warns");
        assert_eq!(review_note(&screen_ab, &own("fine")), None, "screen- non-colliding Other is allowed");

        // Duplicate labels ['Yes', 'Yes', 'No'] partial / empty / [0] / [2]
        let yes_no = hooked(json!([
            {"question":"Q1?","header":"H1","multiSelect":false,"options":[{"label":"Yes","description":""},{"label":"Yes","description":""},{"label":"No","description":""}]},
            {"question":"Q2?","header":"H2","multiSelect":false,"options":[{"label":"A","description":""},{"label":"B","description":""}]}
        ]));
        assert_eq!(review_note(&yes_no, &[]).as_deref(), Some(REVIEW_LABELS));
        assert_eq!(
            review_note(&yes_no, &[QuestionAnswer { picks: vec![2], other: None }, QuestionAnswer::default()]),
            None,
            "partial [2] ('No') clears the blocked note"
        );
        assert_eq!(
            review_note(&yes_no, &[QuestionAnswer { picks: vec![0], other: None }, QuestionAnswer::default()]).as_deref(),
            Some(REVIEW_PICKS),
            "partial [0] ('Yes') still warns with REVIEW_PICKS"
        );

        // New wording (§4.2)
        assert_eq!(REVIEW_LABELS, "Two answers here would look identical on the review screen. Answer in the terminal.");
        assert_eq!(REVIEW_PICKS, "This selection looks the same as another choice on the review screen. Change a selection, or answer in the terminal.");
        assert_eq!(REVIEW_OWN, "Your own answer would look the same as another choice on the review screen. Change it, or answer in the terminal.");
    }

    #[test]
    fn card_with_question_rechecks_blocked_without_keys() {
        let pane = Pane {
            id: "t1".into(),
            terminal_id: "t1".into(),
            cwd: "/tmp".into(),
            agent: Some(Agent::new("t1", "claude", AgentStatus::Blocked)),
            ..Default::default()
        };
        let screen_text = [
            "←  ☐ One  ☐ Two  ✔ Submit  →",
            "Q1?",
            "❯ 1. Yes",
            "  2. Yes",
            "  3. No",
            "  4. Type something.",
            "────────────────────────",
            "  5. Chat about this",
            "",
            "Enter to select · ↑/↓ to navigate · Esc to cancel",
        ]
        .join("\n");
        let scr = herdr_core::fake::FakeScreen::new(vec![], vec![&screen_text]);

        let first_only = card(&pane, &scr, None, false, None);
        let reads_per_card = *scr.reads.borrow();
        assert_eq!(first_only.unread, Some(1));
        assert_eq!(first_only.blocked, None);
        let req_id = first_only.request.clone().expect("screen request");
        assert!(req_id.starts_with("screen-"));

        let full_fq: FeedQuestion = serde_json::from_value(json!({
            "toolUseId": req_id,
            "agent": "claude",
            "delivery": "picker",
            "state": "pending",
            "questions": [
                {"id":"Q1?","header":"One","text":"Q1?","multi":false,"options":[{"label":"Yes"},{"label":"Yes"},{"label":"No"}]},
                {"id":"Q2?","header":"Two","text":"Q2?","multi":false,"options":[{"label":"A"},{"label":"B"}]}
            ]
        }))
        .unwrap();

        let empty_pick = card_with_question(&pane, &scr, None, false, None, &[], Some(&full_fq));
        assert_eq!(empty_pick.unread, Some(0));
        assert_eq!(empty_pick.blocked.as_deref(), Some(REVIEW_LABELS));

        let safe_pick = card_with_question(
            &pane,
            &scr,
            None,
            false,
            None,
            &[QuestionAnswer { picks: vec![2], other: None }, QuestionAnswer::default()],
            Some(&full_fq),
        );
        assert_eq!(safe_pick.unread, Some(0));
        assert_eq!(safe_pick.blocked, None, "unique 'No' clears blocked without sending keys");

        let bad_pick = card_with_question(
            &pane,
            &scr,
            None,
            false,
            None,
            &[QuestionAnswer { picks: vec![0], other: None }, QuestionAnswer::default()],
            Some(&full_fq),
        );
        assert_eq!(bad_pick.blocked.as_deref(), Some(REVIEW_PICKS));

        let mut wrong_id = full_fq.clone();
        wrong_id.tool_use_id = "screen-other".into();
        let ignored = card_with_question(&pane, &scr, None, false, None, &[], Some(&wrong_id));
        assert_eq!(ignored.unread, Some(1), "mismatched request id falls back to screen");

        assert!(scr.sent.borrow().is_empty(), "re-checking blocked sends zero keys");
        assert_eq!(*scr.reads.borrow(), reads_per_card * 5, "no extra screen reads beyond look() per card call");
    }
}
