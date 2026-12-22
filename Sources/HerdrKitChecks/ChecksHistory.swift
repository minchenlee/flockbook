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
    let other = write("claude/projects/-w-lang/7777-ffff.jsonl", [
        #"{"type":"user","cwd":"/w/lang","sessionId":"7777-ffff","message":{"role":"user","content":"start"}}"#,
        #"{"type":"assistant","cwd":"/w/lang","sessionId":"7777-ffff","uuid":"l1","message":{"role":"assistant","content":[{"type":"text","text":"Привет, Élan İzmir"}]}}"#,
    ], age: 200_001)
    for q in ["Привет", "привет", "ПРИВЕТ", "Élan", "élan", "İzmir", "привет élan"] {
        check(found(q) == ["7777-ffff"], "history search: case ignored outside ASCII too (\(q): \(found(q)))")
    }
    check(History.hitOffset(path: other, words: History.words("ПРИВЕТ")) ?? 0 > 0, "history: the preview finds a word outside ASCII in the log, whatever its case")
    check(found("приветы").isEmpty, "history search: not a longer word")
    try? fm.removeItem(atPath: other)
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

    // Plain words in titles and match lines (the helper's `entities`, `plain_line`).
    check(History.entities("&lt;!-- reply 1 --&gt; &amp; &#39;x&#x27; &quot;y&quot; &unknown; a & b") == "<!-- reply 1 --> & 'x' \"y\" &unknown; a & b", "history: HTML's character references are read")
    check(History.title("&lt;!-- reply 1 --&gt;\nPlease look at the build") == "Please look at the build", "history: an escaped tag is a tag")
    check(History.plainLine("- **分支**: 我把 `claude/pr-status` 放進 [the worktree](https://x.y/z)") == "分支: 我把 claude/pr-status 放進 the worktree",
          "history: Markdown's marks go (\(History.plainLine("- **分支**: 我把 `claude/pr-status` 放進 [the worktree](https://x.y/z)")))")
    check(History.plainLine("## Log 檔") == "Log 檔" && History.plainLine("#12 is merged") == "#12 is merged" && History.plainLine("1. 對，但   如果") == "對，但 如果"
          && History.plainLine("> - [ ] __init__ stays") == "__init__ stays", "history: headings, lists and quotes; not a pull request's #")
    check(History.snippet("…- **分支**: x…") == "…分支: x…" && History.title("**Fix** the `login`") == "Fix the login", "history: a match line and a title as plain words")
    check(History.projectName("/Users/min/w/shop/", home: "/Users/min") == "shop" && History.projectName("/Users/min", home: "/Users/min") == "~" && History.projectName(nil) == "",
          "history: a folder's own name")
    check(History.length(42 * 60) == "42 min" && History.length(185 * 60) == "3 h 5 min" && History.length(30) == nil, "history: how long it went on")
    check(History.hitRanges("A worktree, two Worktrees", words: ["worktree"]).map(\.start) == [2, 16], "history: where the words are")
    let longText = String(repeating: "a", count: 5000) + "Worktree" + String(repeating: "b", count: 5000)
    let cutAround = History.cut(longText, words: ["worktree"])
    check(cutAround.contains("Worktree") && cutAround.hasPrefix("…") && cutAround.hasSuffix("…") && cutAround.count == History.showCharacters + 2,
          "history: a long message is cut around the found word")
    check(History.cut(longText).hasPrefix("aaa"), "history: no words: a long message is cut from its start")
    check(History.snippet("…ts=\"true\"&gt;這邊 padding 也蠻醜&lt;/message&gt;…") == "…這邊 padding 也蠻醜…", "history: tags around a relayed message are left out of a match line")
    check(History.withoutTags("if a > b and x < 3") == "if a > b and x < 3", "history: a < or > that is not a tag stays")
    let pictures = History.imagesOut("[Image #4] [Image #5] this padding looks bad")
    check(pictures.text == "this padding looks bad" && pictures.images == 2, "history: picture stand-ins are left out and counted")
    check(History.pins(History.pinsData(all)).map(\.sessionID) == all.map(\.sessionID) && History.pins(Data()).isEmpty, "history: pins are kept and read back")

    // Runs no one sat at, branches, the listing's total, the search's progress.
    _ = write("claude/projects/-w-app/5555-eeee.jsonl", [
        #"{"type":"user","cwd":"/w/app","entrypoint":"sdk-cli","gitBranch":"fix/orm","message":{"role":"user","content":"run the checks"}}"#,
    ], age: 300_000)
    _ = write("codex/sessions/2027/01/13/rollout-2027-01-13T09-00-00-0199-ffff.jsonl", [
        #"{"timestamp":"2027-01-13T09:00:00.000Z","type":"session_meta","payload":{"id":"0199-ffff","cwd":"/w/docs","originator":"codex_exec","source":"exec","git":{"branch":"main"}}}"#,
        #"{"timestamp":"2027-01-13T09:00:02.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"PR298 GUI I3 ended"}]}}"#,
    ], age: 310_000)
    let more = History.listing(claudeProjects: claude, codexSessions: codex)
    let byID = Dictionary(uniqueKeysWithValues: more.sessions.map { ($0.sessionID, $0) })
    check(byID["5555-eeee"]?.auto == true && byID["5555-eeee"]?.branch == "fix/orm" && byID["0199-ffff"]?.auto == true && byID["0199-ffff"]?.branch == "main"
          && byID["1111-aaaa"]?.auto == false && byID["1111-aaaa"]?.branch == nil, "history: runs no one sat at are marked, with their branch")
    check(more.total == 6, "history: the listing counts every log (\(more.total))")
    var steps: [(Int, Int)] = []
    _ = History.search(claudeProjects: claude, codexSessions: codex, typed: "release", progress: { _, read, total in steps.append((read, total)) })
    check(steps.last.map { $0.0 == $0.1 && $0.1 == 6 } ?? false, "history search: says how far it read (\(steps))")

    // The preview at a search's hit, and what is said over the messages.
    var long = [#"{"type":"user","cwd":"/w/app","gitBranch":"main","timestamp":"2027-01-15T08:00:00Z","message":{"role":"user","content":"start"}}"#]
    for i in 0..<100 {
        let word = i == 20 ? " the worktree is ready" : ""
        long.append(#"{"type":"assistant","timestamp":"2027-01-15T08:01:00Z","message":{"role":"assistant","content":[{"type":"text","text":"step \#(i)\#(word)"}]}}"#)
        long.append(#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","name":"\#(i % 2 == 0 ? "Bash" : "Edit")","input":{"command":"ls","file_path":"/w/app/f\#(i % 3).rs"}}]}}"#)
    }
    let lp = write("claude/projects/-w-app/4444-dddd.jsonl", long, age: 400_000)
    let pv = History.preview(path: lp, agent: "claude", query: "WORKTREE")
    let hitIndex = pv.turns.firstIndex { $0.hit }
    check(pv.earlier && pv.later && pv.turns.filter(\.hit).count == 1 && hitIndex == History.beforeHit && pv.turns[hitIndex ?? 0].text == "step 20 the worktree is ready",
          "history: a search's preview starts a few messages before the first hit (\(hitIndex ?? -1), \(pv.turns.first?.text ?? ""))")
    let end = History.preview(path: lp, agent: "claude")
    check(end.turns.last?.text == "step 99" && !end.turns.contains(where: \.hit), "history: no search: the end")
    let inf = History.info(path: lp, agent: "claude")
    check(inf.branch == "main" && inf.first == "start" && inf.messages == 101 && inf.edited == 3 && inf.commands == 50
          && inf.started == Date(timeIntervalSince1970: 1_800_000_000), "history: started, branch, first words, messages, files changed, commands (\(inf))")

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
