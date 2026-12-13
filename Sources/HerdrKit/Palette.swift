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
}
