import Foundation

/// The chat's find bar, as the mod's (herdr-app/mods/flockbook/find.js) and its helper's `search` command
/// (xplat/flockbook-modfeed/src/search.rs). Only what the chat draws as text is searched: the owner's messages, the
/// agent's replies and notes from other agents (without their `<hc>` tag). A match is case-insensitive (Unicode lower
/// case, one scalar at a time, as Rust's `char::to_lowercase`); offsets are UTF-16 units into the row's text.
/// The match rules are checked against Tests/Fixtures/search/find.json, which the helper checks too.
public enum ChatSearch {
    /// What one part reads; the helper reads the same.
    public static let bytes: UInt64 = 64 << 20
    /// Matches after which a search stops ("500+").
    public static let limit = 500

    /// A match: [start, end) in UTF-16 units.
    public struct Span: Hashable, Sendable {
        public var start: Int, end: Int
        public init(_ start: Int, _ end: Int) { self.start = start; self.end = end }
    }

    /// Where `q` is in `text`, case-insensitive; matches do not overlap. An empty `q` finds nothing. Works on scalars
    /// and bytes, never on `String` compare: Swift compares canonical equivalents ("e\u{301}" == "é"), Rust does not.
    public static func find(_ text: String, _ q: String) -> [Span] {
        var qb = [UInt8]()
        for s in q.unicodeScalars { fold(s) { qb.append($0) } }
        guard !qb.isEmpty, !text.isEmpty else { return [] }
        // The folded text, with the UTF-16 start and end of the scalar each byte came from.
        var t = [UInt8](), from = [Int32](), to = [Int32]()
        t.reserveCapacity(text.utf8.count)
        var u: Int32 = 0
        for s in text.unicodeScalars {
            let e = u + (s.value > 0xFFFF ? 2 : 1)
            fold(s) { t.append($0); from.append(u); to.append(e) }
            u = e
        }
        var out: [Span] = []
        let n = t.count, m = qb.count, first = qb[0]
        guard m <= n else { return [] }
        var i = 0
        t.withUnsafeBufferPointer { tp in
            qb.withUnsafeBufferPointer { qp in
                while i <= n - m {
                    guard tp[i] == first, memcmp(tp.baseAddress! + i, qp.baseAddress!, m) == 0 else { i += 1; continue }
                    let a = Span(Int(from[i]), Int(to[i + m - 1]))
                    // One scalar that folds to several (İ) can hold the end of one match and the start of the next.
                    if out.last.map({ a.start >= $0.end }) ?? true { out.append(a) }
                    i += m
                }
            }
        }
        return out
    }

    /// The UTF-8 bytes of one scalar's lower case (its full mapping: "İ" is "i\u{307}").
    @inline(__always) static func fold(_ s: Unicode.Scalar, _ put: (UInt8) -> Void) {
        if s.isASCII {
            let b = UInt8(s.value)
            put(b >= 0x41 && b <= 0x5A ? b + 32 : b)
            return
        }
        for l in s.properties.lowercaseMapping.unicodeScalars { for b in UTF8.encode(l)! { put(b) } }
    }

    /// The text the chat draws for an item, or nil (not searched): a reply, the owner's text, a note without its tag.
    public static func text(_ it: ConversationItem) -> (text: String, user: Bool)? {
        switch it.kind {
        case .assistantText(let t): return (t, false)
        case .userText(let t): return (ConversationParser.hcNote(t)?.text ?? t, true)
        default: return nil
        }
    }

    /// A message with matches.
    public struct Hit: Hashable, Sendable {
        /// The item's id, as the conversation has it.
        public var row: String
        public var user: Bool
        public var ts: Date?
        /// The file offset of the line the message is on, and of the line after the last line that changed it: reading
        /// the log up to `upto` shows the message as its last rows.
        public var line: UInt64, upto: UInt64
        public var at: [Span]
        public init(row: String, user: Bool, ts: Date?, line: UInt64, upto: UInt64, at: [Span]) {
            self.row = row; self.user = user; self.ts = ts; self.line = line; self.upto = upto; self.at = at
        }
    }

    /// What one part read.
    public struct Done: Equatable, Sendable {
        /// The start of the lines read; 0: nothing older is left (the log's start, or the `floor`).
        public var before: UInt64
        /// The log's size now.
        public var size: UInt64
        public var hits: Int
        /// `limit` was reached: older hits were not looked for.
        public var capped: Bool
        public init(before: UInt64, size: UInt64, hits: Int, capped: Bool) {
            self.before = before; self.size = size; self.hits = hits; self.capped = capped
        }
    }

    /// The hits of `q` in the lines before `before` (nil: the log's end), newest first, at most `limit` matches (the
    /// message that reaches it is given whole). `whole`: read all of it in one part (logs not read in parts: Grok, pi,
    /// agy, Cursor). `floor`: bytes before it are not read (a remote log's mirror holds only its tail). Nil: the file
    /// cannot be read.
    public static func run(_ url: URL, q: String, before: UInt64? = nil, bytes: UInt64 = ChatSearch.bytes, limit: Int = ChatSearch.limit,
                           whole: Bool = false, floor: UInt64 = 0) -> ([Hit], Done)? {
        guard let fh = try? FileHandle(forReadingFrom: url) else { return nil }
        defer { try? fh.close() }
        guard let size = try? fh.seekToEnd() else { return nil }
        let low = min(floor, size)
        let end = max(low, min(before ?? size, size))
        var done = Done(before: 0, size: size, hits: 0, capped: false)
        guard end > low else { return ([], done) }
        // The part starts at a line start about `bytes` back (further back when one line is longer).
        var start = whole ? low : end - min(end - low, max(bytes, 1))
        var data = Data()
        while true {
            let from = start > low ? start - 1 : low
            try? fh.seek(toOffset: from)
            guard let d = try? fh.read(upToCount: Int(end - from)), d.count == Int(end - from) else { return nil }
            if from == low && start == low { data = d; break }
            // d's first byte is the one before `start`: the first line starts after the first newline.
            if let nl = d.firstIndex(of: 0x0A), d.index(after: nl) < d.endIndex {
                start = from + UInt64(d.distance(from: d.startIndex, to: nl) + 1)
                data = d.suffix(from: d.index(after: nl))
                break
            }
            start -= min(start - low, max(end - start, 1))
        }
        if data.isEmpty || start >= end { return ([], done) }
        done.before = whole || start <= low ? 0 : start
        // The lines and their offsets; a last line with no newline yet is read too.
        var lines: [(String, UInt64)] = []
        var pos = start, i = data.startIndex
        while i < data.endIndex {
            let nl = data[i...].firstIndex(of: 0x0A) ?? data.endIndex
            if nl > i, let s = String(data: data[i..<nl], encoding: .utf8) { lines.append((s, pos)) }
            pos += UInt64(data.distance(from: i, to: nl)) + 1
            i = nl < data.endIndex ? data.index(after: nl) : nl
        }
        var out: [Hit] = []
        for (it, (line, upto)) in texts(lines, end: end).reversed() {
            guard let (t, user) = text(it) else { continue }
            let at = find(t, q)
            if at.isEmpty { continue }
            done.hits += at.count
            out.append(Hit(row: it.id, user: user, ts: it.timestamp, line: line, upto: upto, at: at))
            if done.hits >= limit { done.capped = true; break }
        }
        return (out, done)
    }

    /// The text items of the lines, each with the line it is on and the start of the line after the last line that
    /// changed it (`end` after the last line). Kept by id, so a reply streamed over several lines (Grok) ends at its last
    /// piece, and a branch switch (pi), which rebuilds the items, keeps where each was first read.
    static func texts(_ lines: [(String, UInt64)], end: UInt64) -> [(ConversationItem, (UInt64, UInt64))] {
        var p = ConversationParser()
        var pos: [String: (UInt64, UInt64)] = [:]
        var n = 0
        var last: (String, Int)?
        func sig(_ it: ConversationItem?) -> (String, Int)? {
            guard let it else { return nil }
            switch it.kind {
            case .userText(let t), .assistantText(let t): return (it.id, t.utf8.count)
            default: return (it.id, 0)
            }
        }
        for (k, (l, at)) in lines.enumerated() {
            p.feed(line: l, offset: at)
            let here = (at, k + 1 < lines.count ? lines[k + 1].1 : end)
            let m = p.done.count
            let rebuilt = m < n || (n > 0 && p.done[n - 1].id != last?.0)
            for j in (rebuilt ? 0 : n)..<m where pos[p.done[j].id] == nil { pos[p.done[j].id] = here }
            let now = sig(m > 0 ? p.done[m - 1] : nil)
            if !rebuilt, m == n, m > 0, let now, now.0 != last?.0 || now.1 != last?.1 {
                if pos[now.0] != nil { pos[now.0]!.1 = here.1 } else { pos[now.0] = here }
            }
            (n, last) = (m, now)
        }
        let first = lines.first?.1 ?? end
        return p.items().filter { text($0) != nil }.map { ($0, pos[$0.id] ?? (first, end)) }
    }
}

/// One search, part after part, and the match shown (the mod's find.js). Matches are kept newest first: 0 is the match
/// nearest the end of the chat.
public struct FindState: Sendable {
    public struct Match: Hashable, Sendable {
        public var row: String, start: Int, end: Int
        public var hit: ChatSearch.Hit
    }
    public let q: String
    public let gen: Int
    public private(set) var matches: [Match] = []
    public private(set) var cur = 0
    /// Where the next part reads (nil: the log's end), the log's size, whether parts are left.
    public private(set) var before: UInt64?
    public private(set) var size: UInt64 = 0
    public private(set) var more: Bool
    public private(set) var capped = false
    public private(set) var failed = false
    public private(set) var started = false

    /// `q` is trimmed; an empty one finds nothing and reads nothing.
    public init(_ q: String, gen: Int = 0) {
        self.q = q.trimmingCharacters(in: .whitespacesAndNewlines)
        self.gen = gen
        more = !self.q.isEmpty
    }

    /// Where the next part reads (`before`), or nil when the search is done.
    public var next: UInt64?? { q.isEmpty || !more || failed ? nil : .some(started ? before : nil) }

    /// Applies one part (nil: the read failed). `from`: what `next` gave for it; another part is dropped. Returns how
    /// many matches came.
    @discardableResult
    public mutating func apply(_ part: ([ChatSearch.Hit], ChatSearch.Done)?, from: UInt64?) -> Int {
        guard let want = next, want == from else { return 0 }
        guard let (hits, d) = part else { failed = true; more = false; return 0 }
        var n = 0
        all: for h in hits {
            // Newest first in the message too: its last match is the nearest the end.
            for a in h.at.reversed() {
                if matches.count >= ChatSearch.limit { capped = true; break all }
                matches.append(Match(row: h.row, start: a.start, end: a.end, hit: h)); n += 1
            }
        }
        started = true
        before = d.before
        size = d.size
        if d.capped { capped = true }
        more = !capped && d.before > 0
        return n
    }

    /// How much of the log is read, 0...1.
    public var progress: Double {
        if !more { return 1 }
        guard started, size > 0 else { return 0 }
        return max(0, min(1, 1 - Double(before ?? size) / Double(size)))
    }

    /// The count as the bar shows it ("3 / 120", "3 / 500+", "No results", "Search failed", "" with no query), and
    /// "Searching… 42%" while parts are left.
    public var label: (count: String, searching: String) {
        if q.isEmpty { return ("", "") }
        let searching = more ? "Searching… \(Int(progress * 100))%" : ""
        if matches.isEmpty { return (more ? "" : failed ? "Search failed" : "No results", searching) }
        let total = "\(matches.count)\(capped ? "+" : "")"
        // Counted from the top (the oldest is 1) once all are known; while the search goes on (or stopped at the cap)
        // the newest is 1.
        let n = more || capped ? cur + 1 : matches.count - cur
        return ("\(n) / \(total)", searching)
    }

    public var current: Match? { matches.indices.contains(cur) ? matches[cur] : nil }

    /// Older (dir 1) or newer (dir -1). Wraps once the whole log is read; before that it stops at the ends.
    @discardableResult
    public mutating func step(_ dir: Int) -> Match? {
        let n = matches.count
        guard n > 0 else { return nil }
        var i = cur + (dir < 0 ? -1 : 1)
        if i >= n { i = more ? n - 1 : 0 }
        if i < 0 { i = more ? 0 : n - 1 }
        cur = i
        return current
    }

    /// The marks for one row: UTF-16 ranges in its text, and which is the current match.
    public func marks(_ row: String) -> [(start: Int, end: Int, current: Bool)] {
        let c = current
        return matches.filter { $0.row == row }.map { ($0.start, $0.end, $0 == c) }
    }
}
