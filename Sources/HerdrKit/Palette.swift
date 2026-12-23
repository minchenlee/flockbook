import Foundation

/// The command palette's matching (the mod's `palette.js` has the same rules): every typed letter must be in the
/// text in order; a match at the start of the text or of a word, and letters side by side, rank higher.
public enum Palette {
    /// How well `text` matches what was typed: nil for no match, else higher is better. Case is ignored and spaces
    /// in the typed text are skipped; nothing typed matches everything with 0.
    public static func score(_ text: String, typed: String) -> Double? {
        let q = Array(typed.lowercased().filter { !$0.isWhitespace })
        if q.isEmpty { return 0 }
        let s = Array(text.lowercased())
        var at = 0, last = -2
        var total = 0.0
        for ch in q {
            guard let i = s[at...].firstIndex(of: ch) else { return nil }
            total += 1
            if i == last + 1 { total += 5 }
            if i == 0 || " /-_.·:#".contains(s[i - 1]) { total += 4 }
            last = i
            at = i + 1
        }
        // The typed letters as they stand in the text count far more than the same letters picked from several words.
        if q.count >= 3, String(s).contains(String(q)) { total += 20 }
        return total - Double(s.count) / 200
    }

    /// A Flockbook command the palette lists: its id, its name, and its keys as the menu shows them.
    public struct Command: Hashable, Sendable, Identifiable {
        public var id: String
        public var title: String
        public var keys: String
    }

    /// The Mac app's commands, in menu order.
    public static let commands: [Command] = [
        Command(id: "needs", title: "Needs you", keys: "⌘⇧I"),
        Command(id: "overview", title: "Overview", keys: "⌘⇧\\"),
        Command(id: "history", title: "History", keys: "⌘⇧H"),
        Command(id: "resources", title: "Resources", keys: "⌘⇧R"),
        Command(id: "terminal", title: "Agent's terminal", keys: "⌃`"),
        Command(id: "sidebar", title: "Show or hide the sidebar", keys: "⌘B"),
        Command(id: "find", title: "Find in chat", keys: "⌘F"),
        Command(id: "settings", title: "Settings", keys: "⌘,"),
        Command(id: "new-tab", title: "New tab", keys: "⌘T"),
        Command(id: "shortcuts", title: "Keyboard shortcuts", keys: "⌘/"),
    ]

    /// The commands for what was typed, the best match first; nothing typed: all, in their order.
    public static func matching(_ typed: String) -> [Command] {
        let scored = commands.enumerated().compactMap { i, c in score(c.title, typed: typed).map { (c, $0, i) } }
        return scored.sorted { $0.1 != $1.1 ? $0.1 > $1.1 : $0.2 < $1.2 }.map(\.0)
    }

    // MARK: The ⌘K dialog's rows (the mod's `entries`, `matches`, `grouped`)

    /// What a row of the dialog is. The raw value is the header it is listed under.
    public enum Kind: String, Sendable, CaseIterable {
        case tab = "Tabs", space = "Workspaces", command = "Commands", resource = "This agent's links and files", session = "History"
    }

    /// One row: `id` is unique in the list, `title` the main line, `sub` the small text beside it.
    public struct Entry: Hashable, Sendable, Identifiable {
        public var id: String
        public var kind: Kind
        public var title: String
        public var sub: String
        public init(id: String, kind: Kind, title: String, sub: String = "") {
            self.id = id; self.kind = kind; self.title = title; self.sub = sub
        }
    }

    /// How many History conversations show before any typing.
    public static let recentSessions = 5

    /// The History conversations to list, in the order given (newest first). One with no message has no name to know
    /// it by: never listed here (the History screen has it). Nothing typed: only the newest few a person sat at.
    /// Typed: every named one, runs no one sat at (`auto`) too. The mod's `sessionEntries`.
    public static func sessions(_ list: [HistorySession], typed: String) -> [HistorySession] {
        let named = list.filter { $0.title != nil }
        if !typed.allSatisfy(\.isWhitespace) { return named }
        return Array(named.filter { !$0.auto }.prefix(recentSessions))
    }

    /// The rows for what was typed: nothing typed, all in their order; else the matches, the best first. Each typed
    /// word must match the title, or else the small text (that counts half); a word's letters are never taken partly
    /// from both. Several words also match as one in the title ("rel no" for "release notes").
    public static func matches(_ list: [Entry], typed: String) -> [Entry] {
        let words = typed.split(whereSeparator: \.isWhitespace).map(String.init)
        if words.isEmpty { return list }
        func one(_ e: Entry, _ w: String) -> Double? {
            if let a = score(e.title, typed: w) { return a + 2 }
            if !e.sub.isEmpty, let b = score(e.sub, typed: w) { return b / 2 }
            return nil
        }
        var found: [(e: Entry, sc: Double, i: Int)] = []
        for (i, e) in list.enumerated() {
            if words.count > 1, let whole = score(e.title, typed: words.joined()) { found.append((e, whole + 2, i)); continue }
            var sc = 0.0, all = true
            for w in words { if let x = one(e, w) { sc += x } else { all = false; break } }
            if all { found.append((e, sc, i)) }
        }
        return found.sorted { $0.sc != $1.sc ? $0.sc > $1.sc : $0.i < $1.i }.map(\.e)
    }

    /// The matches under their headers. Nothing typed: the kinds in their own order. Typed: the kind with the best
    /// match first, and in a kind the best match first, so the first row is still the best match of all.
    public static func grouped(_ list: [Entry], typed: String) -> [Entry] {
        let rows = matches(list, typed: typed)
        var order = Kind.allCases
        if !typed.trimmingCharacters(in: .whitespaces).isEmpty {
            order = []
            for e in rows where !order.contains(e.kind) { order.append(e.kind) }
        }
        return order.flatMap { k in rows.filter { $0.kind == k } }
    }
}
