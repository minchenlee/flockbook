//! `pr-status`: the built binary with a stand-in for `gh` (`$FLOCKBOOK_GH`), so no network and no login is used.
#![cfg(unix)]

use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

fn run(home: &Path, gh: &str, args: &[&str]) -> Vec<Value> {
    let app = home.join("app");
    let mut c = Command::new(env!("CARGO_BIN_EXE_flockbook-modfeed"));
    c.args(args).args(["--home", app.to_str().unwrap()]).env_clear().env("HOME", home).env("PATH", "/usr/bin:/bin").env("FLOCKBOOK_GH", gh).env("HC_SOCKET", "/nonexistent.sock");
    let out = c.output().unwrap();
    String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

/// A program at `<home>/gh` that writes its arguments to `<home>/args` and then runs `body`.
fn fake_gh(home: &Path, body: &str) -> String {
    let p = home.join("gh");
    std::fs::write(&p, format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n{body}\n", home.join("args").display())).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p.to_str().unwrap().to_string()
}

const ANSWER: &str = r#"{"data":{"repository":{"pullRequest":{"number":12,"title":"Fix the login flow","state":"OPEN","isDraft":false,"reviewDecision":"APPROVED","mergeable":"MERGEABLE","headRefName":"fix-login","reviewThreads":{"nodes":[{"isResolved":false,"isOutdated":false,"path":"src/login.rs","line":40,"comments":{"nodes":[{"author":{"login":"ann"},"body":"This can be empty."}]}}]},"latestReviews":{"nodes":[{"author":{"login":"ann"},"state":"APPROVED"}]},"commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"SUCCESS","contexts":{"nodes":[{"__typename":"CheckRun","name":"build","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":"https://x/1"}]}}}}]}}}}}"#;

#[test]
fn a_pull_request() {
    let t = tempfile::tempdir().unwrap();
    let gh = fake_gh(t.path(), &format!("cat <<'JSON'\n{ANSWER}\nJSON"));
    let v = run(t.path(), &gh, &["pr-status", "--url", "https://github.com/acme/app/pull/12/files"]);
    assert_eq!(v[0]["cmd"], "pr-status");
    assert_eq!(v[1]["type"], "pr");
    assert_eq!(v[1]["url"], "https://github.com/acme/app/pull/12");
    assert_eq!((v[1]["review"].as_str(), v[1]["checks"]["state"].as_str(), v[1]["threads"]["unresolved"].as_u64()), (Some("approved"), Some("success"), Some(1)));
    assert_eq!(v[2]["ok"], true);
    // What gh was asked: one GraphQL read, with the owner, the repository and the number as its variables.
    let args = std::fs::read_to_string(t.path().join("args")).unwrap();
    let args: Vec<&str> = args.lines().collect();
    assert_eq!(&args[..3], ["api", "graphql", "-f"]);
    assert!(args[3].starts_with("query=query("), "{}", args[3]);
    assert_eq!(&args[4..], ["-f", "o=acme", "-f", "r=app", "-F", "n=12"]);
}

#[test]
fn what_can_go_wrong() {
    let t = tempfile::tempdir().unwrap();
    let err = |v: &[Value]| {
        let e = v.iter().find(|l| l["type"] == "error").unwrap();
        (e["code"].as_str().unwrap().to_string(), e["message"].as_str().unwrap().to_string())
    };
    // Not a pull request address: gh is not run.
    let gh = fake_gh(t.path(), "exit 0");
    assert_eq!(err(&run(t.path(), &gh, &["pr-status", "--url", "https://example.com/acme/app/pull/1"])).0, "bad-url");
    assert!(!t.path().join("args").exists());
    assert_eq!(err(&run(t.path(), &gh, &["pr-status"])).0, "usage");
    // gh says why (not signed in): its first line is passed on.
    let gh = fake_gh(t.path(), "echo 'To get started with GitHub CLI, please run:  gh auth login' >&2\nexit 4");
    let (code, message) = err(&run(t.path(), &gh, &["pr-status", "--url", "https://github.com/acme/app/pull/1"]));
    assert_eq!(code, "gh-failed");
    assert!(message.contains("gh auth login"), "{message}");
    // No such pull request.
    let gh = fake_gh(t.path(), r#"echo '{"data":{"repository":{"pullRequest":null}}}'"#);
    assert_eq!(err(&run(t.path(), &gh, &["pr-status", "--url", "https://github.com/acme/app/pull/1"])).0, "gh-failed");
    // No gh at all.
    assert_eq!(err(&run(t.path(), "/nonexistent/gh", &["pr-status", "--url", "https://github.com/acme/app/pull/1"])).0, "no-gh");
    // The setting off: nothing runs.
    std::fs::create_dir_all(t.path().join("app/flockbook")).unwrap();
    std::fs::write(t.path().join("app/flockbook/config.json"), r#"{"pr_status": "off"}"#).unwrap();
    let _ = std::fs::remove_file(t.path().join("args"));
    let gh = fake_gh(t.path(), "exit 0");
    assert_eq!(err(&run(t.path(), &gh, &["pr-status", "--url", "https://github.com/acme/app/pull/1"])).0, "pr-status-off");
    assert!(!t.path().join("args").exists());
}
