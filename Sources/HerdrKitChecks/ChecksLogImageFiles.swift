import Foundation
@testable import HerdrKit

// Pictures Grok Build and agy keep (LogImage, as the helper's tests/parser.rs and the mod's picture.rs): Grok's owner
// picture is an image chunk in the log; agy's are files beside its log, read only from the log's own folder.

private func fbe32(_ v: Int) -> [UInt8] { [UInt8(v >> 24 & 0xff), UInt8(v >> 16 & 0xff), UInt8(v >> 8 & 0xff), UInt8(v & 0xff)] }
private func fpng(_ w: Int, _ h: Int) -> Data {
    var b: [UInt8] = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]
    b += fbe32(13); b += Array("IHDR".utf8); b += fbe32(w); b += fbe32(h); b += [8, 6, 0, 0, 0]; b += fbe32(0)
    return Data(b)
}
private func fline(_ o: [String: Any]) -> String {
    String(decoding: try! JSONSerialization.data(withJSONObject: o, options: [.sortedKeys, .withoutEscapingSlashes]), as: UTF8.self)
}

func checksLogImageFiles() throws {
    // Grok Build: the owner's picture is its own user_message_chunk, before or after the text.
    func gk(_ n: Int, _ u: [String: Any]) -> String {
        fline(["timestamp": 1, "method": "session/update", "params": ["sessionId": "s", "update": u, "_meta": ["eventId": "e\(n)"]]])
    }
    let shot = fpng(30, 20).base64EncodedString()
    let pic = { (n: Int) in gk(n, ["sessionUpdate": "user_message_chunk", "content": ["type": "image", "data": shot, "mimeType": "image/png", "uri": "file:///x/images/a.png"]]) }
    let text = { (n: Int, k: String, t: String) in gk(n, ["sessionUpdate": k, "content": ["type": "text", "text": t]]) }
    let dir = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("hkfiles-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: dir) }
    for (order, lines) in [("after", [text(1, "user_message_chunk", "Look"), pic(2), text(3, "agent_message_chunk", "Seen.")]),
                           ("before", [pic(1), text(2, "user_message_chunk", "Look"), text(3, "agent_message_chunk", "Seen.")])] {
        var p = ConversationParser()
        var off: UInt64 = 0, at: [UInt64] = []
        for l in lines { at.append(off); p.feed(line: l, offset: off); off += UInt64(l.utf8.count) + 1 }
        let items = p.items()
        let kinds = items.map { i -> String in
            switch i.kind { case .userText(let t): "user:\(t)"; case .assistantText(let t): "asst:\(t)"; default: "other" }
        }
        let picAt = order == "after" ? at[1] : at[0]
        let refs = items.filter { if case .userText = $0.kind { true } else { false } }.flatMap(\.images)
        check(kinds == ["user:Look", "asst:Seen."] && refs.count == 1 && refs[0].offset == picAt && refs[0].width == 30 && refs[0].height == 20,
              "grok images: on the prompt, picture \(order) the text \(kinds) \(refs)")
        let log = dir.appendingPathComponent("grok-\(order).jsonl")
        try Data((lines.joined(separator: "\n") + "\n").utf8).write(to: log)
        check(refs.first.flatMap { LogImage.read($0, from: log) } == fpng(30, 20), "grok images: read back from the line (\(order))")
    }
    // A picture in an agent chunk with nothing open is not shown.
    var pa = ConversationParser()
    pa.feed(line: gk(1, ["sessionUpdate": "agent_message_chunk", "content": ["type": "image", "data": shot]]), offset: 0)
    check(pa.items().isEmpty, "grok images: an agent picture alone is dropped")

    // file:// URLs.
    check(LogImage.fileURLPath("file:///a/b%20c.png") == "/a/b c.png", "file url: percent-decoded")
    check(LogImage.fileURLPath("file://localhost/a.png") == "/a.png", "file url: localhost")
    check(LogImage.fileURLPath("file://host/a.png") == nil && LogImage.fileURLPath("http:///a.png") == nil, "file url: other host or scheme")
    check(LogImage.fileURLPath("file:///a/../b.png") == nil, "file url: no ..")
    check(LogImage.fileURLPath("file:///a%+F") == nil && LogImage.fileURLPath("file:///a%2") == nil && LogImage.fileURLPath("file:///a%zz") == nil, "file url: bad escapes")
    check(LogImage.fileURLPath("file:///a%FF.png") == nil, "file url: not UTF-8")

    // agy: a result step's media are files beside the log; a file that cannot be read is left out.
    let agyDir = dir.appendingPathComponent("conv one")
    let media = agyDir.appendingPathComponent("media")
    try FileManager.default.createDirectory(at: media, withIntermediateDirectories: true)
    let shotFile = media.appendingPathComponent("step_2_media_0.png")
    try fpng(64, 32).write(to: shotFile)
    let uri = "file://" + shotFile.path.replacingOccurrences(of: " ", with: "%20")
    let ag = [
        fline(["step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT", "status": "DONE", "content": "<USER_REQUEST>Shot</USER_REQUEST>"]),
        fline(["step_index": 1, "source": "MODEL", "type": "PLANNER_RESPONSE", "status": "DONE", "content": "", "tool_calls": [["name": "read_file", "args": ["AbsolutePath": "/x/s.png"]]]]),
        fline(["step_index": 2, "source": "MODEL", "type": "GENERIC", "status": "DONE", "content": "ok", "media": [
            ["mime_type": "image/png", "uri": uri], ["mime_type": "image/jpeg", "uri": "file:///nonexistent/step_2_media_1.jpg"],
            ["mime_type": "text/plain", "uri": uri]]]),
    ]
    var p = ConversationParser()
    p.fileRoot = agyDir.path
    for l in ag { p.feed(line: l) }
    let imgs = chipCalls(p.items()).first?.images ?? []
    check(imgs.count == 1 && imgs[0].width == 64 && imgs[0].height == 32 && imgs[0].offset == nil
          && imgs[0].file?.hasSuffix("media/step_2_media_0.png") == true, "agy images: step media as file pictures on the call \(imgs)")
    // A result before its call keeps its media.
    var pe = ConversationParser()
    pe.fileRoot = agyDir.path
    for l in [ag[0], ag[2], ag[1]] { pe.feed(line: l) }
    check(chipCalls(pe.items()).first?.images.count == 1, "agy images: an early result keeps its media")
    // A file outside the log's folder is not opened (a log from another machine names its own paths), nor is any file
    // when the folder is not known.
    var po = ConversationParser()
    po.fileRoot = dir.appendingPathComponent("elsewhere").path
    for l in ag { po.feed(line: l) }
    var pn = ConversationParser()
    for l in ag { pn.feed(line: l) }
    check(chipCalls(po.items()).first?.images.isEmpty == true && chipCalls(pn.items()).first?.images.isEmpty == true,
          "agy images: no file outside the log's folder, none without a folder")
    check(LogImage.fileRef(uri: "file://" + media.path.replacingOccurrences(of: " ", with: "%20") + "/../../out.png", index: 0, in: agyDir.path) == nil,
          "agy images: no way out of the folder with ..")

    let agyLog = agyDir.appendingPathComponent("transcript_full.jsonl")
    try Data((ag.joined(separator: "\n") + "\n").utf8).write(to: agyLog)
    if let r = imgs.first {
        check(LogImage.read(r, from: agyLog) == fpng(64, 32), "agy images: read back beside the log")
        // Only from the log's own folder.
        let other = dir.appendingPathComponent("elsewhere/log.jsonl")
        check(LogImage.read(r, from: other) == nil, "agy images: not from another log's folder")
        // A link inside the folder that points out of it is not followed.
        let outside = dir.appendingPathComponent("out.png")
        try fpng(64, 32).write(to: outside)
        let link = media.appendingPathComponent("link.png")
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: outside)
        var lr = r; lr.file = link.path
        check(LogImage.read(lr, from: agyLog) == nil, "agy images: a link out of the folder is not read")
        // A picture with another size at the same path reads nothing; a rewrite gives a new digest.
        let d0 = LogImage.fileRef(uri: uri, index: 0, in: agyDir.path)?.digest
        Thread.sleep(forTimeInterval: 0.01)
        try fpng(65, 32).write(to: shotFile)
        check(LogImage.read(r, from: agyLog) == nil, "agy images: a changed picture reads nothing")
        // The same size written over it: still not the picture the ref was made from.
        try fpng(64, 32).write(to: shotFile)
        check(LogImage.read(r, from: agyLog) == nil, "agy images: another picture of the same size reads nothing")
        let d1 = LogImage.fileRef(uri: uri, index: 0, in: agyDir.path)?.digest
        check(d0 != nil && d1 != nil && d0 != d1, "agy images: a rewrite gives a new digest")
        // Not a plain file: a FIFO is never opened.
        let fifo = media.appendingPathComponent("pipe.png")
        check(mkfifo(fifo.path, 0o600) == 0, "agy images: fifo made")
        check(LogImage.fileRef(uri: "file://" + fifo.path.replacingOccurrences(of: " ", with: "%20"), index: 0, in: agyDir.path) == nil, "agy images: a FIFO is no picture")
        var fr = r; fr.file = fifo.path
        check(LogImage.read(fr, from: agyLog) == nil, "agy images: a FIFO is not read")
    } else { check(false, "agy images: a ref to read") }
}
