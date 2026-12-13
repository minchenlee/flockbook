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
        let t = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty || t.hasPrefix("<") || t.hasPrefix("Caveat:") || t.hasPrefix("[Request interrupted") { return nil }
        guard let line = t.split(whereSeparator: \.isNewline).map({ $0.trimmingCharacters(in: .whitespaces) }).first(where: { !$0.isEmpty }) else { return nil }
        return line.count > titleCharacters ? String(line.prefix(titleCharacters)) + "…" : line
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
        var found: String?
        for l in lines where (l["type"] as? String) == "user" && (l["isMeta"] as? Bool) != true {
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

    /// Folders right in `dir` (links are not followed).
    static func folders(_ dir: String) -> [String] {
        let fm = FileManager.default
        return ((try? fm.contentsOfDirectory(atPath: dir)) ?? []).map { dir + "/" + $0 }
            .filter { ((try? fm.attributesOfItem(atPath: $0))?[.type] as? FileAttributeType) == .typeDirectory }
    }

    /// Regular `.jsonl` files right in `dir` (links are not followed) whose name starts with `prefix`, with their change time.
    static func logs(_ dir: String, prefix: String = "") -> [(String, Date)] {
        let fm = FileManager.default
        return ((try? fm.contentsOfDirectory(atPath: dir)) ?? []).filter { $0.hasSuffix(".jsonl") && $0.hasPrefix(prefix) }.compactMap { name in
            let p = dir + "/" + name
            guard let a = try? fm.attributesOfItem(atPath: p), (a[.type] as? FileAttributeType) == .typeRegular, let m = a[.modificationDate] as? Date else { return nil }
            return (p, m)
        }
    }

    /// The conversations under Claude Code's `projects` folder and Codex's `sessions` folder, newest first, at most
    /// `limit`. `folder`: only those that ran in that folder.
    public static func list(claudeProjects: String, codexSessions: String, folder: String? = nil, limit: Int = defaultLimit) -> [HistorySession] {
        var files: [(agent: String, path: String, at: Date)] = folders(claudeProjects).flatMap { logs($0) }.map { (agent: "claude", path: $0.0, at: $0.1) }
        let days = folders(codexSessions).flatMap { folders($0) }.flatMap { folders($0) }
        files += days.flatMap { logs($0, prefix: "rollout-") }.map { (agent: "codex", path: $0.0, at: $0.1) }
        files.sort { $0.at != $1.at ? $0.at > $1.at : $0.path < $1.path }
        let want = folder.map { $0.hasSuffix("/") && $0.count > 1 ? String($0.dropLast()) : $0 }
        let budget = want != nil ? limit * 3 + 50 : limit + 50
        var out: [HistorySession] = []
        for f in files.prefix(budget) {
            guard let s = f.agent == "claude" ? claudeSession(path: f.path, at: f.at) : codexSession(path: f.path, at: f.at) else { continue }
            if let want, s.cwd != want { continue }
            out.append(s)
            if out.count >= limit { break }
        }
        return out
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
        let words = typed.lowercased().split(whereSeparator: \.isWhitespace).map(String.init)
        if words.isEmpty { return sessions }
        return sessions.filter { s in
            let hay = "\(s.title ?? "") \(s.cwd ?? "") \(s.sessionID) \(name(s.agent))".lowercased()
            return words.allSatisfy { hay.contains($0) }
        }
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
