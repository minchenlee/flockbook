import Foundation
import HerdrKit

/// Find marks on drawn Markdown: the drawn text's characters back to the row's text, and each mark's drawn range.
@MainActor func checksFindSpans() {
    func drawn(_ md: String) -> String {
        let a = (try? AttributedString(markdown: md, options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace))) ?? AttributedString(md)
        return String(a.characters)
    }
    func marked(_ md: String, _ q: String, current: Int = 0) -> [String] {
        let d = drawn(md)
        let at = ChatSearch.find(md, q)
        let src = FindSpans.sourceMap(drawn: d, source: md)
        let rs = FindSpans.ranges(src: src, marks: at.enumerated().map { ($0.element.start, $0.element.end, $0.offset == current) })
        let u = Array(d.utf16)
        return rs.sorted { $0.start < $1.start }.map { String(utf16CodeUnits: Array(u[$0.start..<$0.end]), count: $0.end - $0.start) + ($0.current ? "*" : "") }
    }
    // Plain text: drawn as written.
    check(FindSpans.sourceMap(drawn: "abc", source: "abc") == [0, 1, 2], "spans: plain text maps one to one")
    // Bold, inline code, a link: the markup is skipped, the words keep their place.
    check(marked("see **foo** and `foo` at [foo](https://x.dev/foo)", "foo") == ["foo*", "foo", "foo"],
          "spans: bold, code and a link's text are marked; the URL is not drawn (\(marked("see **foo** and `foo` at [foo](https://x.dev/foo)", "foo")))")
    // A match only in a link's URL is not drawn: left out, and the current one is the one asked for.
    check(marked("go to [the site](https://example.dev) now", "example") == [], "spans: a match in a URL is left out")
    check(marked("http [a](http://h) http", "http", current: 2) == ["http", "http*"], "spans: the current mark is the right word after a URL")
    // CJK and emoji before the match: UTF-16 offsets on both sides.
    check(marked("中文 **粗體** 😀 尋找 here", "尋找") == ["尋找*"], "spans: CJK and emoji before the match")
    check(marked("**中文**中文", "中文", current: 1) == ["中文", "中文*"], "spans: the same word twice, bold then plain")
    // Case-insensitive search: the drawn characters are the text's own.
    check(marked("Error and ERROR", "error") == ["Error*", "ERROR"], "spans: case as written")
    // Added characters (a list marker) map to -1; the current mark is painted last.
    let src = FindSpans.sourceMap(drawn: "•\tone", source: "- one")
    check(src[0] == -1 && src[1] == -1 && Array(src[2...]) == [2, 3, 4], "spans: an added marker is -1 (\(src))")
    let rs = FindSpans.ranges(src: [0, 1, 2, 3], marks: [(0, 1, true), (2, 3, false), (9, 10, false)])
    check(rs == [.init(start: 2, end: 3, current: false), .init(start: 0, end: 1, current: true)], "spans: current last, unseen left out")
}
