import Foundation
@testable import HerdrKit

// Pull request status (`PRStatus.swift`): the same cases as flockbook-modfeed's prstatus tests and the mod's prstatus.test.mjs.
func checksPRStatus() {
    let r = PRStatus.ref("https://github.com/acme/app/pull/12")
    check(r == PRStatus.Ref(owner: "acme", repo: "app", number: 12) && r?.url == "https://github.com/acme/app/pull/12", "pr status: a pull request address")
    check(PRStatus.ref("https://github.com/acme/app.js/pull/7/files#diff-1")?.number == 7, "pr status: what follows the number is ignored")
    for bad in ["http://github.com/acme/app/pull/1", "https://github.com.evil.io/acme/app/pull/1", "https://github.com/acme/app/issues/1", "https://github.com/acme/app/pull/x",
                "https://github.com/-f/app/pull/1", "https://github.com/acme/a b/pull/1", "https://github.com/acme/app/pull/", "https://github.com/acme/app/pull/12345678901"] {
        check(PRStatus.ref(bad) == nil, "pr status: not a pull request address: \(bad)")
    }
    if let r {
        let a = PRStatus.arguments(r)
        check(Array(a.prefix(3)) == ["api", "graphql", "-f"] && a[3].hasPrefix("query=query(") && Array(a.suffix(6)) == ["-f", "o=acme", "-f", "r=app", "-F", "n=12"],
              "pr status: gh is asked one GraphQL read with the owner, the repository and the number")
    }

    let answer = Data(#"""
    {"data":{"repository":{"pullRequest":{"number":12,"title":"Fix the login flow","state":"OPEN","isDraft":false,"reviewDecision":"CHANGES_REQUESTED","mergeable":"MERGEABLE",
    "reviewThreads":{"nodes":[
      {"isResolved":false,"isOutdated":false,"path":"src/login.rs","line":40,"comments":{"nodes":[{"author":{"login":"ann"},"body":"\nThis can be empty.\nMore."}]}},
      {"isResolved":true,"isOutdated":false,"path":"src/a.rs","line":1,"comments":{"nodes":[{"author":{"login":"ann"},"body":"done"}]}},
      {"isResolved":false,"isOutdated":true,"path":"src/b.rs","line":null,"comments":{"nodes":[]}}]},
    "latestReviews":{"nodes":[{"author":{"login":"ann"},"state":"CHANGES_REQUESTED"},{"author":{"login":"bot"},"state":"COMMENTED"}]},
    "commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"FAILURE","contexts":{"nodes":[
      {"__typename":"CheckRun","name":"build","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":"https://x/1"},
      {"__typename":"CheckRun","name":"tests","status":"COMPLETED","conclusion":"FAILURE","detailsUrl":"https://x/2"},
      {"__typename":"CheckRun","name":"lint","status":"IN_PROGRESS","conclusion":null,"detailsUrl":"https://x/3"},
      {"__typename":"CheckRun","name":"docs","status":"COMPLETED","conclusion":"SKIPPED","detailsUrl":null},
      {"__typename":"StatusContext","context":"deploy/preview","state":"ERROR","targetUrl":"https://x/5"}]}}}}]}}}}}
    """#.utf8)
    let ref = PRStatus.Ref(owner: "acme", repo: "app", number: 12)
    guard let s = PRStatus.parse(answer, ref: ref) else { check(false, "pr status: the answer parses"); return }
    check(s.state == "open" && s.review == "changes_requested" && s.requestedBy == ["ann"] && s.mergeable == "mergeable", "pr status: state, review and who asked for changes")
    let counts: [Int] = [s.passed, s.failed, s.pending, s.skipped]
    check(counts == [1, 2, 1, 1] && s.failing.map(\.name) == ["tests", "deploy/preview"], "pr status: the checks counted, the failing ones named (\(s.failing))")
    check(s.unresolved == 2 && s.threads.first == PRStatus.Thread(path: "src/login.rs", line: 40, outdated: false, author: "ann", text: "This can be empty.")
          && s.threads.last?.outdated == true, "pr status: the comments not resolved, the first line of each (\(s.threads))")
    check(s.parts.map(\.text) == ["2 checks failing", "Changes requested", "2 unresolved"] && s.tone == .bad && s.needsWork, "pr status: the words and the mark (\(s.line))")
    let text = s.handText
    check(text.hasPrefix("Please look at pull request #12 (https://github.com/acme/app/pull/12).") && text.contains("Failing checks: tests, deploy/preview.")
          && text.contains("Changes were requested by ann.") && text.contains("Unresolved review comments (2):\n- src/login.rs:40 (ann): This can be empty.\n- src/b.rs (outdated): "),
          "pr status: the text for the agent says what GitHub says (\(text))")

    var ok = s; ok.review = "approved"; ok.failed = 0; ok.pending = 0; ok.passed = 5; ok.failing = []; ok.unresolved = 0; ok.threads = []
    check(ok.parts.map(\.text) == ["Checks pass", "Approved"] && ok.tone == .good && !ok.needsWork, "pr status: all well")
    var run = ok; run.draft = true; run.review = "review_required"; run.pending = 1; run.mergeable = "conflicting"
    check(run.parts.map(\.text) == ["Draft", "1 check running", "Review needed", "Conflicts"], "pr status: a draft whose checks run (\(run.line))")
    check(s.line == "#12 · 2 checks failing · Changes requested · 2 unresolved", "pr status: the line starts with the number (\(s.line))")
    check(s.notes == ["Changes were requested by ann."], "pr status: the notes of a failing one (\(s.notes))")
    check(run.notes == ["A draft: not marked ready for review yet.", "It has merge conflicts with its base branch.", "It waits for a review.", "1 check is still running."], "pr status: the notes of a draft (\(run.notes))")
    check(run.handText.hasSuffix("Find the cause, fix it, and tell me what you changed.") && run.handText.contains("It is still a draft."), "pr status: one thing wrong, one cause (\(run.handText))")
    check(PRStatus.Failure.failed("To get started with GitHub CLI, please run:  gh auth login").text == "gh is not signed in: run gh auth login in a terminal", "pr status: gh not signed in, in plain words")
    var merged = s; merged.state = "merged"
    check(merged.parts.map(\.text) == ["Merged"] && merged.tone == .good && !merged.needsWork, "pr status: a merged one needs no work and shows no old failing checks (\(merged.line))")
    var bare = ok; bare.review = "none"; bare.passed = 0
    check(bare.line == "#12 · No checks", "pr status: a pull request without checks says so (\(bare.line))")
    check(PRStatus.plain("**<sub><sub>![P1 Badge](https://img.shields.io/badge/P1-orange)</sub></sub>  Preserve the draft** when it `fails`") == "Preserve the draft when it `fails`"
          && PRStatus.plain("if a < b and c > d") == "if a < b and c > d" && PRStatus.cut("<details>\n\n**Fix** this") == "Fix this", "pr status: a comment as plain words")
    let over = Data(#"{"data":{"repository":{"pullRequest":{"state":"OPEN","commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"FAILURE","contexts":{"nodes":[{"__typename":"CheckRun","name":"build","status":"COMPLETED","conclusion":"SUCCESS"}]}}}}]}}}}}"#.utf8)
    check(PRStatus.parse(over, ref: ref)?.failed == 1, "pr status: GitHub's verdict counts when the failing check is past the listed ones")
    check(PRStatus.parse(Data(#"{"data":{"repository":{"pullRequest":null}}}"#.utf8), ref: ref) == nil && PRStatus.parse(Data("x".utf8), ref: ref) == nil, "pr status: no pull request, no status")
}
