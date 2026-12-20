import Foundation
@testable import HerdrKit

// The usage left (`Usage.swift`): only what the provider reports. Claude Code's from the status line records, Codex's
// from its rollout logs; the same cases as herdr-core's `usage.rs` tests.
func checksUsage() {
    let now = 1_800_000_000
    func tmp(_ name: String) -> URL {
        let d = FileManager.default.temporaryDirectory.appendingPathComponent("fb-usage-\(name)-\(UUID().uuidString.prefix(8))", isDirectory: true)
        try? FileManager.default.createDirectory(at: d, withIntermediateDirectories: true)
        return d
    }
    func claude(_ five: Double, _ week: Double, five5: Int? = nil) -> Data {
        Data(#"{"session_id":"s","rate_limits":{"five_hour":{"used_percentage":\#(five),"resets_at":\#(five5 ?? now + 3600)},"seven_day":{"used_percentage":\#(week),"resets_at":\#(now + 86_400)}}}"#.utf8)
    }

    // Claude Code's two windows.
    do {
        let v = Usage.claudeWindows(json: claude(23.5, 41.2), now: now)
        check(v == [UsageWindow(minutes: 300, used: 23.5, resetsAt: now + 3600), UsageWindow(minutes: 10_080, used: 41.2, resetsAt: now + 86_400)],
              "usage claude: both windows, the short one first (\(v))")
        check(v.map(\.left) == [77, 59] && v.map(\.label) == ["5h", "7d"], "usage claude: 23.5 used leaves 76.5, shown as 77; labels")
        check(Usage.claudeWindows(json: Data(#"{"session_id":"s","model":{"id":"x"}}"#.utf8), now: now).isEmpty, "usage claude: no rate_limits, no windows")
        check(Usage.claudeWindows(json: Data("not json".utf8), now: now).isEmpty, "usage claude: not JSON, no windows")
        let past = Usage.claudeWindows(json: claude(90, 10, five5: now - 5), now: now)
        check(past.first == UsageWindow(minutes: 300, used: 0, resetsAt: nil) && past.map(\.minutes) == [300, 10_080],
              "usage claude: a window whose reset time has passed shows as started over, all left (\(past))")
        let odd = Usage.claudeWindows(json: Data(#"{"rate_limits":{"five_hour":{"used_percentage":140},"seven_day":{"used_percentage":true}}}"#.utf8), now: now)
        check(odd == [UsageWindow(minutes: 300, used: 100, resetsAt: nil)], "usage claude: over 100 is 100; no reset time is nil; true is not a number (\(odd))")
    }

    // Codex's rollout line.
    func codex(_ primary: Double, _ secondary: Double, id: String? = "codex", time: String = "2027-01-15T08:00:00.123Z") -> String {
        let lid = id.map { #""limit_id":"\#($0)","# } ?? ""
        return #"{"timestamp":"\#(time)","type":"event_msg","payload":{"type":"token_count","info":null,"rate_limits":{\#(lid)"primary":{"used_percent":\#(primary),"window_minutes":300,"resets_at":\#(now + 600)},"secondary":{"used_percent":\#(secondary),"window_minutes":10080,"resets_at":\#(now + 86_400)}}}}"#
    }
    do {
        let c = Usage.codexWindows(line: codex(96, 30), now: now)
        let levels: [Int?] = c?.windows.map(\.level) ?? []
        check(c?.windows.map(\.left) == [4, 70] && levels == [5, nil], "usage codex: primary and secondary by their window_minutes (\(String(describing: c)))")
        check(c?.at == Usage.time("2027-01-15T08:00:00Z") && c?.at != nil, "usage codex: the line's time, with fractions of a second")
        check(Usage.codexWindows(line: codex(1, 2, id: nil), now: now) != nil, "usage codex: no limit_id is the account's")
        check(Usage.codexWindows(line: codex(1, 2, id: "codex_bengalfox"), now: now) == nil, "usage codex: another limit_id is one model's own, left out")
        check(Usage.codexWindows(line: #"{"type":"event_msg","payload":{"type":"agent_message","message":"\"rate_limits\""}}"#, now: now) == nil, "usage codex: only token_count events")
        check(Usage.codexWindows(line: "{\"rate_limits\"", now: now) == nil, "usage codex: a cut line is nothing")
    }

    // Words.
    check([20, 21, 10, 7, 5, 0].map { Usage.level($0) } == [20, nil, 10, 10, 5, 5], "usage: levels 20, 10, 5")
    check([300, 10_080, 90, 1440].map(Usage.label) == ["5h", "7d", "90m", "1d"], "usage: labels")
    check([now + 30, now + 12 * 60, now + 2 * 3600 + 14 * 60, now + 3600, now + 4 * 86_400 + 3 * 3600, now + 86_400].map { Usage.countdown($0, now: now) }
            == ["now", "12m", "2h 14m", "1h", "4d 3h", "1d"], "usage: countdown, two units at most")
    check([0, 1, 13, 96, 99, 100].map(Usage.step) == [0, 0.05, 0.15, 0.95, 0.95, 1], "usage: a ring draws to 5%, never none while some is left, never all while some is used")
    let r = UsageReading(agent: "claude", source: "statusline", windows: Usage.claudeWindows(json: claude(85, 19), now: now), at: now - 4)
    check(r.text == "5h 15% left · 7d 81% left", "usage: text (\(r.text))")
    check(r.tip(now: now) == "Claude Code: 5h 15% left (again in 1h), 7d 81% left (again in 1d)", "usage: tip (\(r.tip(now: now)))")
    check([20, 5340, 7200, 100 * 3600, 3 * 86_400].map(Usage.ago) == ["1 min", "89 min", "2h", "4d", "3d"], "usage: how old, in words")
    check(r.oldText(now: now + 7200) == " · read 2h ago" && r.oldText(now: now) == "", "usage: an old reading says how old (\(r.oldText(now: now + 7200)))")
    check(Usage.windowTip(UsageWindow(minutes: 300, used: 86, resetsAt: now + 7200), now: now) == "5-hour limit: 14% left. Starts again in 2h.", "usage: a window in words")
    check(r.tip(now: now + 1200).hasSuffix(". Read 20 min ago") && r.stale(now: now + 1200) && !r.stale(now: now), "usage: an old reading says so")
    check(r.tightest?.minutes == 300 && r.rings.outer?.minutes == 10_080 && r.rings.inner?.minutes == 300, "usage: the week outside, five hours inside")
    let one = UsageReading(agent: "codex", source: "rollout", windows: [UsageWindow(minutes: 10_080, used: 1, resetsAt: nil)], at: now)
    check(one.rings.outer?.minutes == 10_080 && one.rings.inner == nil, "usage: one window, the outer ring alone")

    // The newest record of the wrapper's folder with windows.
    do {
        let d = tmp("claude")
        defer { try? FileManager.default.removeItem(at: d) }
        let date = Date(timeIntervalSince1970: TimeInterval(now))
        func put(_ name: String, _ data: Data, age: TimeInterval) {
            let f = d.appendingPathComponent(name)
            try? data.write(to: f)
            try? FileManager.default.setAttributes([.modificationDate: date.addingTimeInterval(-age)], ofItemAtPath: f.path)
        }
        check(Usage.claudeLatest(folder: d, now: date) == nil, "usage claude folder: empty, no reading")
        put("old.json", claude(50, 50), age: 120)
        put("new.json", Data(#"{"session_id":"new"}"#.utf8), age: 10)
        put("a.out", Data("x".utf8), age: 1)
        let got = Usage.claudeLatest(folder: d, now: date)
        check(got?.windows.map(\.left) == [50, 50] && got?.at == now - 120 && got?.source == "statusline", "usage claude folder: the newest record that has windows (\(String(describing: got)))")
        put("old.json", claude(50, 50), age: StatusLineFolder.maxAge + 60)
        check(Usage.claudeLatest(folder: d, now: date) == nil, "usage claude folder: a record older than a day is not read")
        check(Usage.claudeLatest(folder: d.appendingPathComponent("none"), now: date) == nil, "usage claude folder: no folder, no reading")
    }

    // Codex's sessions folder.
    do {
        let d = tmp("codex")
        defer { try? FileManager.default.removeItem(at: d) }
        let date = Date(timeIntervalSince1970: TimeInterval(now))
        func put(_ path: String, _ text: String, age: TimeInterval) {
            let f = d.appendingPathComponent(path)
            try? FileManager.default.createDirectory(at: f.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? Data(text.utf8).write(to: f)
            try? FileManager.default.setAttributes([.modificationDate: date.addingTimeInterval(-age)], ofItemAtPath: f.path)
        }
        check(Usage.codexLatest(sessions: d, now: date) == nil, "usage codex folder: empty, no reading")
        put("2027/01/14/rollout-a.jsonl", codex(10, 20, time: "2027-01-14T08:00:00Z") + "\n", age: 5000)
        put("2027/01/15/rollout-b.jsonl", "{\"type\":\"session_meta\"}\n" + codex(40, 20, time: "2027-01-15T07:00:00Z") + "\n" + codex(60, 25, time: "2027-01-15T08:00:00Z") + "\n{\"type\":\"x\"}\n", age: 50)
        put("2027/01/15/notes.txt", codex(99, 99), age: 1)
        let got = Usage.codexLatest(sessions: d, now: date)
        check(got?.windows.map(\.left) == [40, 75] && got?.source == "rollout", "usage codex folder: the last event of the newest log (\(String(describing: got)))")
        put("2027/01/15/rollout-b.jsonl", codex(60, 25) + "\n", age: TimeInterval(Usage.codexMaxAge + 60))
        put("2027/01/14/rollout-a.jsonl", codex(10, 20) + "\n", age: TimeInterval(Usage.codexMaxAge + 90))
        check(Usage.codexLatest(sessions: d, now: date) == nil, "usage codex folder: logs older than a week are not read")
        put("2027/01/15/rollout-real.jsonl", codex(33, 20) + "\n", age: 3600)
        for i in 0..<(Usage.codexFiles + 4) { put("2027/01/15/rollout-empty\(i).jsonl", "{\"type\":\"session_meta\"}\n", age: 10) }
        check(Usage.codexLatest(sessions: d, now: date)?.windows.first?.left == 67, "usage codex folder: newer logs without limits do not hide the reading")
    }

    // A model's own limit is kept apart from the account's; the pin.
    do {
        let d = tmp("models")
        defer { try? FileManager.default.removeItem(at: d) }
        let date = Date(timeIntervalSince1970: TimeInterval(now))
        let f = d.appendingPathComponent("2027/01/15/rollout-a.jsonl")
        try? FileManager.default.createDirectory(at: f.deletingLastPathComponent(), withIntermediateDirectories: true)
        let text = [codex(10, 20, id: "codex_bengalfox", time: "2027-01-15T07:00:00Z"), codex(30, 20, time: "2027-01-15T07:10:00Z"), codex(44, 20, id: "codex_bengalfox", time: "2027-01-15T07:20:00Z")].joined(separator: "\n") + "\n"
        try? Data(text.utf8).write(to: f)
        try? FileManager.default.setAttributes([.modificationDate: date.addingTimeInterval(-50)], ofItemAtPath: f.path)
        let m = Usage.codexModels(sessions: d, now: date)
        check(m.map(\.id) == ["codex_bengalfox"] && m.first?.windows.first?.left == 56 && m.first?.at == now - 2400, "usage codex models: the newest reading of a model's own limit (\(m))")
        check(Usage.codexLatest(sessions: d, now: date)?.windows.first?.left == 70, "usage codex models: the account's own is not the model's")
        let a = UsageReading(agent: "claude", source: "statusline", windows: [UsageWindow(minutes: 300, used: 1, resetsAt: nil)], at: now)
        let b = UsageReading(agent: "codex", source: "rollout", windows: [UsageWindow(minutes: 300, used: 2, resetsAt: nil)], at: now)
        check(Usage.pinned([a, b], pin: "auto", kind: "codex") == b && Usage.pinned([a, b], pin: "auto", kind: "pi") == a && Usage.pinned([a, b], pin: "auto", kind: nil) == a,
              "usage pin: auto is the shown agent's account, else the first")
        check(Usage.pinned([a, b], pin: "codex", kind: "claude") == b && Usage.pinned([a], pin: "codex", kind: "claude") == nil && Usage.pinned([], pin: "auto", kind: nil) == nil,
              "usage pin: a pinned account stays; none without its reading")
    }

    // The notice: once a level, again when lower, again after the window starts over; not for an old reading.
    do {
        var n = UsageNotices()
        func at(_ five: Double, reset: Int = now + 3600, age: Int = 0) -> [UsageReading] {
            [UsageReading(agent: "claude", source: "statusline", windows: [UsageWindow(minutes: 300, used: five, resetsAt: reset), UsageWindow(minutes: 10_080, used: 19, resetsAt: now + 86_400)], at: now - age)]
        }
        check(n.next(at(70), now: now).isEmpty, "usage notice: 30% left, none")
        let first = n.next(at(82), now: now)
        check(first.map(\.title) == ["Claude Code: 18% of the 5h limit left"] && first.first?.body == "It starts again in 1h.", "usage notice: at 20% (\(first))")
        check(n.next(at(84), now: now).isEmpty, "usage notice: the same level, once")
        check(n.next(at(91), now: now).count == 1, "usage notice: at 10%")
        check(n.next(at(88), now: now).isEmpty, "usage notice: back up a level, none")
        check(n.next(at(96), now: now).count == 1, "usage notice: at 5%")
        check(n.next(at(96, reset: now + 9000), now: now).count == 1, "usage notice: a new window tells again")
        check(n.next(at(99, reset: now + 20_000, age: 5000), now: now).isEmpty, "usage notice: an old reading tells nothing")
    }
}
