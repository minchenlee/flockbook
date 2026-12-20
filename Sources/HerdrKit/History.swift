import Foundation

/// One conversation Claude Code or Codex kept on this Mac (the History screen). The same reading as the helper's
/// `history` command (xplat/flockbook-modfeed/src/history.rs).
public struct HistorySession: Identifiable, Hashable, Sendable {
    public var agent: String        // "claude" or "codex"
    public var sessionID: String
    public var cwd: String?
    public var title: String?
    public var at: Date             // when the log last changed
    public var path: String
    /// A search's hit in what was written: the line that has the first word (History's search; nil otherwise).
    public var match: String? = nil
    public var id: String { path }
    public init(agent: String, sessionID: String, cwd: String?, title: String?, at: Date, path: String) {
        self.agent = agent; self.sessionID = sessionID; self.cwd = cwd; self.title = title; self.at = at; self.path = path
    }
    public var shownTitle: String { title ?? "(no message) \(sessionID.prefix(8))" }
}

/// One message of a conversation's preview.
public struct HistoryTurn: Identifiable, Hashable, Sendable {
    public var id: Int
    public var user: Bool
    public var text: String
    public init(id: Int, user: Bool, text: String) { self.id = id; self.user = user; self.text = text }
}

public enum History {
    /// UserDefaults key of the setting (a Bool, on when never set).
    public static let onKey = "history"
    public static let defaultLimit = 200
    static let headBytes = 256 * 1024
    static let titleCharacters = 160
    public static let showItems = 60
    static let showCharacters = 4000
    /// How much of a log's end the preview reads.
    static let tailBytes = 2 * 1024 * 1024

    public static func name(_ agent: String) -> String { agent == "claude" ? "Claude Code" : agent == "codex" ? "Codex" : agent }

    /// One line for a title: the first line with text, without what an agent's own wrapper put in. Nil when nothing is left.
    public static func title(_ text: String) -> String? {
        let cleaned = withoutNoise(text).trimmingCharacters(in: .whitespacesAndNewlines)
        if cleaned.isEmpty || cleaned.hasPrefix("Caveat:") || cleaned.hasPrefix("[Request interrupted") || cleaned.hasPrefix("# AGENTS.md instructions") { return nil }
        // A message another program wrapped (a relayed message, a wake): the words inside its tags.
        let t = cleaned.hasPrefix("<") ? untagged(cleaned) : cleaned
        guard let line = t.split(whereSeparator: \.isNewline).map({ $0.trimmingCharacters(in: .whitespaces) }).first(where: { !$0.isEmpty }) else { return nil }
        return line.count > titleCharacters ? String(line.prefix(titleCharacters)) + "…" : line
    }

    /// Blocks an agent's own wrapper puts in a message: never what the person wrote.
    static let noiseTags = ["command-name", "command-message", "command-args", "local-command-stdout", "local-command-stderr", "local-command-caveat", "system-reminder",
                            "environment_context", "user_instructions", "INSTRUCTIONS", "task-notification", "user-prompt-submit-hook", "turn_aborted", "bash-input", "bash-stdout", "bash-stderr"]

    /// `text` without the wrapper's own blocks, each from its opening tag to its closing one (to the end when it is not closed).
    static func withoutNoise(_ text: String) -> String {
        var s = text
        for tag in noiseTags {
            let open = "<\(tag)", close = "</\(tag)>"
            var out = "", rest = Substring(s)
            while let r = rest.range(of: open) {
                let after = rest[r.upperBound...]
                // "<command-name" must not take "<command-names>".
                guard let next = after.first, ">\n /".contains(next) else { out += rest[..<r.upperBound]; rest = after; continue }
                out += rest[..<r.lowerBound]
                out += "\n"
                rest = after.range(of: close).map { after[$0.upperBound...] } ?? Substring()
            }
            s = out + rest
        }
        return s
    }

    /// `text` with every `<...>` tag taken out (a line break in its place).
    static func untagged(_ text: String) -> String {
        var out = "", inside = false
        for c in text {
            if c == "<" { inside = true }
            else if c == ">", inside { inside = false; out.append("\n") }
            else if !inside { out.append(c) }
        }
        return out
    }

    /// The name a Claude Code conversation was given: the last `custom-title` line (the person's `/rename`), else the
    /// last `ai-title` line (Claude Code's own), in the log's start (`lines`) or its end.
    static func claudeName(path: String, lines: [[String: Any]]) -> String? {
        var all = lines
        let size = ((try? FileManager.default.attributesOfItem(atPath: path))?[.size] as? NSNumber)?.intValue ?? 0
        if size > headBytes, let text = Usage.tail(URL(fileURLWithPath: path), bytes: 64 * 1024) {
            for l in text.split(whereSeparator: \.isNewline) {
                if let o = try? JSONSerialization.jsonObject(with: Data(l.utf8)) as? [String: Any] { all.append(o) }
            }
        }
        func named(_ kind: String, _ key: String) -> String? {
            all.filter { ($0["type"] as? String) == kind }.compactMap { ($0[key] as? String) ?? ($0["title"] as? String) }.compactMap { title($0) }.last
        }
        return named("custom-title", "customTitle") ?? named("ai-title", "aiTitle")
    }

    /// The text of a message's `content`: a string, or the `text` parts of a list.
    static func contentText(_ c: Any?) -> [String] {
        if let s = c as? String { return [s] }
        if let a = c as? [Any] { return a.compactMap { ($0 as? [String: Any])?["text"] as? String } }
        return []
    }

    /// The first lines of a log (up to `headBytes`), each parsed as a JSON object.
    static func head(_ path: String) -> [[String: Any]] {
        guard let f = FileHandle(forReadingAtPath: path) else { return [] }
        defer { try? f.close() }
        guard let data = try? f.read(upToCount: headBytes) else { return [] }
        return data.split(separator: UInt8(ascii: "\n")).compactMap { (try? JSONSerialization.jsonObject(with: Data($0))) as? [String: Any] }
    }

    /// A Claude Code log's folder and first message. A log of a side agent (`isSidechain`) is not a conversation.
    public static func claudeSession(path: String, at: Date) -> HistorySession? {
        let id = ((path as NSString).lastPathComponent as NSString).deletingPathExtension
        let lines = head(path)
        if lines.isEmpty || lines.contains(where: { ($0["isSidechain"] as? Bool) == true }) { return nil }
        let cwd = lines.lazy.compactMap { $0["cwd"] as? String }.first
        var found: String? = claudeName(path: path, lines: lines)
        for l in lines where found == nil && (l["type"] as? String) == "user" && (l["isMeta"] as? Bool) != true {
            if let t = contentText((l["message"] as? [String: Any])?["content"]).lazy.compactMap({ title($0) }).first { found = t; break }
        }
        return HistorySession(agent: "claude", sessionID: id, cwd: cwd, title: found, at: at, path: path)
    }

    /// A Codex rollout's id and folder (`session_meta`) and first message.
    public static func codexSession(path: String, at: Date) -> HistorySession? {
        let lines = head(path)
        guard let meta = lines.first(where: { ($0["type"] as? String) == "session_meta" })?["payload"] as? [String: Any],
              let id = meta["id"] as? String else { return nil }
        var found: String?
        for l in lines {
            guard let p = l["payload"] as? [String: Any], (p["type"] as? String) == "message", (p["role"] as? String) == "user" else { continue }
            if let t = contentText(p["content"]).lazy.compactMap({ title($0) }).first { found = t; break }
        }
        return HistorySession(agent: "codex", sessionID: id, cwd: meta["cwd"] as? String, title: found, at: at, path: path)
    }

    /// The entries right in `dir`, with what `keys` says about each (read with the listing, not one file at a time).
    static func entries(_ dir: String, _ keys: [URLResourceKey]) -> [URL] {
        (try? FileManager.default.contentsOfDirectory(at: URL(fileURLWithPath: dir, isDirectory: true), includingPropertiesForKeys: keys)) ?? []
    }

    /// Folders right in `dir` (links are not followed).
    static func folders(_ dir: String) -> [String] {
        entries(dir, [.isDirectoryKey, .isSymbolicLinkKey]).filter {
            let v = try? $0.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
            return v?.isDirectory == true && v?.isSymbolicLink != true
        }.map { dir + "/" + $0.lastPathComponent }
    }

    /// Regular `.jsonl` files right in `dir` (links are not followed) whose name starts with `prefix`, with their change time.
    static func logs(_ dir: String, prefix: String = "") -> [(String, Date)] {
        let keys: [URLResourceKey] = [.isRegularFileKey, .isSymbolicLinkKey, .contentModificationDateKey]
        return entries(dir, keys).compactMap { u in
            let name = u.lastPathComponent
            guard name.hasSuffix(".jsonl"), name.hasPrefix(prefix), let v = try? u.resourceValues(forKeys: Set(keys)),
                  v.isRegularFile == true, v.isSymbolicLink != true, let m = v.contentModificationDate else { return nil }
            return (dir + "/" + name, m)
        }
    }

    /// Every log under Claude Code's `projects` folder and Codex's `sessions` folder, newest first.
    static func allLogs(claudeProjects: String, codexSessions: String) -> [(agent: String, path: String, at: Date)] {
        var files: [(agent: String, path: String, at: Date)] = folders(claudeProjects).flatMap { logs($0) }.map { (agent: "claude", path: $0.0, at: $0.1) }
        let days = folders(codexSessions).flatMap { folders($0) }.flatMap { folders($0) }
        files += days.flatMap { logs($0, prefix: "rollout-") }.map { (agent: "codex", path: $0.0, at: $0.1) }
        files.sort { $0.at != $1.at ? $0.at > $1.at : $0.path < $1.path }
        return files
    }

    static func session(_ f: (agent: String, path: String, at: Date)) -> HistorySession? {
        f.agent == "claude" ? claudeSession(path: f.path, at: f.at) : codexSession(path: f.path, at: f.at)
    }

    static func trimmed(_ folder: String?) -> String? { folder.map { $0.hasSuffix("/") && $0.count > 1 ? String($0.dropLast()) : $0 } }

    /// The conversations under Claude Code's `projects` folder and Codex's `sessions` folder, newest first, at most
    /// `limit`. `folder`: only those that ran in that folder.
    public static func list(claudeProjects: String, codexSessions: String, folder: String? = nil, limit: Int = defaultLimit) -> [HistorySession] {
        listing(claudeProjects: claudeProjects, codexSessions: codexSessions, folder: folder, limit: limit).sessions
    }

    /// `list`, and how many logs there are in all (`more`: the list stopped at `limit` with older ones left).
    public static func listing(claudeProjects: String, codexSessions: String, folder: String? = nil, agent: String? = nil, limit: Int = defaultLimit) -> (sessions: [HistorySession], more: Bool) {
        let files = allLogs(claudeProjects: claudeProjects, codexSessions: codexSessions).filter { agent == nil || $0.agent == agent }
        let want = trimmed(folder)
        let budget = want != nil ? limit * 3 + 50 : limit + 50
        var out: [HistorySession] = []
        var used = 0
        for f in files.prefix(budget) {
            used += 1
            guard let s = session(f) else { continue }
            if let want, s.cwd != want { continue }
            out.append(s)
            if out.count >= limit { break }
        }
        return (out, out.count >= limit && used < files.count)
    }

    /// The words of a search, lowercased.
    static func words(_ typed: String) -> [String] { typed.lowercased().split(whereSeparator: \.isWhitespace).map(String.init) }

    /// Does `s` have every word in its title, folder, id or agent name?
    static func matchesInfo(_ s: HistorySession, words: [String]) -> Bool {
        let hay = "\(s.title ?? "") \(s.cwd ?? "") \(s.sessionID) \(name(s.agent))".lowercased()
        return words.allSatisfy { hay.contains($0) }
    }

    /// How much of a log's end a search reads (the helper's `history --query` reads the same).
    static let searchBytes = 32 * 1024 * 1024
    /// The longest line `match` keeps.
    static let matchCharacters = 140

    /// The last `bytes` of a file, without a line cut at the start.
    static func tailData(_ path: String, bytes: Int) -> Data? {
        guard let f = FileHandle(forReadingAtPath: path) else { return nil }
        defer { try? f.close() }
        let size = (try? f.seekToEnd()) ?? 0
        let from = size > UInt64(bytes) ? size - UInt64(bytes) : 0
        try? f.seek(toOffset: from)
        guard var data = try? f.readToEnd() else { return nil }
        if from > 0, let nl = data.firstIndex(of: UInt8(ascii: "\n")) { data = data[data.index(after: nl)...] }
        return data
    }

    /// What the person wrote and what the agent answered in some lines of a log: no tool output, and none of the
    /// blocks an agent's own wrapper puts in a message.
    static func messageTexts(_ data: Data) -> [String] {
        var parser = ConversationParser()
        for l in data.split(separator: UInt8(ascii: "\n")) { parser.feed(line: String(decoding: l, as: UTF8.self)) }
        return parser.items().compactMap { item in
            switch item.kind {
            case .userText(let t): let c = withoutNoise(t); return c.isEmpty ? nil : c
            case .assistantText(let t): return t
            default: return nil
            }
        }
    }

    /// The line of `text` that has `word` (case ignored), trimmed and cut to `matchCharacters`.
    static func matchLine(_ text: String, with word: String) -> String? {
        guard let l = text.split(whereSeparator: \.isNewline).first(where: { $0.lowercased().contains(word) }) else { return nil }
        let t = l.trimmingCharacters(in: .whitespaces)
        return t.count > matchCharacters ? String(t.prefix(matchCharacters - 1)) + "…" : t
    }

    /// `bytes` with A–Z made a–z (other bytes kept, so a word with no capital letter outside ASCII is found in it
    /// whatever its case was).
    static func asciiLowered(_ bytes: Data) -> [UInt8] {
        var out = [UInt8](bytes)
        out.withUnsafeMutableBufferPointer { b in
            for i in b.indices where b[i] &- 65 < 26 { b[i] |= 0x20 }
        }
        return out
    }

    /// Where `needle` is in `hay` from `from` on, nil when it is not.
    static func index(of needle: [UInt8], in hay: UnsafeBufferPointer<UInt8>, from: Int) -> Int? {
        guard let first = needle.first, needle.count <= hay.count - from else { return nil }
        var i = from
        let last = hay.count - needle.count
        while i <= last {
            guard let hit = UnsafeBufferPointer(rebasing: hay[i...last]).firstIndex(of: first) else { return nil }
            let at = i + hit
            var k = 1
            while k < needle.count, hay[at + k] == needle[k] { k += 1 }
            if k == needle.count { return at }
            i = at + 1
        }
        return nil
    }

    /// Whether `s` has every word in its title, folder, id or agent name, or in what was written in the conversation
    /// (the end of its log); nil when it does not. A hit found in the text carries `match`, the line that has it.
    /// Only the lines that have a word (case ignored, looked for in the raw bytes) are read as JSON.
    static func found(_ s: HistorySession, words: [String]) -> HistorySession? {
        let info = "\(s.title ?? "") \(s.cwd ?? "") \(s.sessionID) \(name(s.agent))".lowercased()
        var left = words.filter { !info.contains($0) }
        if left.isEmpty { return s }
        guard let data = tailData(s.path, bytes: searchBytes) else { return nil }
        let low = asciiLowered(data)
        // How a word stands in the log: JSON puts a backslash before a quote or a backslash.
        let needles = left.map { [Array($0.utf8), Array($0.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"").utf8)] }
        // The lines that have some word, in log order: the start of each.
        var starts = Set<Int>()
        let nl = UInt8(ascii: "\n")
        let ok: Bool = low.withUnsafeBufferPointer { hay in
            var all = true
            for forms in needles {
                var any = false
                for n in Set(forms) {
                    var from = 0
                    while let at = index(of: n, in: hay, from: from) {
                        any = true
                        var st = at
                        while st > 0, hay[st - 1] != nl { st -= 1 }
                        starts.insert(st)
                        var end = at + n.count
                        while end < hay.count, hay[end] != nl { end += 1 }
                        from = end + 1
                        if from >= hay.count { break }
                    }
                }
                if !any { all = false; break }
            }
            return all
        }
        guard ok else { return nil }
        var match: String?
        let base = data.startIndex
        for st in starts.sorted() {
            // With the record after it: Claude Code's words logged as thinking show as text only once the tool call
            // of the same message follows.
            let end = low[st...].firstIndex(of: nl) ?? low.count
            let next = end < low.count ? low[(end + 1)...].firstIndex(of: nl) ?? low.count : end
            let texts = messageTexts(data[(base + st)..<(base + next)])
            for t in texts {
                let l = t.lowercased()
                left.removeAll { w in
                    guard l.contains(w) else { return false }
                    if match == nil { match = matchLine(t, with: w) }
                    return true
                }
            }
            if left.isEmpty { var hit = s; hit.match = match; return hit }
        }
        return nil
    }

    /// The conversations, newest first, that have every typed word in their title, folder, id, agent name or what
    /// was written in them, searched in all logs (not only the newest `limit`); at most `limit`. The same rule as the
    /// helper's `history --query`. Logs are read a few at a time, side by side; `progress` gets the hits so far after
    /// each few. Stops early when `cancelled` says so.
    public static func search(claudeProjects: String, codexSessions: String, folder: String? = nil, agent: String? = nil, typed: String, limit: Int = defaultLimit,
                              cancelled: () -> Bool = { false }, progress: ([HistorySession]) -> Void = { _ in }) -> [HistorySession] {
        let w = words(typed)
        if w.isEmpty { return listing(claudeProjects: claudeProjects, codexSessions: codexSessions, folder: folder, agent: agent, limit: limit).sessions }
        let want = trimmed(folder)
        let files = allLogs(claudeProjects: claudeProjects, codexSessions: codexSessions).filter { agent == nil || $0.agent == agent }
        var out: [HistorySession] = []
        let side = max(2, min(4, ProcessInfo.processInfo.activeProcessorCount / 2))
        var i = 0
        while i < files.count, out.count < limit, !cancelled() {
            let chunk = Array(files[i..<min(i + side, files.count)])
            i += chunk.count
            let hits = Slots(chunk.count)
            DispatchQueue.concurrentPerform(iterations: chunk.count) { k in
                guard let s = session(chunk[k]) else { return }
                if let want, s.cwd != want { return }
                hits.p[k] = found(s, words: w)
            }
            let before = out.count
            out += hits.p.compactMap { $0 }.prefix(limit - out.count)
            if out.count > before { progress(out) }
        }
        return out
    }

    /// One place for each log read side by side; each is written by one worker only.
    final class Slots: @unchecked Sendable {
        let p: UnsafeMutableBufferPointer<HistorySession?>
        init(_ n: Int) { p = .allocate(capacity: n); p.initialize(repeating: nil) }
        deinit { p.deinitialize(); p.deallocate() }
    }

    /// An id that is safe as one word of a command (letters, digits, `-`, `_`).
    static func plain(_ id: String) -> Bool {
        !id.isEmpty && id.unicodeScalars.allSatisfy { $0.isASCII && (CharacterSet.alphanumerics.contains($0) || $0 == "-" || $0 == "_") }
    }

    /// The agent's own command that goes on with the conversation; nil when the id is not a plain one.
    public static func resume(_ s: HistorySession) -> [String]? {
        guard plain(s.sessionID) else { return nil }
        return s.agent == "claude" ? ["claude", "--resume", s.sessionID] : s.agent == "codex" ? ["codex", "resume", s.sessionID] : nil
    }

    /// The command that starts a new conversation from this one (Claude Code only).
    public static func fork(_ s: HistorySession) -> [String]? {
        guard plain(s.sessionID), s.agent == "claude" else { return nil }
        return ["claude", "--resume", s.sessionID, "--fork-session"]
    }

    /// The command as one line for a shell.
    public static func line(_ argv: [String]) -> String { argv.joined(separator: " ") }

    /// The sessions whose title, folder, id or agent name has every typed word (case ignored).
    public static func filtered(_ sessions: [HistorySession], typed: String) -> [HistorySession] {
        let w = words(typed)
        if w.isEmpty { return sessions }
        return sessions.filter { matchesInfo($0, words: w) }
    }

    /// "Today", "Yesterday", else "Mon 12 Jan" (with the year when it is another one).
    public static func day(_ d: Date, now: Date, calendar: Calendar = .current) -> String {
        let diff = calendar.dateComponents([.day], from: calendar.startOfDay(for: d), to: calendar.startOfDay(for: now)).day ?? 0
        if diff <= 0 { return "Today" }
        if diff == 1 { return "Yesterday" }
        let f = DateFormatter()
        f.calendar = calendar; f.timeZone = calendar.timeZone; f.locale = Locale(identifier: "en_GB")
        f.dateFormat = calendar.component(.year, from: d) == calendar.component(.year, from: now) ? "EEE d MMM" : "EEE d MMM yyyy"
        return f.string(from: d)
    }

    /// Sessions by day, in the order given (newest first).
    public static func byDay(_ sessions: [HistorySession], now: Date, calendar: Calendar = .current) -> [(day: String, items: [HistorySession])] {
        var out: [(day: String, items: [HistorySession])] = []
        for s in sessions {
            let d = day(s.at, now: now, calendar: calendar)
            if out.last?.day == d { out[out.count - 1].items.append(s) } else { out.append((day: d, items: [s])) }
        }
        return out
    }

    /// "~/w/app" for a path under the home folder, and only its end when long.
    public static func shortFolder(_ path: String?, home: String = NSHomeDirectory()) -> String {
        guard var p = path, !p.isEmpty else { return "no folder" }
        if p == home { p = "~" } else if p.hasPrefix(home + "/") { p = "~" + p.dropFirst(home.count) }
        return p.count > 40 ? "…" + p.suffix(39) : p
    }

    /// The last messages of a log, oldest first: what the person wrote and what the agent answered. Only the end of a
    /// long log is read. `earlier`: older messages were left out.
    public static func turns(path: String, agent: String) -> (turns: [HistoryTurn], earlier: Bool) {
        guard let f = FileHandle(forReadingAtPath: path) else { return ([], false) }
        defer { try? f.close() }
        let size = (try? f.seekToEnd()) ?? 0
        let from = size > UInt64(tailBytes) ? size - UInt64(tailBytes) : 0
        try? f.seek(toOffset: from)
        guard let data = try? f.readToEnd() else { return ([], false) }
        var lines = data.split(separator: UInt8(ascii: "\n"))
        if from > 0, !lines.isEmpty { lines.removeFirst() }   // a cut line
        var parser = ConversationParser()
        for l in lines { parser.feed(line: String(decoding: l, as: UTF8.self)) }
        var all: [HistoryTurn] = []
        for item in parser.items() {
            switch item.kind {
            case .userText(let t): all.append(HistoryTurn(id: all.count, user: true, text: cut(t)))
            case .assistantText(let t): all.append(HistoryTurn(id: all.count, user: false, text: cut(t)))
            default: break
            }
        }
        let skipped = max(0, all.count - showItems)
        return (Array(all.dropFirst(skipped)), skipped > 0 || from > 0)
    }

    static func cut(_ s: String) -> String { s.count <= showCharacters ? s : String(s.prefix(showCharacters)) + "…" }
}
