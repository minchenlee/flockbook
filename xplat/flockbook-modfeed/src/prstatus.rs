//! `pr-status`: what GitHub says about one pull request (its checks, its review state, the review comments not yet
//! resolved), for the PR rows of the Resources window. The helper runs the person's own `gh` (one GraphQL read, with
//! the login `gh` already has); it stores no token and writes nothing. Without `gh`, or not signed in, it says so.

use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What `pr-status` says while the setting is off.
pub const PR_STATUS_OFF: &str = "PR status is off. To change it: Flockbook settings, PR status: On.";
const GH_TIMEOUT: Duration = Duration::from_secs(20);
/// The failing checks and the open review comments listed, at most.
const LIST_MAX: usize = 10;
const TEXT_CHARS: usize = 200;

const QUERY: &str = "query($o:String!,$r:String!,$n:Int!){repository(owner:$o,name:$r){pullRequest(number:$n){\
number title url state isDraft reviewDecision mergeable headRefName \
reviewThreads(first:100){nodes{isResolved isOutdated path line comments(first:1){nodes{author{login} body}}}} \
latestReviews(first:20){nodes{author{login} state}} \
commits(last:1){nodes{commit{statusCheckRollup{state contexts(first:100){nodes{__typename \
... on CheckRun{name status conclusion detailsUrl} ... on StatusContext{context state targetUrl}}}}}}}}}}";

/// A pull request address: `https://github.com/<owner>/<repo>/pull/<n>`, with anything after the number ignored.
#[derive(Debug, PartialEq, Clone)]
pub struct PrRef {
    pub owner: String,
    pub repo: String,
    pub number: u64,
}

fn name_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Only github.com, only plain owner and repository names, only a number: nothing else reaches `gh`.
pub fn parse_url(url: &str) -> Option<PrRef> {
    let rest = url.strip_prefix("https://github.com/")?;
    let rest = rest.split(['?', '#']).next()?;
    let mut seg = rest.split('/');
    let (owner, repo, pull, n) = (seg.next()?, seg.next()?, seg.next()?, seg.next()?);
    if pull != "pull" || !name_ok(owner) || !name_ok(repo) || n.is_empty() || n.len() > 9 || !n.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(PrRef { owner: owner.into(), repo: repo.into(), number: n.parse().ok()? })
}

/// A line of a comment as plain words: without pictures (`![alt](address)`, a review bot's badge), HTML tags
/// (`<sub>`) and the stars of bold text.
pub fn plain(line: &str) -> String {
    let c: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '!' && c.get(i + 1) == Some(&'[') {
            let close = c[i..].iter().position(|x| *x == ']').map(|j| i + j);
            let end = close.filter(|j| c.get(j + 1) == Some(&'(')).and_then(|j| c[j..].iter().position(|x| *x == ')').map(|k| j + k));
            if let Some(end) = end {
                i = end + 1;
                continue;
            }
        }
        if c[i] == '<' && c.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic() || *n == '/') {
            if let Some(j) = c[i..].iter().position(|x| *x == '>') {
                i += j + 1;
                continue;
            }
        }
        if c[i] == '*' && c.get(i + 1) == Some(&'*') {
            i += 2;
            continue;
        }
        out.push(c[i]);
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cut(s: &str) -> String {
    let line = s.lines().map(plain).find(|l| !l.is_empty()).unwrap_or_default();
    if line.chars().count() <= TEXT_CHARS {
        return line;
    }
    let mut t: String = line.chars().take(TEXT_CHARS).collect();
    t.push('…');
    t
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// One check's outcome: "passed", "failed", "pending" or "skipped".
fn outcome(node: &Value) -> &'static str {
    if text(node, "__typename") == "StatusContext" {
        return match text(node, "state") {
            "SUCCESS" => "passed",
            "FAILURE" | "ERROR" => "failed",
            _ => "pending",
        };
    }
    if text(node, "status") != "COMPLETED" {
        return "pending";
    }
    match text(node, "conclusion") {
        "SUCCESS" => "passed",
        "NEUTRAL" | "SKIPPED" => "skipped",
        _ => "failed",
    }
}

/// The `pr` line from GitHub's answer (`gh api graphql`). None when the answer has no pull request.
pub fn line(answer: &Value, r: &PrRef) -> Option<Value> {
    let pr = answer.pointer("/data/repository/pullRequest").filter(|p| p.is_object())?;
    let nodes = |p: &str| pr.pointer(p).and_then(Value::as_array).cloned().unwrap_or_default();

    let checks = nodes("/commits/nodes/0/commit/statusCheckRollup/contexts/nodes");
    let (mut passed, mut failed, mut pending, mut skipped) = (0, 0, 0, 0);
    let mut failing = vec![];
    for c in &checks {
        match outcome(c) {
            "passed" => passed += 1,
            "skipped" => skipped += 1,
            "pending" => pending += 1,
            _ => {
                failed += 1;
                if failing.len() < LIST_MAX {
                    let stat = text(c, "__typename") == "StatusContext";
                    failing.push(json!({"name": text(c, if stat { "context" } else { "name" }), "url": c.get(if stat { "targetUrl" } else { "detailsUrl" }).and_then(Value::as_str)}));
                }
            }
        }
    }
    // GitHub's own verdict over every check: the list above is the first 100 only, so a failure or a running check
    // past them still counts (as one, without a name).
    match pr.pointer("/commits/nodes/0/commit/statusCheckRollup/state").and_then(Value::as_str) {
        Some("FAILURE" | "ERROR") if failed == 0 => {
            failed = 1;
            failing.push(json!({"name": "a check past the first 100", "url": null}));
        }
        Some("PENDING" | "EXPECTED") if failed == 0 && pending == 0 => pending = 1,
        _ => {}
    }
    let check_state = if failed > 0 {
        "failure"
    } else if pending > 0 {
        "pending"
    } else if passed > 0 {
        "success"
    } else {
        "none"
    };

    let open: Vec<Value> = nodes("/reviewThreads/nodes").into_iter().filter(|t| t.get("isResolved").and_then(Value::as_bool) == Some(false)).collect();
    let items: Vec<Value> = open
        .iter()
        .take(LIST_MAX)
        .map(|t| {
            let first = t.pointer("/comments/nodes/0").cloned().unwrap_or(Value::Null);
            json!({
                "path": t.get("path").and_then(Value::as_str),
                "line": t.get("line").and_then(Value::as_u64),
                "outdated": t.get("isOutdated").and_then(Value::as_bool) == Some(true),
                "author": first.pointer("/author/login").and_then(Value::as_str),
                "text": cut(text(&first, "body")),
            })
        })
        .collect();

    let reviews: Vec<Value> = nodes("/latestReviews/nodes")
        .iter()
        .filter(|v| matches!(text(v, "state"), "APPROVED" | "CHANGES_REQUESTED"))
        .map(|v| json!({"author": v.pointer("/author/login").and_then(Value::as_str), "state": text(v, "state").to_lowercase()}))
        .collect();
    let review = match text(pr, "reviewDecision") {
        "APPROVED" => "approved",
        "CHANGES_REQUESTED" => "changes_requested",
        "REVIEW_REQUIRED" => "review_required",
        _ => "none",
    };
    let state = match text(pr, "state") {
        "MERGED" => "merged",
        "CLOSED" => "closed",
        _ => "open",
    };
    let mergeable = match text(pr, "mergeable") {
        "MERGEABLE" => "mergeable",
        "CONFLICTING" => "conflicting",
        _ => "unknown",
    };
    Some(json!({
        "type": "pr",
        "url": format!("https://github.com/{}/{}/pull/{}", r.owner, r.repo, r.number),
        "repo": format!("{}/{}", r.owner, r.repo),
        "number": r.number,
        "title": text(pr, "title"),
        "branch": pr.get("headRefName").and_then(Value::as_str),
        "state": state,
        "draft": pr.get("isDraft").and_then(Value::as_bool) == Some(true),
        "review": review,
        "reviews": reviews,
        "mergeable": mergeable,
        "checks": {"state": check_state, "passed": passed, "failed": failed, "pending": pending, "skipped": skipped, "failing": failing},
        "threads": {"unresolved": open.len(), "items": items},
    }))
}

/// Where `gh` is: `$FLOCKBOOK_GH` (tests), else `gh` on PATH, else Homebrew's places (an app started from the Dock
/// has a short PATH).
fn programs(env_gh: Option<String>) -> Vec<PathBuf> {
    if let Some(p) = env_gh.filter(|p| !p.is_empty()) {
        return vec![PathBuf::from(p)];
    }
    vec![PathBuf::from("gh"), PathBuf::from("/opt/homebrew/bin/gh"), PathBuf::from("/usr/local/bin/gh")]
}

/// Runs `gh` with `args` for at most `GH_TIMEOUT`. Err: (`no-gh` | `gh-failed`, why).
fn gh(args: &[String]) -> Result<Vec<u8>, (&'static str, String)> {
    let mut child = None;
    for p in programs(std::env::var("FLOCKBOOK_GH").ok()) {
        let spawned = Command::new(&p)
            .args(args)
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        if let Ok(c) = spawned {
            child = Some(c);
            break;
        }
    }
    let Some(mut child) = child else {
        return Err(("no-gh", "GitHub's command line tool (gh) is not installed here. Install it and run: gh auth login".into()));
    };
    // The pipes are read on their own threads, so a long answer does not block the program.
    let read = |mut pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = vec![];
            if let Some(p) = pipe.as_mut() {
                let _ = p.take(8 * 1024 * 1024).read_to_end(&mut buf);
            }
            buf
        })
    };
    let out = read(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err = read(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() < GH_TIMEOUT => std::thread::sleep(Duration::from_millis(40)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(("gh-failed", format!("gh did not answer in {} s.", GH_TIMEOUT.as_secs())));
            }
        }
    };
    let stdout = out.join().unwrap_or_default();
    let stderr = String::from_utf8_lossy(&err.join().unwrap_or_default()).into_owned();
    if !status.success() {
        let why = stderr.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("gh failed.");
        return Err(("gh-failed", cut(why)));
    }
    Ok(stdout)
}

/// The `pr` line for `url`, or (code, message): `bad-url`, `no-gh`, `gh-failed`.
pub fn run(url: &str) -> Result<Value, (&'static str, String)> {
    let Some(r) = parse_url(url) else { return Err(("bad-url", "Not a GitHub pull request address.".into())) };
    let args: Vec<String> = ["api", "graphql", "-f", &format!("query={QUERY}"), "-f", &format!("o={}", r.owner), "-f", &format!("r={}", r.repo), "-F", &format!("n={}", r.number)]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let out = gh(&args)?;
    let answer: Value = serde_json::from_slice(&out).map_err(|_| ("gh-failed", "gh's answer was not JSON.".to_string()))?;
    line(&answer, &r).ok_or(("gh-failed", "GitHub has no such pull request, or this login cannot see it.".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_as_plain_words() {
        assert_eq!(plain("**<sub><sub>![P1 Badge](https://img.shields.io/badge/P1-orange)</sub></sub>  Preserve the draft** when it `fails`"), "Preserve the draft when it `fails`");
        assert_eq!(plain("if a < b and c > d"), "if a < b and c > d");
        assert_eq!(plain("see ![x] and !"), "see ![x] and !");
        assert_eq!(cut("<details>\n\n**Fix** this"), "Fix this", "a line that is only a tag is skipped");
    }

    #[test]
    fn urls() {
        let r = parse_url("https://github.com/acme/app/pull/12").expect("a pr");
        assert_eq!((r.owner.as_str(), r.repo.as_str(), r.number), ("acme", "app", 12));
        assert_eq!(parse_url("https://github.com/acme/app.js/pull/7/files#diff-1").map(|r| r.number), Some(7));
        for bad in [
            "http://github.com/acme/app/pull/1",
            "https://github.com.evil.io/acme/app/pull/1",
            "https://github.com/acme/app/issues/1",
            "https://github.com/acme/app/pull/x",
            "https://github.com/-f/app/pull/1",
            "https://github.com/acme/a b/pull/1",
            "https://github.com/acme/app/pull/",
            "https://github.com/acme/app/pull/12345678901",
        ] {
            assert_eq!(parse_url(bad), None, "{bad}");
        }
    }

    fn answer() -> Value {
        json!({"data": {"repository": {"pullRequest": {
            "number": 12, "title": "Fix the login flow", "url": "https://github.com/acme/app/pull/12", "state": "OPEN", "isDraft": false,
            "reviewDecision": "CHANGES_REQUESTED", "mergeable": "MERGEABLE", "headRefName": "fix-login",
            "reviewThreads": {"nodes": [
                {"isResolved": false, "isOutdated": false, "path": "src/login.rs", "line": 40, "comments": {"nodes": [{"author": {"login": "ann"}, "body": "\nThis can be empty.\nMore."}]}},
                {"isResolved": true, "isOutdated": false, "path": "src/a.rs", "line": 1, "comments": {"nodes": [{"author": {"login": "ann"}, "body": "done"}]}},
                {"isResolved": false, "isOutdated": true, "path": "src/b.rs", "line": null, "comments": {"nodes": []}}
            ]},
            "latestReviews": {"nodes": [{"author": {"login": "ann"}, "state": "CHANGES_REQUESTED"}, {"author": {"login": "bot"}, "state": "COMMENTED"}]},
            "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": "FAILURE", "contexts": {"nodes": [
                {"__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "SUCCESS", "detailsUrl": "https://x/1"},
                {"__typename": "CheckRun", "name": "tests", "status": "COMPLETED", "conclusion": "FAILURE", "detailsUrl": "https://x/2"},
                {"__typename": "CheckRun", "name": "lint", "status": "IN_PROGRESS", "conclusion": null, "detailsUrl": "https://x/3"},
                {"__typename": "CheckRun", "name": "docs", "status": "COMPLETED", "conclusion": "SKIPPED", "detailsUrl": null},
                {"__typename": "StatusContext", "context": "deploy/preview", "state": "ERROR", "targetUrl": "https://x/5"}
            ]}}}}]}
        }}}})
    }

    #[test]
    fn the_line() {
        let r = PrRef { owner: "acme".into(), repo: "app".into(), number: 12 };
        let l = line(&answer(), &r).expect("a line");
        assert_eq!(l["state"], "open");
        assert_eq!(l["review"], "changes_requested");
        assert_eq!(l["reviews"], json!([{"author": "ann", "state": "changes_requested"}]));
        assert_eq!(l["mergeable"], "mergeable");
        assert_eq!(l["checks"], json!({"state": "failure", "passed": 1, "failed": 2, "pending": 1, "skipped": 1,
            "failing": [{"name": "tests", "url": "https://x/2"}, {"name": "deploy/preview", "url": "https://x/5"}]}));
        assert_eq!(l["threads"]["unresolved"], 2);
        assert_eq!(l["threads"]["items"][0], json!({"path": "src/login.rs", "line": 40, "outdated": false, "author": "ann", "text": "This can be empty."}));
        assert_eq!(l["threads"]["items"][1]["outdated"], true);
        assert_eq!(l["repo"], "acme/app");
    }

    #[test]
    fn the_states() {
        let r = PrRef { owner: "a".into(), repo: "b".into(), number: 1 };
        let pr = |v: Value| json!({"data": {"repository": {"pullRequest": v}}});
        let l = line(&pr(json!({"state": "MERGED", "isDraft": true, "title": "t"})), &r).expect("a line");
        assert_eq!((l["state"].as_str(), l["draft"].as_bool(), l["review"].as_str(), l["checks"]["state"].as_str()), (Some("merged"), Some(true), Some("none"), Some("none")));
        assert_eq!(l["threads"], json!({"unresolved": 0, "items": []}));
        assert_eq!(line(&json!({"data": {"repository": {"pullRequest": null}}}), &r), None);
        assert_eq!(line(&json!({"errors": [{"message": "x"}]}), &r), None);
        // More than 100 checks: GitHub's verdict counts where the listed ones all passed.
        let over = |state: &str| pr(json!({"state": "OPEN", "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": state, "contexts": {"nodes": [
            {"__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "SUCCESS"}]}}}}]}}));
        let l = line(&over("FAILURE"), &r).expect("a line");
        assert_eq!((l["checks"]["state"].as_str(), l["checks"]["failed"].as_u64()), (Some("failure"), Some(1)));
        assert_eq!(line(&over("PENDING"), &r).expect("a line")["checks"]["state"], "pending");
        assert_eq!(line(&over("SUCCESS"), &r).expect("a line")["checks"]["state"], "success");
    }
}
