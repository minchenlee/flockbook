import Foundation

/// A part of the log away from the loaded tail: what the chat's jump window shows (the helper's `feed --before` and
/// `feed --after`, feed.rs `older` / `newer`). Keeps no state; each part is parsed on its own (ids come from the lines,
/// so a row has the same id as in the tail).
public enum ChatPage {
    /// About this much is read per part.
    public static let bytes: UInt64 = 2_000_000
    /// A part with no rows (large lines that are not chat) takes the part next to it too, this far at most.
    public static let searchMax: UInt64 = 8 * 1024 * 1024

    public struct Older: Equatable, Sendable {
        public var items: [ConversationItem]
        /// Where the first line read starts (0: the log's start).
        public var start: UInt64
        public init(items: [ConversationItem], start: UInt64) { self.items = items; self.start = start }
    }
    public struct Newer: Equatable, Sendable {
        public var items: [ConversationItem]
        /// Where the next read goes on.
        public var end: UInt64
        /// Lines are left before `until` (or the log's end).
        public var more: Bool
        public init(items: [ConversationItem], end: UInt64, more: Bool) { self.items = items; self.end = end; self.more = more }
    }

    /// The items of the whole lines that end at `before` (a line start), about `bytes` back, a cut first line dropped.
    /// nil: the file cannot be read.
    public static func older(_ url: URL, before: UInt64, bytes: UInt64 = ChatPage.bytes) -> Older? {
        guard let fh = try? FileHandle(forReadingFrom: url) else { return nil }
        defer { try? fh.close() }
        guard let size = try? fh.seekToEnd() else { return nil }
        let end = min(before, size)
        var start = end, lines: [(String, UInt64)] = [], items: [ConversationItem] = []
        repeat {
            guard let (s, l) = back(fh, end: start, bytes: bytes) else { return nil }
            if s >= start { break }
            lines = l + lines; start = s
            items = parse(lines, root: url.deletingLastPathComponent().path)
        } while items.isEmpty && start > 0 && end - start < searchMax
        return Older(items: items, start: start)
    }

    /// The items of the whole lines from `from` (a line start) on, about `bytes` of them, to `until` (a line start) at
    /// most. A line still being written (no newline yet) is not read. nil: the file cannot be read.
    public static func newer(_ url: URL, from: UInt64, until: UInt64?, bytes: UInt64 = ChatPage.bytes) -> Newer? {
        guard let fh = try? FileHandle(forReadingFrom: url) else { return nil }
        defer { try? fh.close() }
        guard let size = try? fh.seekToEnd() else { return nil }
        let stop = min(until ?? size, size)
        var end = from, lines: [(String, UInt64)] = [], items: [ConversationItem] = []
        repeat {
            guard let (next, l) = ahead(fh, from: end, stop: stop, bytes: bytes) else { return nil }
            if next <= end { break }
            lines += l; end = next
            items = parse(lines, root: url.deletingLastPathComponent().path)
        } while items.isEmpty && end < stop && end - from < searchMax
        return Newer(items: items, end: end, more: end < stop)
    }

    /// The whole lines in [start, end): `start` the first line start at least `bytes` back (further when one line is
    /// longer). `end` is a line start.
    static func back(_ fh: FileHandle, end: UInt64, bytes: UInt64) -> (UInt64, [(String, UInt64)])? {
        guard end > 0 else { return (0, []) }
        var start = end - min(end, max(bytes, 1))
        while true {
            let from = start > 0 ? start - 1 : 0
            do { try fh.seek(toOffset: from) } catch { return nil }
            guard let d = try? fh.read(upToCount: Int(end - from)), d.count == Int(end - from) else { return nil }
            if start == 0 { return (0, lines(d, at: 0)) }
            // d's first byte is the one before `start`: the first whole line starts after the first newline.
            if let nl = d.firstIndex(of: 0x0A), d.index(after: nl) < d.endIndex {
                let s = from + UInt64(d.distance(from: d.startIndex, to: nl) + 1)
                return (s, lines(d.suffix(from: d.index(after: nl)), at: s))
            }
            start -= min(start, max(end - start, 1))
        }
    }

    /// The whole lines from `from` (a line start): about `bytes`, ending at a newline (further when one line is longer),
    /// `stop` at most. Returns where they end (`from`: nothing whole yet).
    static func ahead(_ fh: FileHandle, from: UInt64, stop: UInt64, bytes: UInt64) -> (UInt64, [(String, UInt64)])? {
        guard from < stop else { return (from, []) }
        var span = max(bytes, 1)
        while true {
            let to = min(stop, from + span)
            do { try fh.seek(toOffset: from) } catch { return nil }
            guard let d = try? fh.read(upToCount: Int(to - from)), d.count == Int(to - from) else { return nil }
            if let nl = d.lastIndex(of: 0x0A) {
                let n = d.distance(from: d.startIndex, to: nl) + 1
                return (from + UInt64(n), lines(d.prefix(n), at: from))
            }
            if to == stop { return (from, []) }
            span *= 2
        }
    }

    /// The non-empty lines of `d` (its first byte at `at`), with their offsets.
    static func lines(_ d: Data, at: UInt64) -> [(String, UInt64)] {
        var out: [(String, UInt64)] = [], pos = at, i = d.startIndex
        while i < d.endIndex {
            let nl = d[i...].firstIndex(of: 0x0A) ?? d.endIndex
            if nl > i, let s = String(data: d[i..<nl], encoding: .utf8) { out.append((s, pos)) }
            pos += UInt64(d.distance(from: i, to: nl)) + 1
            i = nl < d.endIndex ? d.index(after: nl) : nl
        }
        return out
    }

    static func parse(_ lines: [(String, UInt64)], root: String? = nil) -> [ConversationItem] {
        var p = ConversationParser()
        p.fileRoot = root
        for (l, o) in lines { p.feed(line: l, offset: o) }
        return p.items()
    }
}

/// The chat's jump window (the mod's feedstate.js `win`): a part of the log away from the loaded tail, read with
/// `ChatPage.older` and `ChatPage.newer`, until it reaches the tail's start; then the two are one again.
public struct ChatWindow: Equatable, Sendable {
    public private(set) var items: [ConversationItem]
    /// Where its first line starts (0: the log's first row is in it).
    public private(set) var start: UInt64
    /// Where the next `ChatPage.newer` reads on.
    public private(set) var end: UInt64
    /// A newer read that moved nothing: not asked again.
    public var stuck = false

    /// The page that ends with a search hit's message (`upto`: the start of the line after it). nil when it has no rows.
    public init?(_ page: ChatPage.Older, upto: UInt64) {
        guard !page.items.isEmpty else { return nil }
        items = page.items; start = page.start; end = upto
    }

    /// Where the next `ChatPage.older` reads up to; nil when the log's first row is in.
    public var olderFrom: UInt64? { start == 0 ? nil : start }

    /// Rows read before the window go on top (rows it has already are left out). A page for another place is dropped.
    /// Returns how many rows went on top.
    @discardableResult
    public mutating func applyOlder(_ page: ChatPage.Older, before: UInt64) -> Int {
        guard before == start, page.start < start else { return 0 }
        let have = Set(items.map(\.id))
        let add = page.items.filter { !have.contains($0.id) }
        items = add + items
        start = page.start
        return add.count
    }

    /// Rows read after the window go under it. A page for another place is dropped. Returns how many rows went under.
    @discardableResult
    public mutating func applyNewer(_ page: ChatPage.Newer, after: UInt64) -> Int {
        guard after == end else { return 0 }
        let have = Set(items.map(\.id))
        let add = page.items.filter { !have.contains($0.id) }
        items += add
        if page.end <= end { stuck = true }
        end = max(end, page.end)
        return add.count
    }

    /// The window reaches the loaded tail (`tail`: its first line's start): the two are one again.
    public func joins(tail: UInt64?) -> Bool { tail.map { end >= $0 } ?? false }
}
