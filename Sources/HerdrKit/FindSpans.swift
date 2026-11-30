import Foundation

/// Find marks on a drawn message (the mod's mdblocks.js `src` and `markRanges`). A match is found in the row's text
/// (`ChatSearch.text`, UTF-16 offsets); the view shows that text parsed as Markdown, where markup is gone and list
/// markers are added. `sourceMap` gives each drawn character its offset in the row's text, or -1 for a character the
/// text does not have there; `ranges` gives each mark's place in the drawn text.
public enum FindSpans {
    /// For each UTF-16 unit of `drawn`, its offset in `source`, or -1. A forward walk: each drawn unit is looked for
    /// in the next `span` units of the source (markup, a link's URL, a fence line are skipped that way); not found,
    /// it is -1 and the walk stays where it was.
    public static func sourceMap(drawn: String, source: String, span: Int = 64) -> [Int] {
        let d = Array(drawn.utf16), s = Array(source.utf16)
        var out = [Int](repeating: -1, count: d.count)
        var at = 0
        for i in 0..<d.count {
            let c = d[i]
            let stop = min(s.count, at + span)
            var j = at
            while j < stop, s[j] != c { j += 1 }
            if j < stop { out[i] = j; at = j + 1 }
        }
        return out
    }

    public struct Range: Equatable, Sendable {
        public var start: Int
        public var end: Int
        public var current: Bool
        public init(start: Int, end: Int, current: Bool) { self.start = start; self.end = end; self.current = current }
    }

    /// Each mark ([start, end) in the source) as [a, b) over the drawn characters whose offset is in it. A mark that no
    /// drawn character shows is left out. The current one comes last (painted over the others).
    public static func ranges(src: [Int], marks: [(start: Int, end: Int, current: Bool)]) -> [Range] {
        var out: [Range] = []
        for m in marks {
            var a = -1, b = -1
            for (j, o) in src.enumerated() where o >= m.start && o < m.end { if a < 0 { a = j }; b = j + 1 }
            if a >= 0 { out.append(Range(start: a, end: b, current: m.current)) }
        }
        return out.filter { !$0.current } + out.filter(\.current)
    }
}
