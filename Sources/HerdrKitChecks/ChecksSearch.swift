import Foundation
@testable import HerdrKit

// Chat search (HerdrKit/ChatSearch.swift): the match rules against the vectors the helper checks too
// (Tests/Fixtures/search/find.json, xplat/flockbook-modfeed/tests/search_vectors.rs), the reader as the helper's
// tests/search.rs, and the find bar's state as the mod's test/find.test.mjs.

private let searchFixtures = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
    .appendingPathComponent("../../Tests/Fixtures/search").standardized

private func ts(_ s: Int) -> String { String(format: "2026-11-03T01:%02d:%02d.000Z", 40 + s / 60, s % 60) }
private func line(_ o: [String: Any]) -> String {
    String(decoding: try! JSONSerialization.data(withJSONObject: o, options: [.sortedKeys, .withoutEscapingSlashes]), as: UTF8.self)
}
private func sUser(_ id: String, _ t: Int, _ text: String) -> String {
    line(["type": "user", "uuid": id, "timestamp": ts(t), "message": ["role": "user", "content": text]])
}
private func sSay(_ id: String, _ t: Int, _ text: String) -> String {
    line(["type": "assistant", "uuid": id, "timestamp": ts(t), "message": ["role": "assistant", "content": [["type": "text", "text": text]]]])
}
private func sTool(_ id: String, _ t: Int, _ call: String, _ cmd: String) -> String {
    line(["type": "assistant", "uuid": id, "timestamp": ts(t), "message": ["role": "assistant", "content": [["type": "tool_use", "id": call, "name": "Bash", "input": ["command": cmd]]]]])
}
private func sResult(_ id: String, _ t: Int, _ call: String, _ out: String) -> String {
    line(["type": "user", "uuid": id, "timestamp": ts(t), "message": ["role": "user", "content": [["type": "tool_result", "tool_use_id": call, "content": out]]]])
}
private func sThinking(_ id: String, _ t: Int, _ text: String) -> String {
    line(["type": "assistant", "uuid": id, "timestamp": ts(t), "message": ["role": "assistant", "content": [["type": "thinking", "thinking": text, "signature": "x"]]]])
}
private func sWrite(_ lines: [String]) -> URL {
    let u = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("hksearch-\(UUID().uuidString).jsonl")
    try! Data((lines.joined(separator: "\n") + "\n").utf8).write(to: u)
    return u
}
/// Every part until the log's start: the hits in order, and how many parts it took.
private func sAll(_ u: URL, _ q: String, bytes: UInt64, whole: Bool = false) -> ([ChatSearch.Hit], Int) {
    var got: [ChatSearch.Hit] = [], before: UInt64? = nil, calls = 0
    while true {
        guard let (h, d) = ChatSearch.run(u, q: q, before: before, bytes: bytes, whole: whole) else { return (got, -1) }
        calls += 1
        got += h
        if d.before == 0 || calls > 10_000 { return (got, calls) }
        check(d.before < (before ?? .max), "search: each part goes back")
        before = d.before
    }
}
private func spans(_ a: [ChatSearch.Span]) -> [[Int]] { a.map { [$0.start, $0.end] } }

func checksSearch() throws {
    // The match rules: the shared vectors.
    let v = try JSONSerialization.jsonObject(with: Data(contentsOf: searchFixtures.appendingPathComponent("find.json"))) as! [String: Any]
    let cases = v["cases"] as! [[String: Any]]
    check(cases.count >= 10, "search vectors: read \(cases.count)")
    for c in cases {
        let (t, q, want) = (c["text"] as! String, c["q"] as! String, (c["at"] as! [[Int]]))
        let got = spans(ChatSearch.find(t, q))
        check(got == want, "search vector \(t.debugDescription) / \(q.debugDescription): \(got) want \(want)")
    }

    // Messages only, newest first; a note's offsets are in its text without the tag.
    let lines = [
        sUser("u1", 0, "Fix the Parser please"),
        sTool("a1", 1, "c1", "grep parser src"),
        sResult("r1", 2, "c1", "src/parser.rs: parser"),
        sThinking("a2", 3, "the parser is wrong"),
        sSay("a3", 4, "Fixed the parser. PARSER tests pass."),
        sUser("u2", 5, "<hc from=\"t2 docs\">parser notes updated</hc>"),
    ]
    let u = sWrite(lines)
    defer { try? FileManager.default.removeItem(at: u) }
    let (h, calls) = sAll(u, "parser", bytes: 1 << 20)
    check(calls == 1, "search: one part, got \(calls)")
    check(h.map(\.row) == ["u2-0", "a3-0", "u1-0"], "search: messages only, newest first: \(h.map(\.row))")
    check(h.first.map { spans($0.at) } == [[0, 6]], "search: a note's offsets without its <hc> tag")
    check(h.count == 3 && spans(h[1].at) == [[10, 16], [18, 24]] && !h[1].user && h[2].user, "search: case-insensitive, every match, kinds")
    check(h.first?.ts != nil, "search: a hit has its time")
    var starts: [UInt64] = [], a: UInt64 = 0
    for l in lines { starts.append(a); a += UInt64(l.utf8.count) + 1 }
    check(h.count == 3 && h[1].line == starts[4] && h[1].upto == starts[5], "search: line and upto of a message: \(h.map { ($0.line, $0.upto) })")
    check(h.first?.upto == a, "search: the last line's upto is the log's end")
    // Every row id is the conversation's id for the same file.
    var p = ConversationParser()
    for (l, o) in zip(lines, starts) { p.feed(line: l, offset: o) }
    let ids = Set(p.items().map(\.id))
    check(h.allSatisfy { ids.contains($0.row) }, "search: hit rows are the chat's item ids")

    // Parts give what one read gives.
    var many: [String] = []
    for i in 0..<300 {
        many.append(sUser("u\(i)", i % 600, "step \(i) needle"))
        many.append(sTool("t\(i)", i % 600, "c\(i)", "ls"))
        many.append(sResult("r\(i)", i % 600, "c\(i)", "needle in a result"))
        many.append(sSay("a\(i)", i % 600, "done \(i)"))
    }
    let mu = sWrite(many)
    defer { try? FileManager.default.removeItem(at: mu) }
    let (one, _) = sAll(mu, "needle", bytes: 1 << 30)
    let (parts, pc) = sAll(mu, "needle", bytes: 4096)
    check(one.count == 300 && pc > 10 && parts == one, "search: parts (\(pc)) give the same hits as one read (\(one.count), \(parts.count))")
    check(parts.first?.row == "u299-0" && parts.last?.row == "u0-0", "search: newest first across parts")
    let (whole, wc) = sAll(mu, "needle", bytes: 4096, whole: true)
    check(whole == one && wc == 1, "search: a whole read is one part")
    // A part that is smaller than one line goes back further, and still ends at a line start.
    let (tiny, _) = sAll(mu, "needle", bytes: 10)
    check(tiny == one, "search: parts smaller than a line")

    // The limit: the message that reaches it is given whole.
    let lu = sWrite((0..<50).map { sSay("a\($0)", $0, "x x x") })
    defer { try? FileManager.default.removeItem(at: lu) }
    if let (lh, ld) = ChatSearch.run(lu, q: "x", limit: 10) {
        check(ld.capped && ld.hits == 12 && lh.count == 4, "search: limit stops the search: \(ld)")
    } else { check(false, "search: limit read") }

    // Codex rows are named by their line's offset.
    let l1 = line(["timestamp": "2026-11-03T01:40:00.000Z", "type": "response_item", "payload": ["type": "message", "role": "user", "content": [["type": "input_text", "text": "find the bug"]]]])
    let l2 = line(["timestamp": "2026-11-03T01:40:05.000Z", "type": "response_item", "payload": ["type": "message", "role": "assistant", "content": [["type": "output_text", "text": "The bug is fixed."]]]])
    let cu = sWrite([l1, l2])
    defer { try? FileManager.default.removeItem(at: cu) }
    let (ch, _) = sAll(cu, "bug", bytes: 1 << 20)
    let at = l1.utf8.count + 1
    check(ch.count == 2 && ch[0].row.hasPrefix("cx@\(at)") && ch[0].line == UInt64(at), "search: codex rows have line ids: \(ch.map(\.row))")

    // A floor (a remote mirror's loaded part): nothing before it is read.
    let (fh, fd) = ChatSearch.run(u, q: "parser", floor: starts[4]) ?? ([], ChatSearch.Done(before: 9, size: 0, hits: 0, capped: false))
    check(fh.map(\.row) == ["u2-0", "a3-0"] && fd.before == 0, "search: the floor stops the read: \(fh.map(\.row))")

    // The find bar's state (find.js).
    func hit(_ row: String, _ at: [[Int]]) -> ChatSearch.Hit {
        ChatSearch.Hit(row: row, user: false, ts: nil, line: 0, upto: 0, at: at.map { ChatSearch.Span($0[0], $0[1]) })
    }
    var s = FindState("  fix  ", gen: 1)
    check(s.q == "fix" && s.next == .some(nil) && s.label.count == "" && s.label.searching == "Searching… 0%", "find: a new search reads from the end")
    check(s.apply(([hit("r3", [[0, 3], [5, 8]]), hit("r2", [[1, 4]])], ChatSearch.Done(before: 500, size: 1000, hits: 3, capped: false)), from: nil) == 3, "find: a part's matches")
    check(s.matches.map(\.row) == ["r3", "r3", "r2"] && s.matches[0].start == 5, "find: newest first, the last match in a message first")
    check(s.label.count == "1 / 3" && s.label.searching == "Searching… 50%", "find: while searching the newest is 1: \(s.label)")
    check(s.apply(([hit("zz", [[0, 1]])], ChatSearch.Done(before: 1, size: 1000, hits: 1, capped: false)), from: 999) == 0, "find: a part for another place is dropped")
    s.step(1); s.step(1); s.step(1)
    check(s.cur == 2, "find: while searching, older stops at the oldest found")
    s.step(-1); s.step(-1); s.step(-1)
    check(s.cur == 0, "find: newer stops at the newest")
    s.apply(([hit("r1", [[2, 5]])], ChatSearch.Done(before: 0, size: 1000, hits: 1, capped: false)), from: 500)
    check(!s.more && s.next == nil && s.label.count == "4 / 4" && s.label.searching == "", "find: done, counted from the top: \(s.label)")
    s.step(-1)
    check(s.cur == 3 && s.label.count == "1 / 4", "find: done, newer from the newest wraps to the oldest")
    s.step(1)
    check(s.cur == 0, "find: done, older from the oldest wraps to the newest")
    let mk = s.marks("r3")
    check(mk.count == 2 && mk.contains { $0.start == 5 && $0.current } && mk.contains { $0.start == 0 && !$0.current }, "find: marks of a row")
    check(s.marks("nope").isEmpty, "find: no marks for another row")
    var none = FindState("zzz")
    none.apply(([], ChatSearch.Done(before: 0, size: 10, hits: 0, capped: false)), from: nil)
    check(none.label.count == "No results", "find: no results")
    var bad = FindState("zzz")
    bad.apply(nil, from: nil)
    check(bad.label.count == "Search failed" && bad.next == nil, "find: a failed read")
    check(FindState("   ").next == nil && FindState("  ").label.count == "", "find: an empty query reads nothing")
    var cap = FindState("x")
    cap.apply(((0..<200).map { hit("m\($0)", [[0, 1], [2, 3], [4, 5]]) }, ChatSearch.Done(before: 7, size: 10, hits: 600, capped: true)), from: nil)
    check(cap.matches.count == ChatSearch.limit && cap.capped && !cap.more && cap.label.count == "1 / 500+", "find: 500 at most: \(cap.label)")
    cap.step(-1)
    check(cap.cur == 499 && cap.label.count == "500 / 500+", "find: capped, counted from the newest")
}

// The jump window (HerdrKit/ChatPage.swift): the helper's feed --before / --after (tests/feed.rs) and the mod's
// feedstate.js window.
func checksChatPage() {
    var many: [String] = []
    for i in 0..<300 {
        many.append(sUser("u\(i)", i % 600, "step \(i) needle"))
        many.append(sTool("t\(i)", i % 600, "c\(i)", "ls"))
        many.append(sResult("r\(i)", i % 600, "c\(i)", "needle in a result"))
        many.append(sSay("a\(i)", i % 600, "done \(i)"))
    }
    let u = sWrite(many)
    defer { try? FileManager.default.removeItem(at: u) }
    var starts: [UInt64] = [], a: UInt64 = 0
    for l in many { starts.append(a); a += UInt64(l.utf8.count) + 1 }
    var all = ConversationParser()
    for (l, o) in zip(many, starts) { all.feed(line: l, offset: o) }
    let full = all.items()
    // Every hit: the page that ends with it holds its row, last.
    let (hits, _) = sAll(u, "needle", bytes: 4096)
    let found = hits.filter { h in
        guard let p = ChatPage.older(u, before: h.upto, bytes: 4096) else { return false }
        return p.items.contains { $0.id == h.row } && p.start <= h.line && starts.contains(p.start)
    }
    check(hits.count == 300 && found.count == hits.count, "page: the page before a hit's upto holds its row (\(found.count)/\(hits.count))")
    // A page reads whole lines only, from a line start, and parses as the full log does (results matched).
    if let p = ChatPage.older(u, before: starts[400], bytes: 3000) {
        let want = full.filter { f in p.items.contains { $0.id == f.id } }
        check(!p.items.isEmpty && starts.contains(p.start) && p.items.map(\.id) == want.map(\.id), "page: whole lines, same rows as the full parse")
    } else { check(false, "page: read") }
    check(ChatPage.older(URL(fileURLWithPath: "/nonexistent/x.jsonl"), before: 10) == nil, "page: no file, nil")
    check(ChatPage.older(u, before: 0)?.items.isEmpty == true, "page: nothing before the start")

    // The window: open on a hit, read on down until it meets the tail; older on top until the start.
    let tail = starts[1000]
    guard let h = hits.first(where: { $0.row == "u100-0" }), let first = ChatPage.older(u, before: h.upto, bytes: 3000),
          var w = ChatWindow(first, upto: h.upto) else { check(false, "window: open"); return }
    check(w.items.last?.id == "u100-0" && w.end == h.upto && w.olderFrom == w.start && !w.joins(tail: tail), "window: opens on the hit, ends there")
    var steps = 0
    while !w.joins(tail: tail), steps < 1000 {
        guard let n = ChatPage.newer(u, from: w.end, until: tail, bytes: 3000) else { break }
        let before = w.end
        w.applyNewer(n, after: before); steps += 1
        if w.stuck { break }
    }
    check(w.joins(tail: tail) && w.end == tail && !w.stuck && steps > 2, "window: newer parts reach the tail (\(steps) reads)")
    var olderSteps = 0
    while let from = w.olderFrom, olderSteps < 1000, let p = ChatPage.older(u, before: from, bytes: 3000) { w.applyOlder(p, before: from); olderSteps += 1 }
    // Messages: all of them, once, in log order (a tool call whose result is in the next part shows as running there, as in the helper).
    func texts(_ a: [ConversationItem]) -> [String] { a.filter { ChatSearch.text($0) != nil }.map(\.id) }
    check(w.start == 0 && Set(w.items.map(\.id)).count == w.items.count && texts(w.items) == texts(SessionLog.parse(lines: Array(many[..<1000]))),
          "window: older parts to the start, messages unique and in log order (\(w.items.count))")
    // A part for another place changes nothing.
    var x = ChatWindow(first, upto: h.upto)!
    check(x.applyOlder(ChatPage.Older(items: full, start: 0), before: 7) == 0 && x.applyNewer(ChatPage.Newer(items: full, end: a, more: false), after: 7) == 0 && x == ChatWindow(first, upto: h.upto)!,
          "window: a page for another place is dropped")
    let same = x.end
    x.applyNewer(ChatPage.Newer(items: [], end: same, more: true), after: same)
    check(x.stuck, "window: a read that moves nothing is not asked again")
    check(ChatWindow(ChatPage.Older(items: [], start: 0), upto: 10) == nil, "window: nothing to show, no window")

    // Newer stops at until; a line still being written is not read.
    let open = sWrite([sUser("p1", 0, "one"), sUser("p2", 1, "two")])
    defer { try? FileManager.default.removeItem(at: open) }
    if let fh = try? FileHandle(forWritingTo: open) { fh.seekToEndOfFile(); fh.write(Data(#"{"type":"user","uuid":"p3""#.utf8)); try? fh.close() }
    let n = ChatPage.newer(open, from: 0, until: nil)
    check(n?.items.map(\.id) == ["p1-0", "p2-0"] && n?.more == true, "page: newer reads whole lines only: \(n.map { "\($0.items.map(\.id)) \($0.end)" } ?? "nil")")
    let l1 = UInt64(sUser("p1", 0, "one").utf8.count + 1)
    check(ChatPage.newer(open, from: 0, until: l1)?.items.map(\.id) == ["p1-0"], "page: newer stops at until")

    // Codex: rows named by their line's offset are the same in a page as in the tail.
    var cx: [String] = []
    for i in 0..<60 {
        cx.append(line(["timestamp": "2026-11-03T01:40:00.000Z", "type": "response_item", "payload": ["type": "message", "role": "user", "content": [["type": "input_text", "text": "bug \(i)"]]]]))
        cx.append(line(["timestamp": "2026-11-03T01:40:05.000Z", "type": "response_item", "payload": ["type": "message", "role": "assistant", "content": [["type": "output_text", "text": "fixed \(i)"]]]]))
    }
    let cu = sWrite(cx)
    defer { try? FileManager.default.removeItem(at: cu) }
    let (ch, _) = sAll(cu, "bug 7", bytes: 1 << 20)
    let cOK = ch.allSatisfy { h in ChatPage.older(cu, before: h.upto, bytes: 500)?.items.contains { $0.id == h.row } == true }
    check(ch.count == 1 && cOK, "page: codex rows keep their ids in a page (\(ch.map(\.row)))")

    // pi (a whole-read kind): entry ids, the same from a page that starts mid-log.
    var pi = [#"{"type":"session","version":3,"id":"s1","timestamp":"2026-11-10T07:00:00.000Z","cwd":"/w"}"#]
    var parent = "null"
    for i in 0..<80 {
        let role = i % 2 == 0 ? "user" : "assistant"
        pi.append(#"{"type":"message","id":"e\#(i)","parentId":\#(parent),"timestamp":"2026-11-10T07:00:00.000Z","message":{"role":"\#(role)","content":[{"type":"text","text":"pi needle \#(i)"}],"timestamp":1}}"#)
        parent = "\"e\(i)\""
    }
    let pu = sWrite(pi)
    defer { try? FileManager.default.removeItem(at: pu) }
    let (ph, _) = sAll(pu, "needle 1", bytes: 1 << 20, whole: true)
    let pOK = ph.allSatisfy { h in ChatPage.older(pu, before: h.upto, bytes: 800)?.items.contains { $0.id == h.row } == true }
    check(ph.count >= 5 && pOK, "page: pi rows keep their ids in a page that starts mid-log (\(ph.count))")
}
