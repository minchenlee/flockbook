import Foundation

/// One conversation Claude Code or Codex kept on this Mac (the History screen). The same reading as the helper's
/// `history` command (xplat/flockbook-modfeed/src/history.rs).
public struct HistorySession: Identifiable, Hashable, Sendable, Codable {
    public var agent: String        // "claude" or "codex"
    public var sessionID: String
    public var cwd: String?
    public var title: String?
    public var at: Date             // when the log last changed
    public var path: String
    /// A search's hit in what was written: the line that has the first word (History's search; nil otherwise).
    public var match: String? = nil
    /// Run with no one at it (`claude -p`, the Agent SDK, `codex exec`): the screen folds these together.
    public var auto: Bool = false
    /// The git branch it ran on, as the agent wrote it.
    public var branch: String? = nil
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
    /// It has one of the search's words.
    public var hit: Bool = false
    public init(id: Int, user: Bool, text: String, hit: Bool = false) { self.id = id; self.user = user; self.text = text; self.hit = hit }
}

/// What the screen says about a conversation over its messages (the helper's `info` line): when it started, its
/// branch, the first thing the person wrote, and (for a log up to `History.countBytes`) how many messages, files
/// changed and commands run (nil when not counted).
public struct HistoryInfo: Hashable, Sendable {
    public var started: Date?
    public var branch: String?
    public var first: String?
    public var messages: Int?
    public var edited: Int?
    public var commands: Int?
    public init(started: Date? = nil, branch: String? = nil, first: String? = nil, messages: Int? = nil, edited: Int? = nil, commands: Int? = nil) {
        self.started = started; self.branch = branch; self.first = first; self.messages = messages; self.edited = edited; self.commands = commands
    }
}

/// A conversation's messages for the preview. `earlier`/`later`: messages were left out before or after them.
public struct HistoryPreview: Hashable, Sendable {
    public var turns: [HistoryTurn]
    public var earlier: Bool
    public var later: Bool
    public init(turns: [HistoryTurn], earlier: Bool, later: Bool) { self.turns = turns; self.earlier = earlier; self.later = later }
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
        // "&lt;!-- reply --&gt;": a message that was written escaped reads as the tags it stands for.
        let cleaned = withoutNoise(entities(text)).trimmingCharacters(in: .whitespacesAndNewlines)
        if cleaned.isEmpty || cleaned.hasPrefix("Caveat:") || cleaned.hasPrefix("[Request interrupted") || cleaned.hasPrefix("# AGENTS.md instructions") { return nil }
        // A message another program wrapped (a relayed message, a wake): the words inside its tags.
        let t = cleaned.hasPrefix("<") ? untagged(cleaned) : cleaned
        guard let line = t.split(whereSeparator: \.isNewline).map({ plainLine(String($0)) }).first(where: { !$0.isEmpty }) else { return nil }
        return line.count > titleCharacters ? String(line.prefix(titleCharacters)) + "…" : line
    }

    /// `text` with HTML's character references read: `&lt;` is `<`, `&amp;` is `&`, `&#39;` and `&#x27;` are `'`.
    /// One that is not known stays as it is. The same as the helper's `entities`.
    public static func entities(_ text: String) -> String {
        guard text.contains("&") else { return text }
        let named: [String: Character] = ["lt": "<", "gt": ">", "amp": "&", "quot": "\"", "apos": "'", "nbsp": " "]
        var out = ""
        var rest = Substring(text)
        while let amp = rest.firstIndex(of: "&") {
            out += rest[..<amp]
            let after = rest[rest.index(after: amp)...]
            let name = after.prefix { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "#") }
            var c: Character?
            if name.endIndex < after.endIndex, after[name.endIndex] == ";" {
                let n = String(name)
                if let x = named[n] { c = x }
                else if n.hasPrefix("#x") || n.hasPrefix("#X") { c = UInt32(n.dropFirst(2), radix: 16).flatMap(Unicode.Scalar.init).map(Character.init) }
                else if n.hasPrefix("#") { c = UInt32(n.dropFirst()).flatMap(Unicode.Scalar.init).map(Character.init) }
            }
            if let c {
                out.append(c)
                rest = after[after.index(after: name.endIndex)...]
            } else {
                out.append("&")
                rest = after
            }
        }
        return out + rest
    }

    /// One line as plain words: Markdown's marks taken out (a heading's `#`, a quote's `>`, a list's `-` or `1.`,
    /// `**`, `~~`, backticks, a link's address), spaces made single, trimmed. `_` stays. The same as the helper's.
    public static func plainLine(_ line: String) -> String {
        var t = Substring(line.trimmingCharacters(in: .whitespaces))
        while true {
            let before = t
            // A heading's `#`s only with a space after them: "#12" is a pull request.
            let hashes = t.prefix { $0 == "#" }.count
            if hashes > 0, hashes <= 6, t.dropFirst(hashes).first == " " { t = t.dropFirst(hashes).drop { $0 == " " } }
            for mark in ["- [ ] ", "- [x] ", "> ", "- ", "* ", "+ "] where t.hasPrefix(mark) {
                t = t.dropFirst(mark.count).drop { $0 == " " }
                break
            }
            if t == ">" || t == "-" || t == "*" { t = "" }
            let digits = t.prefix { $0.isASCII && $0.isNumber }.count
            if digits > 0, digits < 4, t.dropFirst(digits).hasPrefix(". ") { t = t.dropFirst(digits + 2).drop { $0 == " " } }
            if t == before { break }
        }
        var s = String(t).replacingOccurrences(of: "**", with: "").replacingOccurrences(of: "~~", with: "").replacingOccurrences(of: "`", with: "")
        // [words](address): the words.
        while let mid = s.range(of: "]("), let open = s[..<mid.lowerBound].lastIndex(of: "["),
              let close = s[mid.upperBound...].firstIndex(of: ")") {
            s = String(s[..<open]) + String(s[s.index(after: open)..<mid.lowerBound]) + String(s[s.index(after: close)...])
        }
        return s.split(whereSeparator: \.isWhitespace).joined(separator: " ")
    }

    /// A match line as plain words (`entities`, `plainLine`), a "…" at either end kept.
    public static func snippet(_ line: String) -> String {
        var body = Substring(line), head = "", tail = ""
        if body.hasPrefix("…") { head = "…"; body = body.dropFirst() }
        if body.hasSuffix("…") { tail = "…"; body = body.dropLast() }
        return head + plainLine(withoutTags(entities(String(body)))) + tail
    }

    /// What you typed, as the preview shows it: the "[Image #4]" stand-ins Claude Code writes for pasted pictures left
    /// out, and how many there were (the bubble says "2 images", as the chat does when it shows no pictures).
    public static func imagesOut(_ text: String) -> (text: String, images: Int) {
        guard let re = try? NSRegularExpression(pattern: #"\[Image #\d+\][ \t]*"#) else { return (text, 0) }
        let ns = text as NSString
        let n = re.numberOfMatches(in: text, range: NSRange(location: 0, length: ns.length))
        guard n > 0 else { return (text, 0) }
        var t = re.stringByReplacingMatches(in: text, range: NSRange(location: 0, length: ns.length), withTemplate: "")
        while t.contains("\n\n\n") { t = t.replacingOccurrences(of: "\n\n\n", with: "\n\n") }
        return (t.trimmingCharacters(in: .whitespacesAndNewlines), n)
    }

    /// A line's text without the tags another program wrapped it in (a relayed message: `<message … ts="1">words`):
    /// whole tags, and the end of one the cut started inside (`ts="1">words`) or the start of one it ended inside.
    /// A `<` or `>` that is not a tag (`a > b`, `x < 3`) stays.
    public static func withoutTags(_ line: String) -> String {
        var t = Substring(line)
        if let gt = t.firstIndex(of: ">") {
            let before = t[..<gt]
            if !before.contains("<"), before.contains("=\"") { t = t[t.index(after: gt)...] }
        }
        var out = ""
        var rest = t
        while let lt = rest.firstIndex(of: "<") {
            let after = rest[rest.index(after: lt)...]
            guard let c = after.first, c.isASCII && c.isLetter || c == "/" || c == "!" else {
                out += rest[...lt]; rest = after; continue
            }
            out += rest[..<lt]
            if let gt = after.firstIndex(of: ">") { rest = after[after.index(after: gt)...] } else { rest = ""; break }
        }
        out += rest
        return out.trimmingCharacters(in: .whitespaces)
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
        // Claude Code writes `entrypoint` "cli" for a person at the terminal, "sdk-…" for `-p` and the Agent SDK.
        let auto = lines.lazy.compactMap { $0["entrypoint"] as? String }.first?.hasPrefix("sdk") ?? false
        let branch = lines.lazy.compactMap { $0["gitBranch"] as? String }.first(where: { !$0.isEmpty && $0 != "HEAD" })
        for l in lines where found == nil && (l["type"] as? String) == "user" && (l["isMeta"] as? Bool) != true {
            if let t = contentText((l["message"] as? [String: Any])?["content"]).lazy.compactMap({ title($0) }).first { found = t; break }
        }
        var s = HistorySession(agent: "claude", sessionID: id, cwd: cwd, title: found, at: at, path: path)
        s.auto = auto; s.branch = branch
        return s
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
        var s = HistorySession(agent: "codex", sessionID: id, cwd: meta["cwd"] as? String, title: found, at: at, path: path)
        // `codex exec` writes `originator` "codex_exec" (or "codex-exec") and `source` "exec"; the TUI "codex-tui" and "cli".
        s.auto = ((meta["originator"] as? String)?.contains("exec") ?? false) || (meta["source"] as? String) == "exec"
        s.branch = ((meta["git"] as? [String: Any])?["branch"] as? String).flatMap { $0.isEmpty || $0 == "HEAD" ? nil : $0 }
        return s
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
    public static func listing(claudeProjects: String, codexSessions: String, folder: String? = nil, agent: String? = nil, limit: Int = defaultLimit) -> (sessions: [HistorySession], more: Bool, total: Int) {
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
        return (out, out.count >= limit && used < files.count, files.count)
    }

    /// The words of a search, lowercased.
    public static func words(_ typed: String) -> [String] { typed.lowercased().split(whereSeparator: \.isWhitespace).map(String.init) }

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
        let t = plainLine(entities(String(l)))
        // The word near the start, so it shows in the row.
        var cut = Substring(t)
        if let r = t.lowercased().range(of: word), t.lowercased().count == t.count {
            let at = t.lowercased().distance(from: t.lowercased().startIndex, to: r.lowerBound)
            if at > matchCharacters / 3 { cut = "…" + t.dropFirst(at - matchCharacters / 3) }
        }
        return cut.count > matchCharacters ? String(cut.prefix(matchCharacters - 1)) + "…" : String(cut)
    }

    /// `bytes` with A–Z made a–z (other bytes kept: `looker` knows the capitals of other alphabets).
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

    /// How each character of a lowercased word may stand in a log, as bytes: as it is, and its capital ("п" and "П").
    static func caseForms(_ word: String) -> [[[UInt8]]] {
        let u = Array(word.unicodeScalars)
        var out: [[[UInt8]]] = []
        var i = 0
        while i < u.count {
            // "İ" in lower case is two scalars.
            if u[i] == "i", i + 1 < u.count, u[i + 1].value == 0x307 {
                out.append([Array("i\u{307}".utf8), Array("\u{130}".utf8)])
                i += 2
                continue
            }
            var forms = [Array(String(u[i]).utf8)]
            if !u[i].isASCII {
                for m in [u[i].properties.uppercaseMapping, u[i].properties.titlecaseMapping] where !forms.contains(Array(m.utf8)) { forms.append(Array(m.utf8)) }
            }
            out.append(forms)
            i += 1
        }
        return out
    }

    /// Finds a lowercased word in bytes `asciiLowered` made, from an offset on, whatever its case was in any alphabet.
    static func looker(_ word: String) -> (UnsafeBufferPointer<UInt8>, Int) -> Range<Int>? {
        let forms = caseForms(word)
        if forms.allSatisfy({ $0.count == 1 }) {
            let n = Array(word.utf8)
            return { hay, from in index(of: n, in: hay, from: from).map { $0..<$0 + n.count } }
        }
        var starts = [Bool](repeating: false, count: 256)
        for f in forms.first ?? [] { if let b = f.first { starts[Int(b)] = true } }
        return { hay, from in
            var i = from
            while i < hay.count {
                if starts[Int(hay[i])] {
                    var end = i
                    let whole = forms.allSatisfy { char in
                        guard let f = char.first(where: { f in end + f.count <= hay.count && f.indices.allSatisfy { hay[end + $0] == f[$0] } }) else { return false }
                        end += f.count
                        return true
                    }
                    if whole { return i..<end }
                }
                i += 1
            }
            return nil
        }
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
        // The lines that have some word, in log order: the start of each.
        var starts = Set<Int>()
        let nl = UInt8(ascii: "\n")
        let ok: Bool = low.withUnsafeBufferPointer { hay in
            var all = true
            for w in left {
                var any = false
                // How a word stands in the log: JSON puts a backslash before a quote or a backslash.
                for n in Set([w, w.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"")]) {
                    let look = looker(n)
                    var from = 0
                    while let at = look(hay, from) {
                        any = true
                        var st = at.lowerBound
                        while st > 0, hay[st - 1] != nl { st -= 1 }
                        starts.insert(st)
                        var end = at.upperBound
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
    /// helper's `history --query`. Logs are read a few at a time, side by side; `progress` gets the hits so far, how
    /// many logs were read and how many there are, after each few. Stops early when `cancelled` says so.
    public static func search(claudeProjects: String, codexSessions: String, folder: String? = nil, agent: String? = nil, typed: String, limit: Int = defaultLimit,
                              cancelled: () -> Bool = { false }, progress: (_ hits: [HistorySession], _ read: Int, _ total: Int) -> Void = { _, _, _ in }) -> [HistorySession] {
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
            out += hits.p.compactMap { $0 }.prefix(limit - out.count)
            progress(out, i, files.count)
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

    /// The folder's own name ("app" for ~/w/app), "~" for the home folder: what tells projects apart. Empty for none.
    public static func projectName(_ path: String?, home: String = NSHomeDirectory()) -> String {
        guard var p = path, !p.isEmpty else { return "" }
        while p.count > 1, p.hasSuffix("/") { p.removeLast() }
        if p == home { return "~" }
        return (p as NSString).lastPathComponent
    }

    /// UserDefaults key of the pinned conversations (JSON of `[HistorySession]`, as they were when pinned).
    public static let pinsKey = "historyPins"
    public static func pins(_ data: Data) -> [HistorySession] { (try? JSONDecoder().decode([HistorySession].self, from: data)) ?? [] }
    public static func pinsData(_ pins: [HistorySession]) -> Data {
        (try? JSONEncoder().encode(pins.map { var s = $0; s.match = nil; return s })) ?? Data()
    }

    /// "42 min", "3 h 5 min", "2 days": how long a conversation went on; nil under a minute.
    public static func length(_ seconds: TimeInterval) -> String? {
        let m = Int(seconds / 60)
        if m < 1 { return nil }
        if m < 60 { return "\(m) min" }
        if m < 24 * 60 { return m % 60 == 0 ? "\(m / 60) h" : "\(m / 60) h \(m % 60) min" }
        let d = Int((Double(m) / (24 * 60)).rounded())
        return d == 1 ? "1 day" : "\(d) days"
    }

    /// Where the words are in `text`: UTF-16 [start, end) ranges, case ignored (for the preview's marks).
    public static func hitRanges(_ text: String, words: [String]) -> [(start: Int, end: Int)] {
        let ns = text as NSString
        var out: [(start: Int, end: Int)] = []
        for w in words where !w.isEmpty {
            var from = 0
            while from < ns.length {
                let r = ns.range(of: w, options: [.caseInsensitive], range: NSRange(location: from, length: ns.length - from))
                if r.location == NSNotFound { break }
                out.append((r.location, r.location + r.length))
                from = r.location + max(1, r.length)
            }
        }
        return out.sorted { $0.start < $1.start }
    }

    /// "~/w/app" for a path under the home folder, and only its end when long.
    public static func shortFolder(_ path: String?, home: String = NSHomeDirectory()) -> String {
        guard var p = path, !p.isEmpty else { return "no folder" }
        if p == home { p = "~" } else if p.hasPrefix(home + "/") { p = "~" + p.dropFirst(home.count) }
        return p.count > 40 ? "…" + p.suffix(39) : p
    }

    /// How many messages before a hit the preview shows, so the hit is read in its place.
    public static let beforeHit = 4
    /// Logs up to this size are read whole for `info`'s counts; a longer one gets none.
    public static let countBytes = 32 * 1024 * 1024

    /// The messages of some log lines, oldest first.
    static func turns(of data: Data, words: [String] = []) -> [HistoryTurn] {
        var parser = ConversationParser()
        for l in data.split(separator: UInt8(ascii: "\n")) { parser.feed(line: String(decoding: l, as: UTF8.self)) }
        var all: [HistoryTurn] = []
        for item in parser.items() {
            switch item.kind {
            case .userText(let t): all.append(HistoryTurn(id: all.count, user: true, text: cut(t, words: words)))
            case .assistantText(let t): all.append(HistoryTurn(id: all.count, user: false, text: cut(t, words: words)))
            default: break
            }
        }
        return all
    }

    static func hasWord(_ text: String, _ words: [String]) -> Bool {
        let l = text.lowercased()
        return words.contains { l.contains($0) }
    }

    /// The file offset of the first line, in the last `searchBytes` of a log, whose message has one of the words.
    static func hitOffset(path: String, words: [String]) -> UInt64? {
        guard let f = FileHandle(forReadingAtPath: path) else { return nil }
        defer { try? f.close() }
        let size = (try? f.seekToEnd()) ?? 0
        let from = size > UInt64(searchBytes) ? size - UInt64(searchBytes) : 0
        try? f.seek(toOffset: from)
        guard let data = try? f.readToEnd() else { return nil }
        let nl = UInt8(ascii: "\n")
        let looks = words.map { looker($0) }
        var start = data.startIndex
        if from > 0, let first = data.firstIndex(of: nl) { start = data.index(after: first) }
        while start < data.endIndex {
            let end = data[start...].firstIndex(of: nl) ?? data.endIndex
            let line = data[start..<end]
            let may = asciiLowered(Data(line)).withUnsafeBufferPointer { hay in looks.contains { $0(hay, 0) != nil } }
            if may, messageTexts(Data(line)).contains(where: { hasWord($0, words) }) {
                return from + UInt64(data.distance(from: data.startIndex, to: start))
            }
            start = end < data.endIndex ? data.index(after: end) : end
        }
        return nil
    }

    /// The bytes of a file from `from` to `to`.
    static func span(_ path: String, from: UInt64, to: UInt64) -> Data? {
        guard to > from, let f = FileHandle(forReadingAtPath: path) else { return nil }
        defer { try? f.close() }
        try? f.seek(toOffset: from)
        return try? f.read(upToCount: Int(to - from))
    }

    /// A log's messages for the preview, oldest first: what the person wrote and what the agent answered. Without
    /// `query`: the last `showItems` (only the end of a long log is read). With it: `showItems` from a few before the
    /// first message that has one of its words (read where it is in the log when the end has none), each such message
    /// marked `hit`. The same as the helper's `history-show`.
    public static func preview(path: String, agent: String, query: String? = nil) -> HistoryPreview {
        guard let f = FileHandle(forReadingAtPath: path) else { return HistoryPreview(turns: [], earlier: false, later: false) }
        let size = (try? f.seekToEnd()) ?? 0
        let from = size > UInt64(tailBytes) ? size - UInt64(tailBytes) : 0
        try? f.seek(toOffset: from)
        var data = (try? f.readToEnd()) ?? Data()
        try? f.close()
        if from > 0, let nl = data.firstIndex(of: UInt8(ascii: "\n")) { data = data[data.index(after: nl)...] }   // a cut line
        let w = query.map { Self.words($0) } ?? []
        var all = turns(of: data, words: w)
        var beforeRead = from > 0, afterLeft = false
        if !w.isEmpty, !all.contains(where: { hasWord($0.text, w) }), let at = hitOffset(path: path, words: w) {
            let lo = at > 256 * 1024 ? at - 256 * 1024 : 0, hi = min(size, at + UInt64(tailBytes))
            if var d = span(path, from: lo, to: hi) {
                if lo > 0, let nl = d.firstIndex(of: UInt8(ascii: "\n")) { d = d[d.index(after: nl)...] }
                if hi < size, let nl = d.lastIndex(of: UInt8(ascii: "\n")) { d = d[..<nl] }
                all = turns(of: Data(d), words: w)
                beforeRead = lo > 0; afterLeft = hi < size
            }
        }
        let n = all.count
        let hit = w.isEmpty ? nil : all.firstIndex { hasWord($0.text, w) }
        let start = hit.map { min(max(0, $0 - beforeHit), max(0, n - showItems)) } ?? max(0, n - showItems)
        let end = min(n, start + showItems)
        var shown = Array(all[start..<end])
        if !w.isEmpty { for i in shown.indices { shown[i].hit = hasWord(shown[i].text, w) } }
        return HistoryPreview(turns: shown, earlier: start > 0 || beforeRead, later: end < n || afterLeft)
    }

    /// The last messages of a log, oldest first (`preview` with no search).
    public static func turns(path: String, agent: String) -> (turns: [HistoryTurn], earlier: Bool) {
        let p = preview(path: path, agent: agent)
        return (p.turns, p.earlier)
    }

    /// The files a Codex patch names ("*** Update File: src/a.rs").
    static func patchFiles(_ text: String, into files: inout Set<String>) {
        for l in text.split(whereSeparator: \.isNewline) {
            let t = l.trimmingCharacters(in: .whitespaces)
            for mark in ["*** Update File: ", "*** Add File: ", "*** Delete File: "] where t.hasPrefix(mark) {
                files.insert(String(t.dropFirst(mark.count)).trimmingCharacters(in: .whitespaces))
            }
        }
    }

    static func when(_ line: [String: Any]) -> Date? {
        guard let t = line["timestamp"] as? String else { return nil }
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = f.date(from: t) { return d }
        f.formatOptions = [.withInternetDateTime]
        return f.date(from: t)
    }

    /// What the screen says about a conversation over its messages. The same as the helper's `info`.
    public static func info(path: String, agent: String) -> HistoryInfo {
        let lines = head(path)
        var out = HistoryInfo()
        out.started = lines.lazy.compactMap { when($0) }.first
        let s = agent == "claude" ? claudeSession(path: path, at: Date()) : codexSession(path: path, at: Date())
        out.branch = s?.branch
        for l in lines where out.first == nil {
            let user = agent == "claude" ? (l["type"] as? String) == "user" && (l["isMeta"] as? Bool) != true
                : ((l["payload"] as? [String: Any])?["type"] as? String) == "message" && ((l["payload"] as? [String: Any])?["role"] as? String) == "user"
            guard user else { continue }
            let c = agent == "claude" ? (l["message"] as? [String: Any])?["content"] : (l["payload"] as? [String: Any])?["content"]
            out.first = contentText(c).lazy.compactMap { title($0) }.first
        }
        let size = ((try? FileManager.default.attributesOfItem(atPath: path))?[.size] as? NSNumber)?.intValue ?? Int.max
        guard size <= countBytes, let data = FileManager.default.contents(atPath: path) else { return out }
        var messages = 0, commands = 0
        var files = Set<String>()
        for raw in data.split(separator: UInt8(ascii: "\n")) {
            guard let v = (try? JSONSerialization.jsonObject(with: Data(raw))) as? [String: Any] else { continue }
            if agent == "claude" {
                let kind = v["type"] as? String
                let content = (v["message"] as? [String: Any])?["content"]
                if (kind == "user" || kind == "assistant"), (v["isMeta"] as? Bool) != true,
                   contentText(content).contains(where: { !withoutNoise($0).trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }) { messages += 1 }
                for part in (content as? [[String: Any]]) ?? [] where (part["type"] as? String) == "tool_use" {
                    let input = part["input"] as? [String: Any]
                    switch part["name"] as? String {
                    case "Edit", "Write", "MultiEdit", "NotebookEdit":
                        if let f = (input?["file_path"] ?? input?["notebook_path"]) as? String { files.insert(f) }
                    case "Bash": commands += 1
                    default: break
                    }
                }
            } else if let p = v["payload"] as? [String: Any] {
                let kind = p["type"] as? String, name = p["name"] as? String
                if kind == "message", ["user", "assistant"].contains(p["role"] as? String ?? ""),
                   contentText(p["content"]).contains(where: { !withoutNoise($0).trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }) { messages += 1 }
                if (kind == "function_call" || kind == "custom_tool_call"), name == "apply_patch" {
                    patchFiles((p["input"] ?? p["arguments"]) as? String ?? "", into: &files)
                } else if (kind == "function_call" && ["shell", "exec_command", "shell_command", "container.exec"].contains(name ?? "")) || kind == "local_shell_call" {
                    let args = p["arguments"] as? String ?? ""
                    // A patch sent through the shell is a change, not a command.
                    if args.contains("apply_patch") { patchFiles(args.replacingOccurrences(of: "\\n", with: "\n"), into: &files) } else { commands += 1 }
                }
            }
        }
        out.messages = messages; out.edited = files.count; out.commands = commands
        return out
    }

    /// Characters shown before a found word when a long message is cut around it.
    static let cutBefore = 200
    /// A message cut to `showCharacters`: from its start, or, when the first of `words` is further in, from a little
    /// before it, so the word stays in what is shown.
    static func cut(_ s: String, words: [String] = []) -> String {
        let n = s.count
        if n <= showCharacters { return s }
        let hit = words.filter { !$0.isEmpty }
            .compactMap { s.range(of: $0, options: .caseInsensitive) }
            .map { s.distance(from: s.startIndex, to: $0.lowerBound) }.min()
        var start = 0
        if let h = hit, h + cutBefore > showCharacters { start = min(max(0, h - cutBefore), n - showCharacters) }
        let a = s.index(s.startIndex, offsetBy: start), b = s.index(a, offsetBy: showCharacters)
        return (start > 0 ? "…" : "") + String(s[a..<b]) + (start + showCharacters < n ? "…" : "")
    }
}
