import Foundation
@testable import HerdrKit

// The command palette's matching (`Palette.swift`), the same cases as the mod's palette.test.mjs.
func checksPalette() {
    check(Palette.score("Overview", typed: "xyz") == nil, "palette: no match is nil")
    check(Palette.score("anything", typed: "") == 0 && Palette.score("anything", typed: "  ") == 0, "palette: nothing typed matches with 0")
    check((Palette.score("release notes", typed: "rn") ?? 0) > (Palette.score("turn around", typed: "rn") ?? 0), "palette: word starts over letters inside words")
    check((Palette.score("api server", typed: "api") ?? 0) > (Palette.score("a pretty idea", typed: "api") ?? 0), "palette: side by side over spread out")
    check(Palette.score("Needs you", typed: "NEEDS") != nil && Palette.score("Needs you", typed: "n y") != nil, "palette: case ignored, typed spaces skipped")
    check(Palette.matching("").map(\.id) == Palette.commands.map(\.id), "palette: nothing typed, every command in menu order")
    check(Palette.matching("over").first?.id == "overview" && Palette.matching("zzzz").isEmpty, "palette: commands by what was typed")
    check(Set(Palette.commands.map(\.id)).count == Palette.commands.count, "palette: command ids are unique")
    // The dialog's rows: the same cases as the mod's `matches` and `grouped`.
    let list = [
        Palette.Entry(id: "t1", kind: .tab, title: "release notes", sub: "web · Claude Code"),
        Palette.Entry(id: "t2", kind: .tab, title: "api server", sub: "backend"),
        Palette.Entry(id: "s1", kind: .space, title: "web", sub: "Workspace"),
        Palette.Entry(id: "c1", kind: .command, title: "New tab", sub: "⌘T"),
        Palette.Entry(id: "r1", kind: .resource, title: "Fix the widget", sub: "https://example.com/pull/7"),
    ]
    check(Palette.matches(list, typed: "").map(\.id) == list.map(\.id), "palette rows: nothing typed, all in order")
    check(Palette.matches(list, typed: "rel no").first?.id == "t1", "palette rows: several words as one in the title")
    check(Palette.matches(list, typed: "backend").map(\.id) == ["t2"], "palette rows: the small text matches too")
    check(!Palette.matches(list, typed: "new").contains { $0.id == "r1" }, "palette rows: a word is never split over title and small text")
    check(Palette.matches(list, typed: "api web").isEmpty && Palette.matches(list, typed: "notes web").map(\.id) == ["t1"], "palette rows: every word must match")
    check(Palette.grouped(list, typed: "").map(\.kind) == [.tab, .tab, .space, .command, .resource], "palette rows: nothing typed, kinds in their order")
    let g = Palette.grouped(list, typed: "web")
    check(g.first?.id == "s1" && g.map(\.id) == ["s1", "t1"], "palette rows: the best match's kind comes first")
    check(Palette.Kind.allCases.map(\.rawValue) == ["Tabs", "Workspaces", "Commands", "This agent's links and files", "History"], "palette rows: the mod's headers")
    // History's rows: the same case as the mod's.
    func talk(_ id: String, _ title: String?, auto: Bool = false) -> HistorySession {
        var h = HistorySession(agent: "codex", sessionID: id, cwd: nil, title: title, at: Date(timeIntervalSince1970: 0), path: "/logs/" + id)
        h.auto = auto
        return h
    }
    let talks = [talk("none", nil), talk("run", "Nightly run", auto: true)] + (0..<7).map { talk("t\($0)", "Talk \($0)") }
    check(Palette.sessions(talks, typed: " ").map(\.sessionID) == ["t0", "t1", "t2", "t3", "t4"], "palette history: nothing typed, the newest few a person sat at")
    check(Palette.sessions(talks, typed: "x").map(\.sessionID) == ["run"] + (0..<7).map { "t\($0)" }, "palette history: typed, every one with a title")
}
