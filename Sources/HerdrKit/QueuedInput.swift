import Foundation

/// Messages the owner typed while the agent works that the agent has not taken yet: Claude Code's, Codex's and Grok
/// Build's own queues, shown faded at the end of the conversation. Flockbook keeps no queue of its own.
///
/// Claude Code: its session log records the queue (`queue-operation` lines), the screen confirms it is still open
/// ("ctrl+enter to send now" under the queued rows) and fills in text the log left out (an enqueue during compaction
/// has no content). Codex and Grok Build log nothing until a message goes in: only their screens show it.
public struct QueuedInput: Codable, Hashable, Sendable {
    /// "claude", "codex" or "grok".
    public var agent: String
    /// Oldest first. Nil: the agent queued a message whose text neither the log nor the screen shows.
    public var items: [String?]
    /// The queue can be pulled back now: the agent's input box is empty and the queue is on screen.
    public var pullable: Bool
    public init(agent: String, items: [String?], pullable: Bool) { self.agent = agent; self.items = items; self.pullable = pullable }

    /// Claude Code pulls back every queued message as one text (one per line); Codex only the newest.
    public var pullsAll: Bool { agent == "claude" }

    /// The queue of a pane, or nil when none is open. `log`: the queue rebuilt from a Claude log (`ClaudeQueueLog`).
    public static func read(agent: Agent?, screen: String?, log: ClaudeQueueLog) -> QueuedInput? {
        guard let agent, agent.status == .working, let screen else { return nil }
        switch agent.kind {
        case "claude": return claude(screen: screen, log: log)
        case "codex": return codex(screen: screen)
        case "grok": return grokScreen(screen).map { QueuedInput(agent: "grok", items: $0, pullable: false) }
        default: return nil
        }
    }

    // MARK: Claude Code

    static let claudeHint = "ctrl+enter to send now"
    static let claudePlaceholder = "Press up to edit queued messages"

    /// The queue as Claude Code shows it: the "❯" rows right above the "ctrl+enter to send now" line, oldest first
    /// (rows that continue one keep their indentation past the two-column margin), and whether its input box holds
    /// only the placeholder. Claude Code 2.1 draws an empty row between two messages, and a blank line of a message as
    /// an empty row too; the rows above the queue (a tool's rows, the sent prompt) have the same shape. So a message
    /// read here across an empty row, its own or the one under it, may not be one message, or no queued one at all
    /// (`gapped`): `claude(screen:log:)` keeps it only when the log has its text with the same blank lines.
    public static func claudeScreen(_ screen: String) -> (items: [String], inputEmpty: Bool)? {
        claudeRows(screen).map { (items: $0.rows.map(\.text), inputEmpty: $0.inputEmpty) }
    }

    struct Row: Equatable { var text: String; var gapped: Bool }

    static func claudeRows(_ screen: String) -> (rows: [Row], inputEmpty: Bool)? {
        let lines = screen.components(separatedBy: "\n")
        // Since 2.1.358 it is a result row: "  ⎿  Queued · ctrl+enter to send now".
        func result(_ l: String) -> Bool { l.trimmingCharacters(in: .whitespaces).hasPrefix("⎿") }
        guard let hint = lines.lastIndex(where: {
            let t = $0.trimmingCharacters(in: .whitespaces)
            return t == claudeHint || (result($0) && t.hasSuffix("Queued · " + claudeHint))
        }) else { return nil }
        var groups: [Row] = [], cont: [String] = []
        var i = hint - 1
        while i >= 0 {
            let l = lines[i], blank = l.trimmingCharacters(in: .whitespaces).isEmpty
            if l.hasPrefix("❯ ") {
                var rows = [trailing(String(l.dropFirst(2)))] + cont.reversed()
                let gapped = rows.contains("")
                if !groups.isEmpty, rows.count > 1, rows.last == "" { rows.removeLast() }   // the empty row above the next message
                groups.insert(Row(text: rows.joined(separator: "\n"), gapped: gapped), at: 0)
                cont = []
            } else if result(l) {   // under a message Claude took already
                break
            } else if blank, !groups.isEmpty || !cont.isEmpty {   // the newest message sits right on the hint
                cont.append("")
            } else if l.hasPrefix("  "), !blank {
                cont.append(trailing(String(l.dropFirst(2))))
            } else { break }
            i -= 1
        }
        guard !groups.isEmpty else { return nil }
        let input = QueuePull.claudeBox(lines)
        return (groups, input == [claudePlaceholder])
    }

    /// The log and the screen, lined up by their text from the newest back (never by count alone). The screen may
    /// also show a sent prompt above the queue, and it may draw only the newest rows (right after an enqueue, or a
    /// short pane): log entries older than the rows it shows stay. Nothing proves such an entry stale, so the queue
    /// rather shows one too many (a pull then finds the box does not hold it and clears nothing). A log that does not
    /// line up with the screen (not caught up, or other text): the screen's rows, only those newer than the newest row
    /// with an empty line (that row and the ones above it may be rows above the queue).
    static func claude(screen: String, log: ClaudeQueueLog) -> QueuedInput? {
        guard let shown = claudeRows(screen) else { return nil }
        // The log wraps a paste in `<pasted_content>`; the screen shows it as typed.
        let rows = shown.rows, entries = log.items.map { e in e.map { $0.contains("<pasted_content") ? ConversationParser.unwrapPasted($0) : $0 } }
        var m = 0
        while m < entries.count, m < rows.count {
            let e = entries[entries.count - 1 - m], r = rows[rows.count - 1 - m]
            // A log entry without text matches any row but cannot vouch for one read across an empty row.
            guard r.gapped ? e.map { sameLines($0, r.text) } ?? false : same(e, r.text) else { break }
            m += 1
        }
        guard m > 0 else {
            let newer = rows.suffix(from: (rows.lastIndex(where: \.gapped) ?? -1) + 1).map(\.text)
            return newer.isEmpty ? nil : QueuedInput(agent: "claude", items: newer, pullable: shown.inputEmpty)
        }
        let matched: [String?] = (0..<m).reversed().map { (k: Int) -> String? in entries[entries.count - 1 - k] ?? rows[rows.count - 1 - k].text }
        return QueuedInput(agent: "claude", items: Array(entries.dropLast(m)) + matched, pullable: shown.inputEmpty)
    }

    /// A log entry and a screen row are the same message: the same characters apart from spaces and line breaks (the
    /// screen wraps); a row cut with "…" matches the start. A log entry without text matches any row.
    static func same(_ entry: String?, _ row: String) -> Bool {
        guard let entry else { return true }
        let e = QueuePull.compact(entry), r = QueuePull.compact(row)
        return e == r || (r.hasSuffix("…") && e.hasPrefix(String(r.dropLast())))
    }

    /// `same`, and the same blank lines in the same places: each run of lines between two blank lines is compared
    /// apart from spaces and line breaks (the screen wraps), the blank lines one for one.
    static func sameLines(_ entry: String, _ row: String) -> Bool {
        func runs(_ s: String) -> [String] {
            var out: [String] = [], inRun = false
            for l in s.components(separatedBy: "\n") {
                let c = QueuePull.compact(l)
                if c.isEmpty { out.append(""); inRun = false }
                else if inRun { out[out.count - 1] += c }
                else { out.append(c); inRun = true }
            }
            return out
        }
        let e = runs(entry), r = runs(row)
        if e == r { return true }
        guard let cut = r.last, cut.hasSuffix("…"), e.count >= r.count, Array(e.prefix(r.count - 1)) == Array(r.dropLast()) else { return false }
        return e[r.count - 1].hasPrefix(String(cut.dropLast()))
    }

    /// Without trailing spaces (the screen pads rows); leading ones are the text's own indentation.
    static func trailing(_ s: String) -> String {
        var s = s.replacingOccurrences(of: "\u{a0}", with: " ")
        while s.last?.isWhitespace == true { s.removeLast() }
        return s
    }

    // MARK: Codex

    static let codexHeader = "• Queued follow-up inputs"
    static let codexHint = "⇧← edit last queued message"
    static let codexPlaceholder = "Ask Codex to do anything"

    /// The queue as Codex shows it ("↳" rows under "• Queued follow-up inputs"; rows that continue one keep their
    /// indentation past the four-column margin), and whether its input box holds only the placeholder.
    public static func codexScreen(_ screen: String) -> (items: [String], inputEmpty: Bool)? {
        let lines = screen.components(separatedBy: "\n")
        guard let head = lines.lastIndex(where: { $0.trimmingCharacters(in: .whitespaces) == codexHeader }) else { return nil }
        var items: [String] = []
        var margin = 4   // where a row's text starts: after "  ↳ "
        var i = head + 1
        while i < lines.count {
            let l = lines[i], t = l.trimmingCharacters(in: .whitespaces)
            if t == codexHint { break }
            if t.hasPrefix("↳ ") {
                margin = l.count - t.count + 2
                items.append(trailing(String(t.dropFirst(2))))
            } else if !t.isEmpty, l.hasPrefix(String(repeating: " ", count: margin)), !items.isEmpty {
                items[items.count - 1] += "\n" + trailing(String(l.dropFirst(margin)))
            } else { break }
            i += 1
        }
        guard !items.isEmpty else { return nil }
        return (items, QueuePull.codexBox(lines) == [codexPlaceholder])
    }

    static func codex(screen: String) -> QueuedInput? {
        codexScreen(screen).map { QueuedInput(agent: "codex", items: $0.items, pullable: $0.inputEmpty) }
    }

    // MARK: Grok Build

    static let grokFooter = "Ctrl+;:queue"

    /// The queue as Grok Build 1.0.67 shows it (live): rows "    #N text" above its input box, numbered from 1, one
    /// row each (a long message cut with "…"), while its footer, the last line, offers "Ctrl+;:queue". The last such
    /// run counts: numbered lines in the answer above it are not the queue.
    public static func grokScreen(_ screen: String) -> [String]? {
        let lines = screen.components(separatedBy: "\n")
        guard let footer = lines.last(where: { !$0.trimmingCharacters(in: .whitespaces).isEmpty }), footer.contains(grokFooter),
              let box = lines.lastIndex(where: { $0.trimmingCharacters(in: .whitespaces).hasPrefix("╭") }) else { return nil }
        func row(_ l: String) -> (Int, String)? {
            guard let m = l.wholeMatch(of: /\ {4}#(\d+) (.*)/), let n = Int(m.1) else { return nil }
            return (n, trailing(String(m.2)))
        }
        guard let last = lines[..<box].lastIndex(where: { row($0) != nil }) else { return nil }
        var first = last
        while first > 0, row(lines[first - 1]) != nil { first -= 1 }
        let rows = lines[first...last].compactMap(row)
        guard rows.enumerated().allSatisfy({ $0.offset + 1 == $0.element.0 }) else { return nil }
        return rows.map(\.1)
    }

    /// The agents whose queue Flockbook reads (only Claude Code's can be pulled back: `QueuePull`).
    public static func reads(kind: String) -> Bool { kind == "claude" || kind == "codex" || kind == "grok" }

    /// Where to change a queue Flockbook cannot pull back: in the agent's own terminal. Nil: Claude Code (pulled back).
    public static func editHint(agent: String) -> String? {
        switch agent {
        case "codex": "To change it, press Shift+Left in Codex's terminal."
        case "grok": "To change it, press Ctrl+; in Grok's terminal."
        default: nil
        }
    }
}

/// Claude Code's queue from its session log: `enqueue` adds (its `content`, or none during compaction), `remove`
/// takes the message the agent read mid-turn, `dequeue` the oldest at a turn's end, `popAll` the ones the owner pulled
/// back with Up.
public struct ClaudeQueueLog: Sendable, Hashable, ExpressibleByArrayLiteral {
    public private(set) var items: [String?] = []
    public init() {}
    public init(arrayLiteral items: String?...) { self.items = items }
    public init(_ items: [String?]) { self.items = items }

    public mutating func feed(_ o: [String: Any]) {
        guard o["type"] as? String == "queue-operation" else { return }
        // As written: a pull compares it with the agent's input box character for character.
        let content = o["content"] as? String
        switch o["operation"] as? String {
        case "enqueue":
            items.append(content)
        case "dequeue": if !items.isEmpty { items.removeFirst() }
        case "remove", "popAll":
            if let i = items.firstIndex(where: { $0 == content }) ?? items.firstIndex(where: { $0 == nil }) { items.remove(at: i) }
            else if content == nil, !items.isEmpty { items.removeFirst() }
        default: break
        }
    }
}

/// Pulls the agent's queue back into Flockbook's composer: Up (Claude Code: every queued message, one per line) or
/// Shift-Left (Codex: the newest), then Ctrl-U until the agent's input box is empty. Never Escape: in both agents it
/// interrupts the running turn, even with text in the input box.
public enum QueuePull {
    public enum Outcome: Equatable, Sendable {
        /// The text left the agent's queue: put it in the composer.
        case pulled(String)
        /// The text left the queue but the turn stopped (an interrupt notice, or the agent is no longer working or done).
        case interrupted(String)
        /// Nothing was sent.
        case refused(String)
        /// Keys went out but the screen did not change as expected; no more keys were sent.
        case failed(String)
        /// The text came back and goes to the composer, but the pull stopped before the agent's input box was empty
        /// (the reason): some of it may still be there.
        case partial(String, String)

        /// Why a partial pull stopped; nil for the others.
        public var partialReason: String? { if case .partial(_, let why) = self { why } else { nil } }
        public var isInterrupted: Bool { if case .interrupted = self { true } else { false } }
        /// The text for the composer, if any came back.
        public var text: String? {
            switch self {
            case .pulled(let t), .interrupted(let t), .partial(let t, _): t
            case .refused, .failed: nil
            }
        }
    }

    /// The only keys this feature ever sends.
    public static let allowedKeys: Set<String> = ["Up", "shift+left", "ctrl+u"]

    public static func pullKey(agent: String) -> String? {
        switch agent {
        case "claude": "Up"
        case "codex": "shift+left"
        default: nil
        }
    }

    /// Refuses a key list with anything outside `allowedKeys` (so never Escape, Enter or raw bytes).
    public static func safe(_ keys: [String]) -> Bool { !keys.isEmpty && keys.allSatisfy(allowedKeys.contains) }

    /// "Interrupted" notices on screen (Claude Code: "Interrupted · What should Claude do instead?"; Codex: "Conversation
    /// interrupted"). A rise between two reads means the turn stopped. "esc to interrupt" does not count.
    public static func interrupts(_ screen: String) -> Int {
        screen.lowercased().components(separatedBy: "interrupted").count - 1
    }

    /// The pane as the pull needs it. `keys` returns false when the keys did not go out (or input is off now).
    public protocol IO {
        func agent() async -> Agent?
        func screen() async -> String?
        /// Sends `keys` only if `expect` (the same kind and session) is still the pane's agent right before them.
        func keys(_ keys: [String], expect: Agent) async -> Bool
        func settle() async
        /// The pane's width in columns (where the agent wraps its input box). Nil: not known.
        func width() async -> Int?
    }

    /// Up or Shift-Left, then Ctrl-U one at a time. Before the first Ctrl-U the text Up brought back goes to `keep`
    /// (saved until a composer has it; false: no Ctrl-U at all). Before each Ctrl-U the pull reads the pane again: the
    /// same agent, and an input box that still holds what came back less the rows Ctrl-U took; anything else stops it,
    /// with no more keys. Every key list goes out only after a fresh read finds the same agent. Only text the box holds
    /// exactly as the log has it goes on (to `keep` and the composer); anything else goes nowhere.
    public static func run(expect: Agent, log: ClaudeQueueLog, io: some IO, keep: @escaping @MainActor @Sendable (String) -> Bool = { _ in true }) async -> Outcome {
        if expect.kind == "grok" {
            return .refused("Grok Build shows its queue only on screen, one row each, where Flockbook cannot read the text exactly. Change it in Grok's terminal (Ctrl+;). Nothing was sent.")
        }
        guard let key = pullKey(agent: expect.kind) else { return .refused("This agent has no queue Flockbook can pull back.") }
        // Only Claude Code's log gives queued text exactly. Codex shows its queue on screen only, where trailing blank
        // lines and spaces are gone and a line break looks like wrapping: no text Flockbook could take is sure to be it.
        guard expect.kind == "claude" else {
            return .refused("Codex shows its queue only on screen, where Flockbook cannot read the text exactly. Edit it in Codex's terminal (Shift+Left takes back the newest). Nothing was sent.")
        }
        guard bound(expect) else {
            return .refused("Flockbook cannot tell which agent session runs in this pane, so it does not pull back. Nothing was sent.")
        }
        guard let now = await io.agent(), same(now, expect) else {
            return .refused("Another agent is in this pane now. Nothing was sent.")
        }
        guard now.status == .working else { return .refused("The agent is not working, so nothing is queued. Nothing was sent.") }
        guard let before = await io.screen(), let q = QueuedInput.read(agent: now, screen: before, log: log) else {
            return .refused("No queued message on screen. Nothing was sent.")
        }
        guard q.pullable else { return .refused("The agent's input box is not empty. Nothing was sent.") }
        let pulled = q.pullsAll ? q.items : Array(q.items.suffix(1))
        guard pulled.allSatisfy({ $0 != nil }) else { return .refused("The queued text cannot be read yet. Nothing was sent.") }
        let expected = pulled.compactMap { $0 }.joined(separator: "\n")
        // Not exactly in the log (not caught up, or text the log left out): the screen's rows are no proof of the
        // text (trailing spaces and blank lines are gone, a line break looks like wrapping). The terminal keeps it.
        let fromLog = log.items.allSatisfy { $0 != nil } && same(log.items.compactMap { $0 }.joined(separator: "\n"), expected)
        guard fromLog else {
            return .refused("Flockbook cannot read this queued text exactly yet. Edit it in the agent's terminal, or try again in a moment. Nothing was sent.")
        }
        // The box must show the text character for character: no wrapped row, no trailing space or blank line (the
        // screen drops them), every row on screen. Else no key: the queue keeps it.
        guard shows(expected, screen: before) else {
            return .refused("This queued text is too long or has spaces or blank lines that the agent's input box does not show, so Flockbook cannot check it exactly. Edit it in the agent's terminal. Nothing was sent.")
        }

        switch await send([key], io, expect) {
        case .sent: break
        case .off: return .refused("Input is off. Nothing was sent.")
        case .otherAgent: return .refused("Another agent is in this pane now. Nothing was sent.")
        }
        await io.settle()
        let check = "Check the agent's terminal before you send it."
        let edit = "It may be in the agent's input box now: edit it in the terminal."
        guard let shown = await io.screen() else {
            // Up went out and nothing shows the box holds exactly the text: it goes nowhere, the box is left alone.
            return .failed("Flockbook could not read the agent's input box after the pull, so it did not take the text or clear it. \(edit)")
        }
        // What came back is what the input box holds now. It may hold more than the screen showed (seen live): then
        // all of it goes to the composer, so Ctrl-U never clears text the owner did not get back.
        let back = box(shown, agent: expect.kind)
        guard !back.isEmpty, back != [placeholder(expect.kind)] else {
            return .failed("The queued text did not come back to the input box. It is still queued; nothing was cleared.")
        }
        // Before any way out that gives text on: the box must hold the log's text character for character. Anything
        // else is not the owner's text for sure, so it goes nowhere: not kept, not in a composer, not cleared.
        guard exact(rawBox(shown), expected) else {
            return .failed("The agent's input box did not hold exactly the queued text, so Flockbook did not take it or clear it. \(edit)")
        }
        let taken = expected
        guard await keep(taken) else {
            return .partial(taken, "Flockbook could not save the text, so it did not clear the agent's input box. \(check)")
        }

        // One Ctrl-U at a time, each after a read that finds the same agent and the box exactly as the keys so far left
        // it: Ctrl-U empties the last row, and on an emptied row takes its line break. No row is ever dropped from a
        // read: a blank row or text the owner added stops it. A read that still shows the box before the last key
        // (the screen not redrawn yet) waits for the next read.
        let raw = rawBox(shown)
        var cur = raw, sent = false, done = false, after = shown
        let most = 4 * raw.count + 4
        for _ in 0...most {
            guard let a = await io.agent(), same(a, expect) else {
                return .partial(taken, "Another agent is in this pane now, so Flockbook stopped clearing its input box. \(check)")
            }
            guard let s = await io.screen() else {
                return .partial(taken, "Flockbook could not read the agent's input box, so it stopped clearing it. \(check)")
            }
            after = s
            let rows = rawBox(s)
            if sent {
                let next = cleared(cur)
                // The placeholder is an empty box only when no text row is left that reads like it.
                let empty = rows.isEmpty || rows == [""] || (!sameRows(cur, [placeholder(expect.kind)]) && rows == [placeholder(expect.kind)])
                if next.isEmpty, empty { done = true; break }
                if !next.isEmpty, sameRows(rows, next) { cur = next; sent = false }
                else if sameRows(rows, cur) { await io.settle(); continue }
                else { return .partial(taken, "The agent's input box changed while Flockbook cleared it, so it stopped. \(check)") }
            } else if !sameRows(rows, cur) {
                return .partial(taken, "The agent's input box changed while Flockbook cleared it, so it stopped. \(check)")
            }
            switch await send(["ctrl+u"], io, expect) {
            case .sent: sent = true
            case .off: return .partial(taken, "Input went off while Flockbook cleared the agent's input box. \(check)")
            case .otherAgent: return .partial(taken, "Another agent is in this pane now, so Flockbook stopped clearing its input box. \(check)")
            }
            await io.settle()
        }
        guard done else { return .partial(taken, "The text is still in the agent's input box. \(check)") }
        let status = await io.agent()?.status
        if interrupts(after) > interrupts(before) || !(status == .working || status == .idle || status == .done) {
            return .interrupted(taken)
        }
        return .pulled(taken)
    }

    /// The agent the pull checked: the same kind and session, both known.
    private static func same(_ a: Agent, _ b: Agent) -> Bool { bound(a) && a.kind == b.kind && a.sessionId == b.sessionId }
    /// The agent has a session id: without one another agent of its kind in the pane looks the same.
    private static func bound(_ a: Agent) -> Bool { !(a.sessionId ?? "").isEmpty }

    /// The text without spaces and line breaks: the screen wraps rows (CJK anywhere, words at spaces).
    static func compact(_ s: String) -> String { String(s.unicodeScalars.filter { !CharacterSet.whitespacesAndNewlines.contains($0) }.map(Character.init)) }

    enum Sent { case sent, off, otherAgent }

    /// Each key list goes out only after a fresh read finds the agent the pull checked still in the pane (the IO checks
    /// it again right before the keys).
    private static func send(_ keys: [String], _ io: some IO, _ expect: Agent) async -> Sent {
        guard safe(keys) else { return .off }
        guard let a = await io.agent(), same(a, expect) else { return .otherAgent }
        return await io.keys(keys, expect: expect) ? .sent : .off
    }

    /// The box rows are the text, character for character: one row per line, nothing joined, trimmed or guessed.
    static func exact(_ rows: [String], _ text: String) -> Bool { same(rows.joined(separator: "\n"), text) }

    /// The box after one Ctrl-U: the last row emptied, or an empty last row gone; [] when the box is empty (one empty
    /// row is an empty box).
    static func cleared(_ rows: [String]) -> [String] {
        guard rows.count > 1 else { return [] }
        let next = rows.last == "" ? Array(rows.dropLast()) : Array(rows.dropLast()) + [""]
        return next == [""] ? [] : next
    }

    static func sameRows(_ a: [String], _ b: [String]) -> Bool { a.count == b.count && zip(a, b).allSatisfy { same($0, $1) } }

    /// The same Unicode scalars (Swift's `==` takes canonically equal text as equal: U+F900 and U+8C48).
    static func same(_ a: String, _ b: String) -> Bool { a.unicodeScalars.elementsEqual(b.unicodeScalars) }

    /// The most rows `visibleText` gives.
    static let visibleRows = 60

    /// The input box can show `text` character for character on `screen` (Claude Code, before the pull): only
    /// characters of a known width, every line on one row (narrower than the box), no line that ends in a space or
    /// looks like the box's rule, no blank line at the end, and all the lines on screen with the box's rules and
    /// what is under it.
    static func shows(_ text: String, screen: String) -> Bool {
        guard !text.isEmpty, let width = textWidth(screen, agent: "claude", paneWidth: nil) else { return false }
        let shown = screen.components(separatedBy: "\n")
        guard let rule = claudeRules(shown).last?.line else { return false }
        // Under the box: the bottom rule and the lines below it; over it: the top rule and one more line.
        let room = min(shown.count, visibleRows) - (shown.count - rule) - 2
        let lines = text.components(separatedBy: "\n")
        guard lines.count <= room, lines.last?.isEmpty == false else { return false }
        return lines.allSatisfy { l in
            guard let cols = knownColumns(l) else { return false }
            return cols < width && l.last != " " && !(!l.isEmpty && l.unicodeScalars.allSatisfy { (0x2500...0x257F).contains($0.value) })
        }
    }

    /// The columns of `s` when every character's width is sure: printable ASCII (1), CJK and fullwidth (2), one
    /// scalar each, no combining mark. Nil for anything else (emoji, combining marks, joiners, tabs, no-break spaces).
    static func knownColumns(_ s: String) -> Int? {
        var n = 0
        for c in s {
            guard c.unicodeScalars.count == 1, let u = c.unicodeScalars.first else { return nil }
            // A combining mark (U+3099, U+302A…) has no width of its own: the screen puts it on the column before.
            switch u.properties.generalCategory {
            case .nonspacingMark, .spacingMark, .enclosingMark: return nil
            default: break
            }
            let v = u.value
            switch v {
            case 0x20...0x7E: n += 1
            case 0x3000...0x303E, 0x3041...0x30FF, 0x3400...0x4DBF, 0x4E00...0x9FFF, 0xAC00...0xD7A3, 0xF900...0xFAFF,
                 0xFF01...0xFF60, 0xFFE0...0xFFE6: n += 2
            default: return nil
            }
        }
        return n
    }

    /// The columns a row of text may fill: Claude Code wraps at its rule's width less 4, Codex at the pane's less 3
    /// (both seen live: Claude Code 2.1, Codex 0.163).
    static func textWidth(_ screen: String, agent: String, paneWidth: Int?) -> Int? {
        if agent == "claude" {
            return claudeRules(screen.components(separatedBy: "\n")).last.map { $0.width - 4 }
        }
        return paneWidth.map { $0 - 3 }
    }

    static func isRule(_ line: String) -> Bool {
        let t = line.trimmingCharacters(in: .whitespaces)
        return t.count >= 10 && t.allSatisfy { $0 == "─" }
    }

    /// The rules of Claude Code's box: line, width, and whether its companion stands beside it. In a wide terminal
    /// (seen live at 120 and 200 columns, 2.1.358) the rules end before the right edge and the companion is drawn there,
    /// on up to three rows of the box. Such a rule counts only when another one is as wide (a heading can start the same
    /// way). Rust: `claude_rules`.
    static func claudeRules(_ lines: [String]) -> [(line: Int, width: Int, beside: Bool)] {
        var all: [(line: Int, width: Int, beside: Bool)] = []
        for (i, l) in lines.enumerated() {
            if isRule(l) { all.append((i, l.trimmingCharacters(in: .whitespaces).count, false)); continue }
            let run = l.prefix { $0 == "─" }
            if run.count >= 10, run.endIndex < l.endIndex, l[run.endIndex] == " " { all.append((i, run.count, true)) }
        }
        return all.filter { r in !r.beside || all.contains { $0.line != r.line && $0.width == r.width } }
    }

    /// Claude Code's box on the screen, without the companion beside it: the rows between its rules, over it and under
    /// it. Rust: `claude_frame`.
    static func claudeFrame(_ lines: [String]) -> (inside: [String], over: [String], under: [String])? {
        let rules = claudeRules(lines)
        guard rules.count >= 2 else { return nil }
        let (top, bottom) = (rules[rules.count - 2], rules[rules.count - 1])
        func part(_ r: Range<Int>) -> [String] {
            top.beside || bottom.beside ? lines[r].map { cut($0, bottom.width) } : Array(lines[r])
        }
        return (part((top.line + 1)..<bottom.line), part(0..<top.line), part((bottom.line + 1)..<lines.count))
    }

    /// The first `width` columns of a row, without the spaces at the end.
    private static func cut(_ line: String, _ width: Int) -> String {
        var out = String.UnicodeScalarView(), at = 0
        for c in line.unicodeScalars {
            at += QuestionAdapter.displayWidth(String(c))
            if at > width { break }
            out.append(c)
        }
        while out.last == " " { out.removeLast() }
        return String(out)
    }

    /// Codex 0.180.0 draws moving dots (braille) over its empty box, and on the rows beside it, for the first seconds of
    /// a session: each stands in place of a space. Rust: `without_dots`.
    static func withoutDots(_ screen: String) -> String {
        var out = String.UnicodeScalarView()
        for c in screen.unicodeScalars { out.append((0x2800...0x28FF).contains(c.value) ? " " : c) }
        return String(out)
    }

    /// The input box's placeholder when the queue is open.
    static func placeholder(_ agent: String) -> String {
        agent == "claude" ? QueuedInput.claudePlaceholder : QueuedInput.codexPlaceholder
    }

    /// The agent's input box rows, without the box's margin (the prompt mark, then two columns) and trailing
    /// spaces; a row's own indentation stays. Blank rows at the end are dropped.
    static func box(_ screen: String, agent: String) -> [String] {
        let lines = screen.components(separatedBy: "\n")
        return agent == "claude" ? claudeBox(lines) : codexBox(lines)
    }

    /// Claude Code's input box rows as the screen has them: only the box's two-column margin is taken off (the prompt
    /// mark and its space on the first row, two columns on the others), nothing trimmed or replaced.
    static func rawBox(_ screen: String) -> [String] {
        guard let frame = claudeFrame(screen.components(separatedBy: "\n")) else { return [] }
        let margin: Set<Character> = [" ", "\u{a0}"]
        return frame.inside.enumerated().map { i, l in
            if i == 0 { return l.first == "❯" ? String(l.dropFirst(2)) : l }
            return l.prefix(2).count == 2 && l.prefix(2).allSatisfy(margin.contains) ? String(l.dropFirst(2)) : l
        }
    }

    /// Claude Code: the rows between the last two rule lines; the first starts with "❯ ".
    static func claudeBox(_ lines: [String]) -> [String] {
        claudeFrame(lines).map { rows($0.inside, mark: "❯") } ?? []
    }

    /// Codex: the last row that starts with "› ", and the rows under it down to the footer (the line with the model's
    /// "% left" or "? for shortcuts"). A newer footer has a status line with no "% left" (model · folder · thread
    /// title, after a blank line): that line is the footer's. Rust: `codex_box` in queue.rs.
    static func codexBox(_ lines: [String]) -> [String] {
        guard let i = lines.lastIndex(where: { $0.hasPrefix("› ") }) else { return [] }
        guard let end = lines[(i + 1)...].firstIndex(where: { $0.contains("% left") || $0.contains("? for shortcuts") }) else { return [] }
        var box = lines[i..<end]
        if box.count > 2, let status = box.last, status.hasPrefix("  "), status.contains(" · "),
           SlashCommands.trim(box[box.endIndex - 2]).isEmpty {
            box = box.dropLast(2)
        }
        return rows(Array(box), mark: "›")
    }

    static func rows(_ lines: [String], mark: Character) -> [String] {
        var out = lines.enumerated().map { i, l -> String in
            let l = l.replacingOccurrences(of: "\u{a0}", with: " ")
            if i == 0, l.first == mark { return QueuedInput.trailing(String(l.dropFirst(2))) }
            return QueuedInput.trailing(l.hasPrefix("  ") ? String(l.dropFirst(2)) : l)
        }
        while out.last?.isEmpty == true { out.removeLast() }
        return out
    }
}

/// Whether the agent's input box holds text, from its screen. A send types after what the box holds, so the message
/// would go out joined to it: the send path checks this first and does not send into a box with text.
/// Rust: `box_has_text` in `xplat/flockbook-modfeed/src/queue.rs` (the same rules and tests).
public enum AgentBox {
    /// The note for a send that found text in the agent's box.
    public static let notEmpty = "The agent's box has text in it. Clear it in the terminal first. Nothing was sent."

    /// True: text. False: empty, or only its placeholder. Nil: the box is not found, or the agent is not one read
    /// here (then a send goes as before: no block on doubt).
    ///
    /// Claude Code with prompt suggestions on (its default) shows a suggested prompt dim in the empty box, and the
    /// screen's text has no dim: a suggestion counts as text here, and the terminal's paint tells the two apart
    /// (`suggestionInPaint`).
    public static func hasText(kind: String, screen: String) -> Bool? {
        let lines = (kind == "codex" ? QueuePull.withoutDots(screen) : screen).components(separatedBy: "\n")
        func blank(_ s: String) -> Bool { s.trimmingCharacters(in: .whitespaces).isEmpty }
        var rows: [String]
        switch kind {
        // "❯ " and its rows between the last two rules; its placeholder: "Try \"…\"", or the queue's.
        case "claude":
            guard let r = ruled(lines, mark: "❯") else { return nil }
            let hint = r.count == 1 && ((r[0].hasPrefix("Try \"") && r[0].hasSuffix("\"")) || r[0] == QueuedInput.claudePlaceholder)
            rows = hint ? [] : r
        case "codex":
            guard lines.contains(where: { $0.hasPrefix("› ") || $0.trimmingCharacters(in: .whitespaces) == "›" }) else { return nil }
            rows = QueuePull.codexBox(lines)
            if rows == [QueuedInput.codexPlaceholder] { rows = [] }
        // No placeholder: the rows between the last two rules.
        case "pi":
            guard let r = ruled(lines, mark: nil) else { return nil }
            rows = r
        // "> " between the last two rules; a mode's note stands there when it is empty ("Auto mode: … (shift+tab to
        // cycle)").
        case "agy":
            guard let r = ruled(lines, mark: ">") else { return nil }
            rows = r.count == 1 && r[0].hasSuffix("(shift+tab to cycle)") ? [] : r
        // "│ ❯ …" rows between the last "╭" and "╰".
        case "grok":
            func t(_ s: String) -> String { s.trimmingCharacters(in: .whitespaces) }
            guard let top = lines.lastIndex(where: { t($0).hasPrefix("╭") }),
                  let bottom = lines[(top + 1)...].firstIndex(where: { t($0).hasPrefix("╰") }) else { return nil }
            var inner = lines[(top + 1)..<bottom].map { l -> String in
                var s = Substring(t(l))
                while s.first == "│" { s.removeFirst() }
                while s.last == "│" { s.removeLast() }
                return String(s)
            }
            guard let first = inner.first.map({ $0.drop(while: \.isWhitespace) }), first.hasPrefix("❯") else { return nil }
            inner[0] = String(first.drop { $0 == "❯" })
            rows = inner
        default: return nil
        }
        return rows.contains { !blank($0) }
    }

    /// The note for a send while Codex shows a menu.
    public static let menuOpen = "Codex shows a menu in the terminal. Answer it there first. Nothing was sent."

    /// Codex shows a menu in place of its box (near the usage limit: "Switch to …?", "enter select · esc back"): a message
    /// and its Enter would pick from it. The marked row is a numbered option, another option stands near it, and "esc" is
    /// named below. Rust: `codex_menu`.
    public static func codexMenu(_ screen: String) -> Bool {
        let lines = QueuePull.withoutDots(screen).components(separatedBy: "\n")
        func option(_ s: Substring) -> Bool {
            let t = s.drop { $0 == " " }
            let n = t.prefix { $0.isASCII && $0.isNumber }
            return !n.isEmpty && t.dropFirst(n.count).hasPrefix(". ") && t.count > n.count + 2
        }
        func near(_ l: String) -> Bool { l.hasPrefix("  ") && option(l[...]) }
        guard let i = lines.lastIndex(where: { $0.hasPrefix("› ") }), option(lines[i].dropFirst(2)) else { return false }
        let under = lines[(i + 1)...]
        return (lines[max(0, i - 6)..<i].contains(where: near) || under.prefix(6).contains(where: near))
            && under.contains { l in l.split { !$0.isLetter && !$0.isNumber }.contains("esc") }
    }

    /// Claude Code's box is in shell mode ("! " in place of "❯ "): a message typed there would run as a command. Rust:
    /// `claude_shell`.
    public static func claudeShell(_ screen: String) -> Bool { ruled(screen.components(separatedBy: "\n"), mark: "!") != nil }

    /// The rows between the last two rule lines, the first starting with `mark` (taken off with its space); another
    /// first row (a dialog, a menu): nil.
    private static func ruled(_ lines: [String], mark: Character?) -> [String]? {
        let inside: [String]
        if mark == "❯" || mark == "!" {
            guard let frame = QueuePull.claudeFrame(lines) else { return nil }
            inside = frame.inside
        } else {
            let rules = lines.indices.filter { QueuePull.isRule(lines[$0]) }
            guard rules.count >= 2 else { return nil }
            inside = Array(lines[(rules[rules.count - 2] + 1)..<rules[rules.count - 1]])
        }
        guard let mark else { return inside.map(QueuedInput.trailing) }
        guard let first = inside.first, first.replacingOccurrences(of: "\u{a0}", with: " ").first == mark else { return nil }
        return QueuePull.rows(inside, mark: mark)
    }

    /// How long a send looks at a pane's first paint for a dim suggestion (Rust: `cards::LOOK_LIMIT`).
    public static let lookLimit: TimeInterval = 0.5

    /// The rows of Claude Code's box when it shows text (typed, or a dim prompt suggestion; a long one wraps to more
    /// rows). Rust: `claude_box_text`.
    public static func claudeText(_ screen: String) -> [String]? {
        guard let rows = ruled(screen.components(separatedBy: "\n"), mark: "❯"),
              rows.contains(where: { !visible($0).isEmpty }) else { return nil }
        return rows
    }

    /// The characters of `s` that are not spaces.
    private static func visible(_ s: String) -> [Unicode.Scalar] { s.unicodeScalars.filter { !$0.properties.isWhitespace } }

    /// Whether Claude Code's box in `paint` (a terminal's first paint, from a watch-only attach) holds only a dim
    /// prompt suggestion that reads `text` (the box's rows on the screen, `claudeText`): every character after "❯ " and
    /// on the rows under it is dim, each row reads as the screen's (spaces aside: a paint may jump over them), and the
    /// cursor stands at the box's start. Typed text is not dim and the cursor stands after it. Any doubt: false (the
    /// send is refused). Rust: `claude_suggestion_in_paint`.
    public static func suggestionInPaint(_ paint: Data, text: [String]) -> Bool {
        guard text.contains(where: { !visible($0).isEmpty }) else { return false }
        guard let (cells, cursor) = paintCells(String(decoding: paint, as: UTF8.self)) else { return false }
        // The box's first row: the last row whose first visible character is "❯".
        var box: (row: Int, mark: Int)?
        for r in cells.keys.sorted().reversed() {
            let line = cells[r] ?? [:]
            guard let first = line.keys.sorted().first(where: { line[$0]!.c != " " && line[$0]!.c != "\u{a0}" }) else { continue }
            if line[first]!.c == "❯" { box = (r, first); break }
        }
        guard let box, cursor.row == box.row, cursor.col == box.mark + 2 else { return false }
        // As wide as the rule over it: the companion can stand beside the box.
        let over = cells[box.row - 1] ?? [:]
        var rule = 0
        while over[rule + 1]?.c == "─" { rule += 1 }
        let end = rule >= 10 ? rule : maxCoord
        return text.enumerated().allSatisfy { i, want in
            let line = cells[box.row + i] ?? [:]
            let from = i == 0 ? box.mark + 2 : 0
            let shown = line.keys.sorted().filter { $0 >= from && $0 <= end }.map { line[$0]! }.filter { !$0.c.properties.isWhitespace }
            return shown.allSatisfy(\.dim) && shown.map(\.c) == visible(want)
        }
    }

    struct PaintCell { var c: Unicode.Scalar; var dim: Bool }
    /// No screen has more rows or columns: a position or move past it is doubt. Rust: `MAX_COORD`.
    static let maxCoord = 10_000

    /// A small VT reading of a paint: each written cell (row, col, 1-based) with its character and whether it is dim
    /// (SGR 2, off with 22 or 0), and the cursor at the end. Wide characters take two columns. Nil when the paint ends inside a control sequence (its rest
    /// still coming in a later frame): the cut sequence may move the cursor or clear the row, so nothing can be told.
    /// Rust: `paint_cells`.
    static func paintCells(_ s: String) -> (cells: [Int: [Int: PaintCell]], cursor: (row: Int, col: Int))? {
        var cells: [Int: [Int: PaintCell]] = [:]
        var row = 1, col = 1, dim = false
        let u = Array(s.unicodeScalars)
        var i = 0
        while i < u.count {
            let c = u[i]; i += 1
            switch c {
            case "\u{1b}":
                guard i < u.count else { return nil }
                let next = u[i]; i += 1
                if next == "[" {
                    var params = "", fin: Unicode.Scalar?
                    while i < u.count {
                        let x = u[i]; i += 1
                        if (0x40...0x7E).contains(x.value) { fin = x; break }
                        params.unicodeScalars.append(x)
                    }
                    guard fin != nil else { return nil }
                    if let p = params.unicodeScalars.first, "?><=".unicodeScalars.contains(p) { continue }
                    let ps = params.split(separator: ";", omittingEmptySubsequences: false).map(String.init)
                    // A number no screen has (or none at all to read) is doubt: no overflow, no "1" in its place.
                    var nums: [Int] = []
                    // Only the moves and erases read numbers ("m" reads its own; other sequences are passed over).
                    if let f = fin, "HfABCDGdKJ".unicodeScalars.contains(f) {
                        for p in ps {
                            if p.isEmpty { nums.append(0); continue }
                            guard let v = Int(p), v <= maxCoord else { return nil }
                            nums.append(v)
                        }
                    }
                    if nums.isEmpty { nums = [0] }
                    func n(_ k: Int) -> Int { k < nums.count && nums[k] > 0 ? nums[k] : 1 }
                    switch fin {
                    case "H", "f": row = n(0); col = n(1)
                    case "A": row = max(row - n(0), 1)
                    case "B": row += n(0)
                    case "C": col += n(0)
                    case "D": col = max(col - n(0), 1)
                    case "G": col = n(0)
                    case "d": row = n(0)
                    case "K":
                        switch nums[0] {
                        case 0: cells[row] = cells[row]?.filter { $0.key < col }
                        case 1: cells[row] = cells[row]?.filter { $0.key > col }
                        default: cells[row] = nil
                        }
                    case "J" where nums[0] == 2 || nums[0] == 3: cells = [:]
                    case "m":
                        var k = 0
                        while k < ps.count {
                            switch ps[k] {
                            case "", "0": dim = false
                            case "2": dim = true
                            case "22": dim = false
                            // A colour's own numbers: "2;r;g;b" or "5;n" (a "2" there is not dim).
                            case "38", "48", "58":
                                if k + 1 < ps.count, ps[k + 1] == "2" { k += 4 } else if k + 1 < ps.count, ps[k + 1] == "5" { k += 2 }
                            default: break
                            }
                            k += 1
                        }
                    default: break
                    }
                } else if next == "]" {
                    // OSC: up to BEL or ST.
                    var closed = false
                    while i < u.count {
                        let x = u[i]; i += 1
                        if x == "\u{7}" { closed = true; break }
                        if x == "\u{1b}", i < u.count, u[i] == "\\" { i += 1; closed = true; break }
                    }
                    if !closed { return nil }
                } else if next == "(" || next == ")" {
                    guard i < u.count else { return nil }
                    i += 1
                }
            case "\r": col = 1
            case "\n": row += 1
            case "\u{8}": col = max(col - 1, 1)
            default:
                if c.value < 0x20 || c.value == 0x7F { continue }
                cells[row, default: [:]][col] = PaintCell(c: c, dim: dim)
                col += QuestionAdapter.displayWidth(String(c)) == 2 ? 2 : 1
            }
            if row > maxCoord || col > maxCoord { return nil }
        }
        return (cells, (row, col))
    }

    /// Claude Code's `promptSuggestionEnabled` (default on), from the user's settings in `home`.
    public static func claudeSuggests(home: URL?) -> Bool {
        guard let home, let data = try? Data(contentsOf: home.appendingPathComponent(".claude/settings.json")),
              let o = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let n = o["promptSuggestionEnabled"] as? NSNumber, CFGetTypeID(n) == CFBooleanGetTypeID() else { return true }
        return n.boolValue
    }
}

/// QueuePull on a live pane: a fresh snapshot for the agent, the visible screen, named keys through herdr. `allowed`
/// is asked right before each key list (Allow input, the device's level).
public struct HerdrQueuePullIO: QueuePull.IO {
    public let client: HerdrClient
    public let paneId: String
    public let allowed: @MainActor @Sendable () -> Bool
    public init(client: HerdrClient, paneId: String, allowed: @escaping @MainActor @Sendable () -> Bool) {
        self.client = client; self.paneId = paneId; self.allowed = allowed
    }
    public func agent() async -> Agent? {
        (try? await client.snapshot())?.flatMap(\.tabs).flatMap(\.panes).first { $0.id == paneId }?.agent
    }
    public func screen() async -> String? { try? await client.visibleText(paneId: paneId) }
    public func keys(_ keys: [String], expect: Agent) async -> Bool {
        guard QueuePull.safe(keys), await allowed() else { return false }
        // The last check before the keys: the pane still runs the agent the pull checked.
        guard let a = await agent(), a.kind == expect.kind, !(a.sessionId ?? "").isEmpty, a.sessionId == expect.sessionId else { return false }
        // Input may have gone off while herdr answered.
        guard await allowed() else { return false }
        return (try? await client.sendNamedKeys(keys, to: paneId)) != nil
    }
    public func settle() async { try? await Task.sleep(for: .milliseconds(400)) }
    /// herdr's layout for the pane (read-only).
    public func width() async -> Int? { await client.paneWidth(paneId: paneId) }
}

extension HerdrClient {
    /// The pane's width in columns, from herdr's layout (read-only). Nil: not known.
    public func paneWidth(paneId: String) async -> Int? {
        guard let data = try? await rawRequest(method: "pane.layout", params: ["pane_id": paneId]),
              let o = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let layout = (o["result"] as? [String: Any])?["layout"] as? [String: Any],
              let panes = layout["panes"] as? [[String: Any]],
              let p = panes.first(where: { $0["pane_id"] as? String == paneId }) else { return nil }
        return (p["rect"] as? [String: Any])?["width"] as? Int
    }
}
