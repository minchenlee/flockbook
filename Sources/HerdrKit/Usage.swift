import Foundation

// How much of a subscription's allowance is left (Rust: herdr-core `usage.rs`; the mod's helper answers `quota` from
// it). Only numbers the provider itself reports are read; nothing is estimated from token counts.
//
// - Claude Code: `rate_limits` in the status line JSON that Flockbook's wrapper saves per session (`StatusLineFolder`).
//   Claude Code sends it to Pro, Max and Ultra subscribers after a session's first API response.
// - Codex: `rate_limits` in the `token_count` events of its rollout logs.
//
// An account's allowance is the same in every session, so the newest reading of any session is the one shown.

/// One window of an allowance: how long it is, how much is used, and when it starts over.
public struct UsageWindow: Hashable, Sendable {
    /// The window's length in minutes: 300 (5 hours), 10080 (7 days).
    public var minutes: Int
    /// 0 to 100.
    public var used: Double
    /// Unix seconds; nil when the provider did not say.
    public var resetsAt: Int?

    public init(minutes: Int, used: Double, resetsAt: Int?) { self.minutes = minutes; self.used = used; self.resetsAt = resetsAt }

    /// Whole percent left, 0 to 100.
    public var left: Int { Int(min(max((100 - used).rounded(), 0), 100)) }
    /// "5h", "7d", "90m".
    public var label: String { Usage.label(minutes) }
    /// The lowest of 20, 10 and 5 that `left` is at or under; nil above 20. A notice goes out once per level.
    public var level: Int? { Usage.level(left) }
}

/// An account's newest reading.
public struct UsageReading: Hashable, Sendable {
    /// "claude" or "codex".
    public var agent: String
    /// "statusline" or "rollout".
    public var source: String
    /// Shortest window first. Never empty.
    public var windows: [UsageWindow]
    /// When the provider said it, Unix seconds.
    public var at: Int

    public init(agent: String, source: String, windows: [UsageWindow], at: Int) {
        self.agent = agent; self.source = source; self.windows = windows; self.at = at
    }

    /// The window with the least left; the shorter one on a tie.
    public var tightest: UsageWindow? {
        windows.min { a, b in a.left != b.left ? a.left < b.left : a.minutes < b.minutes }
    }

    /// The two rings: the week outside and five hours inside; an account with other windows: the longest outside,
    /// the shortest inside. One window: the outer ring alone.
    public var rings: (outer: UsageWindow?, inner: UsageWindow?) {
        guard let longest = windows.max(by: { $0.minutes < $1.minutes }) else { return (nil, nil) }
        let outer = windows.first { $0.minutes == Usage.week } ?? longest
        let inner = windows.first { $0.minutes == Usage.fiveHours } ?? (windows.count > 1 ? windows.min { $0.minutes < $1.minutes } : nil)
        return (outer, inner == outer ? nil : inner)
    }

    /// "5h 15% left · 7d 81% left".
    public var text: String { windows.map { "\($0.label) \($0.left)% left" }.joined(separator: " · ") }

    /// "Claude Code: 5h 15% left (again in 2h), 7d 81% left (again in 4d 2h)"; an old reading says how old.
    public func tip(now: Int) -> String {
        let parts = windows.map { w in "\(w.label) \(w.left)% left" + (w.resetsAt.map { " (again in \(Usage.countdown($0, now: now)))" } ?? "") }
        let age = now - at
        return "\(Usage.name(agent)): \(parts.joined(separator: ", "))" + (age > Usage.staleSeconds ? ". Read \(Usage.ago(age)) ago" : "")
    }

    /// " · read 2h ago" for an old reading (the numbers may have changed since), else "".
    public func oldText(now: Int) -> String { stale(now: now) ? " · read \(Usage.ago(now - at)) ago" : "" }

    /// Older than `Usage.staleSeconds`: drawn dim.
    public func stale(now: Int) -> Bool { now - at > Usage.staleSeconds }
}

public enum Usage {
    public static let levels = [20, 10, 5]
    public static let fiveHours = 300
    public static let week = 10_080
    /// A reading older than this is marked as old.
    public static let staleSeconds = 600
    /// How many of the newest rollout logs are looked at, how much of each one's end, and how old one may be.
    /// How many day folders are listed: a resumed session keeps writing the log in its first day's folder.
    public static let codexDayFolders = 60
    public static let codexFiles = 6
    /// The most logs opened while looking for `codexFiles` that have a reading: logs without one (a short `codex exec`,
    /// a session that ended before its first answer) do not use up the `codexFiles`.
    public static let codexOpened = 60
    public static let codexTail = 512 * 1024
    public static let codexMaxAge = 7 * 86_400
    /// The defaults keys of the two switches (Settings > General > Usage); both on unless stored off.
    public static let onKey = "usage"
    public static let noticeKey = "usageNotice"
    /// The account the toolbar shows: "auto" (the shown agent's), "claude" or "codex".
    public static let pinKey = "usagePin"

    /// The account to show: the pinned one, or with "auto" (or an unknown value) the shown agent's when it has a
    /// reading, else the first reading. Nil when the pinned account has no reading, or there is none at all.
    public static func pinned(_ readings: [UsageReading], pin: String, kind: String?) -> UsageReading? {
        if pin == "claude" || pin == "codex" { return readings.first { $0.agent == pin } }
        return readings.first { $0.agent == kind } ?? readings.first
    }

    public static func name(_ agent: String) -> String { agent == "claude" ? "Claude Code" : agent == "codex" ? "Codex" : agent }

    public static func level(_ left: Int) -> Int? { levels.filter { left <= $0 }.min() }

    public static func label(_ minutes: Int) -> String {
        if minutes > 0, minutes % 1440 == 0 { return "\(minutes / 1440)d" }
        if minutes > 0, minutes % 60 == 0 { return "\(minutes / 60)h" }
        return "\(minutes)m"
    }

    /// How old a reading is, in words: "20 min", "2h", "3d".
    public static func ago(_ seconds: Int) -> String {
        let m = Int((Double(seconds) / 60).rounded())
        if m < 90 { return "\(max(1, m)) min" }
        let h = Int((Double(m) / 60).rounded())
        return h < 48 ? "\(h)h" : "\(Int((Double(h) / 24).rounded()))d"
    }

    /// A window in words (a tooltip): "5-hour limit: 14% left. Starts again in 1h 58m."
    public static func windowTip(_ w: UsageWindow, now: Int) -> String {
        let name = w.minutes == fiveHours ? "5-hour limit" : w.minutes == week ? "7-day limit" : "\(w.label) limit"
        return "\(name): \(w.left)% left." + (w.resetsAt.map { " Starts again in \(countdown($0, now: now))." } ?? "")
    }

    /// "4d 3h", "2h 14m", "12m", "now": the time from `now` to `resetsAt` (Unix seconds), two units at most.
    public static func countdown(_ resetsAt: Int, now: Int) -> String {
        let s = resetsAt - now
        if s < 60 { return "now" }
        let d = s / 86_400, h = (s % 86_400) / 3600, m = (s % 3600) / 60
        if d > 0 { return h > 0 ? "\(d)d \(h)h" : "\(d)d" }
        if h > 0 { return m > 0 ? "\(h)h \(m)m" : "\(h)h" }
        return "\(m)m"
    }

    /// The share a ring draws, 0 to 1 in steps of 5%: a little that is left never draws as none, and less than all
    /// never as all.
    public static func step(_ left: Int) -> Double {
        let s = min(max(Int((Double(left) / 5).rounded()) * 5, 0), 100)
        let shown = left > 0 && s == 0 ? 5 : left < 100 && s == 100 ? 95 : s
        return Double(shown) / 100
    }

    static func number(_ v: Any?) -> Double? {
        // A JSON true is an NSNumber too: not a number here.
        guard let n = v as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID(), n.doubleValue.isFinite else { return nil }
        return n.doubleValue
    }

    /// A number as a whole one; nil when it is too large to be a time or a length.
    static func whole(_ d: Double) -> Int? { abs(d) < 1e15 ? Int(d) : nil }

    static func window(_ v: Any?, minutes: Int, usedKey: String, now: Int) -> UsageWindow? {
        guard let o = v as? [String: Any], let used = number(o[usedKey]), minutes > 0 else { return nil }
        let resets = number(o["resets_at"]).flatMap(whole).flatMap { $0 > 0 ? $0 : nil }
        // A window whose reset time has passed has started over: nothing of it is used yet, and when it ends next is
        // not known until the provider says (left out, the ring would vanish exactly when the whole limit is back).
        if let resets, resets <= now { return UsageWindow(minutes: minutes, used: 0, resetsAt: nil) }
        return UsageWindow(minutes: minutes, used: min(max(used, 0), 100), resetsAt: resets)
    }

    static func sorted(_ w: [UsageWindow]) -> [UsageWindow] {
        var seen = Set<Int>()
        return w.sorted { $0.minutes < $1.minutes }.filter { seen.insert($0.minutes).inserted }
    }

    /// The windows in Claude Code's status line JSON (`rate_limits.five_hour`, `rate_limits.seven_day`); empty when it
    /// has none (an API key, a session before its first response, a plan without them).
    public static func claudeWindows(json: Data, now: Int) -> [UsageWindow] {
        guard json.count <= ClaudeStatusInfo.maxBytes, let o = (try? JSONSerialization.jsonObject(with: json)) as? [String: Any],
              let rl = o["rate_limits"] as? [String: Any] else { return [] }
        return sorted([("five_hour", fiveHours), ("seven_day", week)].compactMap { window(rl[$0.0], minutes: $0.1, usedKey: "used_percentage", now: now) })
    }

    /// One rollout line's limits: whose they are (`limit_id`; nil or "codex" is the account's own), their name when
    /// the line gives one (`limit_name`), the windows, and when the line was written. Nil when the line is not a
    /// `token_count` event with limits.
    public static func codexLimit(line: String, now: Int) -> (id: String?, name: String?, windows: [UsageWindow], at: Int?)? {
        guard line.contains("\"rate_limits\""), let o = (try? JSONSerialization.jsonObject(with: Data(line.utf8))) as? [String: Any],
              let p = o["payload"] as? [String: Any], p["type"] as? String == "token_count",
              let rl = p["rate_limits"] as? [String: Any] else { return nil }
        func text(_ k: String) -> String? {
            guard let t = (rl[k] as? String)?.trimmingCharacters(in: .whitespaces), !t.isEmpty, t.utf8.count <= 80 else { return nil }
            return t
        }
        let w = ["primary", "secondary"].compactMap { k -> UsageWindow? in
            guard let minutes = number((rl[k] as? [String: Any])?["window_minutes"]).flatMap(whole) else { return nil }
            return window(rl[k], minutes: minutes, usedKey: "used_percent", now: now)
        }
        guard !w.isEmpty else { return nil }
        return (text("limit_id"), text("limit_name"), sorted(w), (o["timestamp"] as? String).flatMap(time))
    }

    /// The account's windows of one rollout line, and when it was written; nil for another line, or for a limit with
    /// another `limit_id` than "codex" (one model's own: `codexModels`).
    public static func codexWindows(line: String, now: Int) -> (windows: [UsageWindow], at: Int?)? {
        guard let l = codexLimit(line: line, now: now) else { return nil }
        if let id = l.id, id != "codex" { return nil }
        return (l.windows, l.at)
    }

    /// An RFC 3339 time, with or without fractions of a second, as Unix seconds.
    static func time(_ s: String) -> Int? {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = f.date(from: s) { return Int(d.timeIntervalSince1970) }
        f.formatOptions = [.withInternetDateTime]
        return f.date(from: s).map { Int($0.timeIntervalSince1970) }
    }

    struct Found { var url: URL; var time: Int; var size: Int }

    /// Regular files of `dir` (links are not followed) that `keep` takes, newest first.
    static func newest(_ dir: URL, keep: (String) -> Bool) -> [Found] {
        let fm = FileManager.default
        guard let names = try? fm.contentsOfDirectory(atPath: dir.path) else { return [] }
        return names.filter(keep).compactMap { n -> Found? in
            let u = dir.appendingPathComponent(n)
            guard let a = try? fm.attributesOfItem(atPath: u.path), a[.type] as? FileAttributeType == .typeRegular,
                  let t = a[.modificationDate] as? Date else { return nil }
            return Found(url: u, time: Int(t.timeIntervalSince1970), size: (a[.size] as? NSNumber)?.intValue ?? 0)
        }
        .sorted { $0.time != $1.time ? $0.time > $1.time : $0.url.path < $1.url.path }
    }

    /// The newest status line record in the wrapper's folder that has windows still running. Records older than the
    /// folder's `maxAge` are not read.
    public static func claudeLatest(folder: URL, now: Date = Date()) -> UsageReading? {
        let n = Int(now.timeIntervalSince1970)
        for f in newest(folder, keep: { $0.hasSuffix(".json") }) {
            if n - f.time > Int(StatusLineFolder.maxAge) { break }
            guard f.size <= ClaudeStatusInfo.maxBytes, let data = try? Data(contentsOf: f.url) else { continue }
            let windows = claudeWindows(json: data, now: n)
            if !windows.isEmpty { return UsageReading(agent: "claude", source: "statusline", windows: windows, at: min(f.time, n)) }
        }
        return nil
    }

    /// The last `bytes` of a file as text.
    static func tail(_ url: URL, bytes: Int) -> String? {
        guard let h = try? FileHandle(forReadingFrom: url) else { return nil }
        defer { try? h.close() }
        guard let end = try? h.seekToEnd() else { return nil }
        let from = end > UInt64(bytes) ? end - UInt64(bytes) : 0
        guard (try? h.seek(toOffset: from)) != nil, let data = try? h.read(upToCount: bytes) else { return nil }
        return String(decoding: data, as: UTF8.self)
    }

    /// The day folders `sessions/YYYY/MM/DD`, newest first, at most `count`.
    static func codexDays(_ sessions: URL, count: Int) -> [URL] {
        func numbered(_ dir: URL, _ digits: Int) -> [URL] {
            let fm = FileManager.default
            guard let names = try? fm.contentsOfDirectory(atPath: dir.path) else { return [] }
            return names.filter { $0.utf8.count == digits && $0.utf8.allSatisfy { (0x30...0x39).contains($0) } }.sorted().reversed()
                .map { dir.appendingPathComponent($0, isDirectory: true) }
                .filter { ((try? fm.attributesOfItem(atPath: $0.path))?[.type] as? FileAttributeType) == .typeDirectory }
        }
        var out: [URL] = []
        for y in numbered(sessions, 4) {
            for m in numbered(y, 2) {
                for d in numbered(m, 2) {
                    out.append(d)
                    if out.count >= count { return out }
                }
            }
        }
        return out
    }

    /// The newest reading in Codex's rollout logs under `sessions` (`~/.codex/sessions`): the last `token_count` event
    /// with limits, of the newest logs of the last days.
    public static func codexLatest(sessions: URL, now: Date = Date()) -> UsageReading? {
        let n = Int(now.timeIntervalSince1970)
        let files = codexDays(sessions, count: codexDayFolders).flatMap { newest($0, keep: { $0.hasPrefix("rollout-") && $0.hasSuffix(".jsonl") }) }
            .sorted { $0.time != $1.time ? $0.time > $1.time : $0.url.path < $1.url.path }
        var best: UsageReading?
        var read = 0
        for f in files.prefix(codexOpened) {
            if n - f.time > codexMaxAge || read >= codexFiles { break }
            guard let text = tail(f.url, bytes: codexTail) else { continue }
            var found: (windows: [UsageWindow], at: Int?)?
            for line in text.split(separator: "\n", omittingEmptySubsequences: true).reversed() {
                if let w = codexWindows(line: String(line), now: n) { found = w; break }
            }
            guard let found else { continue }
            read += 1
            let at = min(found.at ?? f.time, n)
            if best == nil || at > best!.at { best = UsageReading(agent: "codex", source: "rollout", windows: found.windows, at: at) }
        }
        return best
    }
}

/// A limit that is one model's own (a `limit_id` other than "codex"), as Codex reports it beside the account's.
public struct ModelUsage: Hashable, Sendable {
    public var id: String
    /// The name the provider gives it, when it gives one.
    public var name: String?
    public var windows: [UsageWindow]
    public var at: Int
}

extension Usage {
    /// The newest reading of each model's own limit in the same logs `codexLatest` reads, by id.
    public static func codexModels(sessions: URL, now: Date = Date()) -> [ModelUsage] {
        let n = Int(now.timeIntervalSince1970)
        let files = codexDays(sessions, count: codexDayFolders).flatMap { newest($0, keep: { $0.hasPrefix("rollout-") && $0.hasSuffix(".jsonl") }) }
            .sorted { $0.time != $1.time ? $0.time > $1.time : $0.url.path < $1.url.path }
        var out: [String: ModelUsage] = [:]
        var read = 0
        for f in files.prefix(codexOpened) {
            if n - f.time > codexMaxAge || read >= codexFiles { break }
            guard let text = tail(f.url, bytes: codexTail) else { continue }
            var seen = Set<String>()
            var any = false
            defer { if any { read += 1 } }
            for line in text.split(separator: "\n", omittingEmptySubsequences: true).reversed() {
                guard let l = codexLimit(line: String(line), now: n) else { continue }
                any = true
                guard let id = l.id, id != "codex", seen.insert(id).inserted else { continue }
                let at = min(l.at ?? f.time, n)
                if let had = out[id], had.at >= at { continue }
                out[id] = ModelUsage(id: id, name: l.name, windows: l.windows, at: at)
            }
        }
        return out.values.sorted { $0.id < $1.id }
    }
}

/// The low-usage notices already shown: once for each level (20, 10, 5% left) of a window, until that window starts again.
public struct UsageNotices: Sendable {
    public struct Told: Hashable, Sendable { public var level: Int; public var resetsAt: Int? }
    public struct Notice: Hashable, Sendable { public var id: String; public var title: String; public var body: String }
    public private(set) var told: [String: Told] = [:]
    public init() {}

    /// The notices to show for these readings now. An old reading tells nothing.
    public mutating func next(_ readings: [UsageReading], now: Int) -> [Notice] {
        var out: [Notice] = []
        for r in readings where !r.stale(now: now) {
            for w in r.windows {
                let key = "\(r.agent)/\(w.minutes)", was = told[key]
                let fresh = was == nil || was?.resetsAt != w.resetsAt
                guard let level = w.level else { if was != nil, fresh { told[key] = nil }; continue }
                if !fresh, let was, was.level <= level { continue }
                told[key] = Told(level: level, resetsAt: w.resetsAt)
                out.append(Notice(id: "usage-\(key)", title: "\(Usage.name(r.agent)): \(w.left)% of the \(w.label) limit left",
                                  body: w.resetsAt.map { "It starts again in \(Usage.countdown($0, now: now))." } ?? ""))
            }
        }
        return out
    }
}
