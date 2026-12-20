import Foundation
@testable import HerdrKit

// The History screen's reading (`History.swift`): the same cases as flockbook-modfeed's history tests.
func checksHistory() {
    let fm = FileManager.default
    let root = fm.temporaryDirectory.appendingPathComponent("fb-history-\(UUID().uuidString.prefix(8))", isDirectory: true).path
    defer { try? fm.removeItem(atPath: root) }
    func write(_ rel: String, _ lines: [String], age: TimeInterval) -> String {
        let p = root + "/" + rel
        try? fm.createDirectory(atPath: (p as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
        fm.createFile(atPath: p, contents: Data((lines.joined(separator: "\n") + "\n").utf8))
        try? fm.setAttributes([.modificationDate: Date(timeIntervalSince1970: 1_800_000_000 - age)], ofItemAtPath: p)
        return p
    }
    let claude = root + "/claude/projects", codex = root + "/codex/sessions"

    check(History.title("  Fix the login flow\nand more") == "Fix the login flow", "history: a title is the first line")
    check(History.title("<command-name>/clear</command-name>") == nil && History.title("Caveat: The messages below") == nil && History.title("  ") == nil,
          "history: wrapper text is not a title")
    check(History.title("<system-reminder>be kind</system-reminder>\n\nFix the tests") == "Fix the tests", "history: the wrapper's block goes, the words stay")
    check(History.title("<environment_context>\n<cwd>/w</cwd>\n</environment_context>") == nil && History.title("# AGENTS.md instructions for /w/app\n\n<INSTRUCTIONS>be brief</INSTRUCTIONS>") == nil,
          "history: Codex's context and its copy of AGENTS.md are not what the person wrote")
    check(History.title("<wake reason=\"mention\">\n  <thread ts=\"c1\">\n    <message from=\"human\">can you add a test?</message>\n  </thread>\n</wake>") == "can you add a test?",
          "history: a relayed message: the words inside its tags")
    check(History.title("<command-names>x</command-names> hello") == "x" && History.title("if a < b then") == "if a < b then", "history: only the wrapper's own tags are noise")
    check(History.claudeName(path: "/nonexistent", lines: [["type": "ai-title", "aiTitle": "Look at the build"]]) == "Look at the build"
          && History.claudeName(path: "/nonexistent", lines: [["type": "ai-title", "aiTitle": "Look at the build"], ["type": "custom-title", "customTitle": "build-fix"]]) == "build-fix"
          && History.claudeName(path: "/nonexistent", lines: [["type": "user"]]) == nil, "history: a conversation goes by the name it was given, the person's own first")
    check(History.title(String(repeating: "a", count: 200))?.count == 161, "history: a long title is cut at 160 with an ellipsis")

    let a = write("claude/projects/-w-app/1111-aaaa.jsonl", [
        #"{"type":"user","isMeta":true,"cwd":"/w/app","message":{"role":"user","content":"Caveat: local commands"}}"#,
        #"{"type":"user","cwd":"/w/app","uuid":"u1","sessionId":"1111-aaaa","timestamp":"2027-01-15T10:00:00.000Z","message":{"role":"user","content":"Fix the login flow"}}"#,
        #"{"type":"assistant","cwd":"/w/app","uuid":"u2","sessionId":"1111-aaaa","timestamp":"2027-01-15T10:00:05.000Z","message":{"role":"assistant","content":[{"type":"text","text":"Done. The login works."}]}}"#,
    ], age: 60)
    _ = write("claude/projects/-w-app/side.jsonl", [#"{"type":"user","isSidechain":true,"cwd":"/w/app","message":{"role":"user","content":"sub task"}}"#], age: 10)
    _ = write("codex/sessions/2027/01/14/rollout-2027-01-14T09-00-00-0199-bbbb.jsonl", [
        #"{"timestamp":"2027-01-14T09:00:00.000Z","type":"session_meta","payload":{"id":"0199-bbbb","cwd":"/w/docs"}}"#,
        #"{"timestamp":"2027-01-14T09:00:01.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>x</environment_context>"}]}}"#,
        #"{"timestamp":"2027-01-14T09:00:02.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Write the release notes"}]}}"#,
    ], age: 90_000)
    _ = write("codex/sessions/2027/01/14/notes.jsonl", ["{}"], age: 5)

    let all = History.list(claudeProjects: claude, codexSessions: codex)
    check(all.map(\.sessionID) == ["1111-aaaa", "0199-bbbb"], "history: both agents, newest first, no side conversation, only rollout files (\(all.map(\.sessionID)))")
    check(all.first?.title == "Fix the login flow" && all.first?.cwd == "/w/app" && all.first?.path == a, "history: Claude Code's folder and first real message")
    check(all.last?.title == "Write the release notes" && all.last?.cwd == "/w/docs" && all.last?.agent == "codex", "history: Codex's id, folder and first real message")
    check(History.list(claudeProjects: claude, codexSessions: codex, folder: "/w/docs/").map(\.sessionID) == ["0199-bbbb"], "history: one folder's only")
    check(History.list(claudeProjects: claude, codexSessions: codex, limit: 1).count == 1, "history: the limit")
    check(History.list(claudeProjects: root + "/none", codexSessions: root + "/none").isEmpty, "history: no folders, nothing")
    let capped = History.listing(claudeProjects: claude, codexSessions: codex, limit: 1)
    check(capped.sessions.count == 1 && capped.more && !History.listing(claudeProjects: claude, codexSessions: codex).more,
          "history: the listing says when older conversations were left out")
    func found(_ typed: String, folder: String? = nil, limit: Int = History.defaultLimit) -> [String] {
        History.search(claudeProjects: claude, codexSessions: codex, folder: folder, typed: typed, limit: limit).map(\.sessionID)
    }
    check(found("login works") == ["1111-aaaa"], "history search: words of the agent's answer, not only the title (\(found("login works")))")
    check(History.search(claudeProjects: claude, codexSessions: codex, typed: "works").first?.match == "Done. The login works.",
          "history search: a hit in the text carries the line that has it")
    _ = write("claude/projects/-w-tool/3333-cccc.jsonl", [
        #"{"type":"user","cwd":"/w/tool","sessionId":"3333-cccc","message":{"role":"user","content":"List it"}}"#,
        #"{"type":"assistant","cwd":"/w/tool","sessionId":"3333-cccc","uuid":"k1","message":{"id":"m1","content":[{"type":"thinking","thinking":"Looking at the zebrafolder now"}]}}"#,
        #"{"type":"assistant","cwd":"/w/tool","sessionId":"3333-cccc","uuid":"k2","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}"#,
    ], age: 200_000)
    check(found("zebrafolder") == ["3333-cccc"], "history search: words shown before a tool call (logged as thinking) count")
    check(found("environment_context").isEmpty, "history search: the wrapper's own blocks are not what was written")
    check(found("RELEASE notes") == ["0199-bbbb"] && found("codex release") == ["0199-bbbb"] && found("claude code login") == ["1111-aaaa"],
          "history search: case ignored; the agent's name counts")
    check(found("login release").isEmpty && found("zzz").isEmpty, "history search: every word must be in the same conversation")
    check(found("login", folder: "/w/docs").isEmpty && found("notes", folder: "/w/docs") == ["0199-bbbb"], "history search: one folder's only")
    check(found("\"login\"").isEmpty && History.search(claudeProjects: claude, codexSessions: codex, agent: "codex", typed: "w", limit: 1).map(\.sessionID) == ["0199-bbbb"]
          && History.listing(claudeProjects: claude, codexSessions: codex, agent: "codex", limit: 1).sessions.map(\.sessionID) == ["0199-bbbb"],
          "history search: one agent's only, taken before the limit")
    check(found("", limit: 1).count == 1 && found("w", limit: 1).count == 1, "history search: the limit; nothing typed lists")

    if let c = all.first, let x = all.last {
        check(History.resume(c) ?? [] == ["claude", "--resume", "1111-aaaa"] && History.fork(c) ?? [] == ["claude", "--resume", "1111-aaaa", "--fork-session"],
              "history: Claude Code's resume and fork commands")
        check(History.resume(x) ?? [] == ["codex", "resume", "0199-bbbb"] && History.fork(x) == nil, "history: Codex resumes, no fork")
        var odd = c; odd.sessionID = "a; rm -rf ~"
        check(History.resume(odd) == nil && History.fork(odd) == nil, "history: an id that is not a plain word gives no command")
        check(History.filtered(all, typed: "login").map(\.sessionID) == ["1111-aaaa"] && History.filtered(all, typed: "codex DOCS").map(\.sessionID) == ["0199-bbbb"]
              && History.filtered(all, typed: "zzz").isEmpty && History.filtered(all, typed: " ").count == 2, "history: every typed word, case ignored")
        let t = History.turns(path: c.path, agent: "claude")
        check(t.turns.map(\.user) == [true, false] && t.turns.last?.text == "Done. The login works." && !t.earlier, "history: the preview's messages (\(t.turns.map(\.text)))")
    }

    var cal = Calendar(identifier: .gregorian); cal.timeZone = TimeZone(identifier: "UTC") ?? .current
    let now = Date(timeIntervalSince1970: 1_800_000_000)   // 15 Jan 2027, UTC
    check(History.day(now.addingTimeInterval(-3600), now: now, calendar: cal) == "Today" && History.day(now.addingTimeInterval(-86_400), now: now, calendar: cal) == "Yesterday",
          "history: Today and Yesterday")
    check(History.day(now.addingTimeInterval(-5 * 86_400), now: now, calendar: cal) == "Sun 10 Jan", "history: a day this year (\(History.day(now.addingTimeInterval(-5 * 86_400), now: now, calendar: cal)))")
    check(History.day(now.addingTimeInterval(-400 * 86_400), now: now, calendar: cal).hasSuffix("2025"), "history: another year has its year")
    check(History.byDay(all, now: now, calendar: cal).map(\.day) == ["Today", "Yesterday"], "history: by day (\(History.byDay(all, now: now, calendar: cal).map(\.day)))")
    check(History.shortFolder("/Users/min/w/app", home: "/Users/min") == "~/w/app" && History.shortFolder(nil) == "no folder"
          && History.shortFolder("/x/" + String(repeating: "y", count: 60), home: "/Users/min").count == 40, "history: short folders")
}
