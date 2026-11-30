import AppKit
import HerdrKit
import SwiftUI

/// `--snapshot-find <dir>`: the chat's find bar over a tab, offscreen, light and dark. Synthetic only: the preview tree's
/// agent and its preview chat, searched in memory (the log reads are checked in HerdrKitChecks). No key is sent to any
/// session; no settings file of the owner is read or written.
extension SnapshotRunner {
    static func runFind(dir: String) {
        Task { @MainActor in await find(dir: dir) }
    }

    /// The preview chat's text hits, newest first, in one part (as `ChatSearch.run` gives them).
    nonisolated static func memorySearch(_ items: [ConversationItem]) -> @Sendable (FindModel.Source, String, UInt64?) -> ([ChatSearch.Hit], ChatSearch.Done)? {
        { _, q, _ in
            var hits: [ChatSearch.Hit] = [], n = 0
            for it in items.reversed() {
                guard let (t, user) = ChatSearch.text(it) else { continue }
                let at = ChatSearch.find(t, q)
                if at.isEmpty { continue }
                n += at.count
                hits.append(.init(row: it.id, user: user, ts: nil, line: 0, upto: 0, at: at))
            }
            return (hits, .init(before: 0, size: 1, hits: n, capped: false))
        }
    }

    @MainActor private static func find(dir: String) async {
        try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
        var failures = 0
        func step(_ n: String, _ ok: Bool) { if !ok { failures += 1 }; print("snapshot-find: \(n) \(ok ? "ok" : "FAIL")") }
        defer { print("snapshot-find: \(failures == 0 ? "PASS" : "FAIL x\(failures)"), written to \(dir)"); exit(failures == 0 ? 0 : 1) }

        let model = AppModel(store: .previewWithSessions)
        guard let ws = model.store.workspaces.first(where: { $0.tabs.contains { !$0.isSplit && $0.panes.first?.agent != nil } }),
              let tab = ws.tabs.first(where: { !$0.isSplit && $0.panes.first?.agent != nil }), let pane = tab.panes.first else {
            step("a one-pane agent tab in the preview tree", false); return
        }
        model.select(tab: tab, in: ws)
        let f = model.find
        let chat = model.store.conversation(for: pane.agent?.sessionId)
        f.search = memorySearch(chat)
        let size = NSSize(width: 1020, height: 768)
        FindProbe.on = true; ResourcesProbe.on = true
        defer { FindProbe.on = false; ResourcesProbe.on = false }
        func shot(_ name: String, dark: Bool, size: NSSize = size, waits: Int = 8, inspect: () -> Void = {}) async -> (bar: CGRect, panel: CGRect, window: CGRect, later: CGRect) {
            FindProbe.bar = .zero; ResourcesProbe.panel = .zero; FindProbe.window = .zero; FindProbe.later = .zero
            let (win, host) = ContentTests.offscreen(ZStack { WindowSurface(glass: .off); TabScreen() }
                .environment(model).environment(\.flatGlass, true).environment(\.colorScheme, dark ? .dark : .light), size)
            win.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
            for _ in 0..<waits { try? await Task.sleep(for: .milliseconds(150)); host.layoutSubtreeIfNeeded(); host.displayIfNeeded() }
            let away = !NSScreen.screens.contains { $0.frame.intersects(win.frame) }
            if let rep = host.bitmapImageRepForCachingDisplay(in: host.bounds) {
                host.cacheDisplay(in: host.bounds, to: rep)
                try? rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: "\(dir)/\(name).png"))
            }
            step("\(name): offscreen, picture written", away && FileManager.default.fileExists(atPath: "\(dir)/\(name).png"))
            inspect()
            let got = (FindProbe.bar, ResourcesProbe.panel, FindProbe.window, FindProbe.later)
            // Gone for good: a hidden host left alive would still run its tasks (a jump window reopened) and its probes.
            win.orderOut(nil)
            win.contentView = nil
            return got
        }
        func settle() async { try? await Task.sleep(for: .milliseconds(450)) }

        // Closed: no bar; ⌘G does nothing to a closed bar's state.
        let closed = await shot("find-closed", dark: false)
        step("closed: no bar", closed.bar == .zero && !f.open)
        // ⌘F: the bar at the top of the Resources column; with the panel open, the panel starts under it.
        model.toggleResources()
        let top = await shot("find-resources", dark: false).panel.minY
        model.openFind()
        step("⌘F opens the bar for the agent on screen", f.open && f.pane == pane.id && !f.remote)
        model.findTyped("a")
        step("typing does not search at once (a pause first)", f.state == nil && f.dirty)
        await settle()
        let l = f.state?.label
        let total = f.state?.matches.count ?? 0
        step("after the pause: all found, counted from the top, the newest shown (\(l.map { "\($0.count)|\($0.searching)" } ?? "nil"), \(total))",
             total >= 2 && l?.count == "\(total) / \(total)" && l?.searching == "" && f.show?.row == f.state?.current?.row)
        for dark in [false, true] {
            let o = await shot("find-\(dark ? "dark" : "light")", dark: dark)
            step("\(dark ? "dark" : "light"): the bar is 320 wide, 12 from the right and the top (\(o.bar))",
                 abs(o.bar.width - 320) < 0.5 && abs(size.width - o.bar.maxX - 12) < 0.5 && abs(o.bar.minY - top) < 0.5 && abs(o.bar.height - FindModel.height) < 0.5)
            step("\(dark ? "dark" : "light"): Resources starts 12 under the bar (\(o.panel))", abs(o.panel.minY - o.bar.maxY - 12) < 0.5 && abs(o.panel.maxX - o.bar.maxX) < 0.5)
        }
        // Keys in the field: Return / ↑ older, ⇧Return / ↓ newer (stops at the ends while searching; wraps when done).
        guard let field = FindProbe.field, let del = field.delegate else { step("the field is drawn", false); return }
        let tv = NSTextView()
        tv.string = f.query   // the field editor holds the field's text
        func key(_ sel: Selector) -> Bool { del.control?(field, textView: tv, doCommandBy: sel) ?? false }
        let first = f.state?.current
        step("↑ goes to the older match", key(#selector(NSResponder.moveUp(_:))) && f.state?.label.count == "\(total - 1) / \(total)" && f.show?.row == f.state?.current?.row)
        step("↓ back to the newer one", key(#selector(NSResponder.moveDown(_:))) && f.state?.current == first)
        step("↓ at the newest wraps to the oldest (the search is done)", key(#selector(NSResponder.moveDown(_:))) && f.state?.label.count == "1 / \(total)")
        model.findStep(1)
        step("⌘G (older) from the oldest wraps to the newest", f.state?.current == first)
        step("Return: older", key(#selector(NSResponder.insertNewline(_:))) && f.state?.label.count == "\(total - 1) / \(total)")
        // A match not loaded (findbar.js show): the part of the log that ends with it opens as a jump window, a bar on top
        // with "Back to newest", "Show later messages" at its end. Synthetic rows; the log reads are injected.
        func say(_ id: String, _ user: Bool, _ text: String) -> String {
            let msg: [String: Any] = user ? ["role": "user", "content": text] : ["role": "assistant", "content": [["type": "text", "text": text]]]
            let o: [String: Any] = ["type": user ? "user" : "assistant", "uuid": id, "timestamp": "2026-01-02T10:00:00Z", "message": msg]
            return String(data: (try? JSONSerialization.data(withJSONObject: o)) ?? Data(), encoding: .utf8) ?? ""
        }
        let old = SessionLog.parse(lines: (0..<6).map { say("old\($0)", $0 % 2 == 0, "an old message, part \($0)") })
        let later = SessionLog.parse(lines: (6..<8).map { say("old\($0)", $0 % 2 == 0, "a later message, part \($0)") })
        let fake = URL(fileURLWithPath: "/nonexistent/synthetic.jsonl")
        f.logURL = { _ in fake }
        f.older = { _, before in before == 600 ? ChatPage.Older(items: old, start: 100) : ChatPage.Older(items: [], start: 0) }
        f.newer = { _, from, _ in ChatPage.Newer(items: from == 600 ? later : [], end: 900, more: false) }
        let base = memorySearch(chat)
        f.search = { s, q, b in
            guard var (hits, done) = base(s, q, b) else { return nil }
            let at = ChatSearch.find("an old message, part 5", q)
            if !at.isEmpty { hits.append(.init(row: "old5-0", user: false, ts: nil, line: 500, upto: 600, at: at)); done.hits += at.count }
            return (hits, done)
        }
        model.findTyped("e")
        await settle()
        let all = f.state?.matches.count ?? 0
        model.findStep(-1)
        step("the oldest match is the one not loaded (\(f.show?.row ?? "nil"), \(all))", f.show?.row == "old5-0" && f.show?.upto == 600 && all >= 2)
        let jw = await shot("find-window", dark: false)
        step("a jump window opens on it (\(f.win?.w.items.count ?? 0) rows)", f.win?.pane == pane.id && f.win?.w.items.last?.id == "old5-0" && model.findWindow(pane) != nil)
        step("the window bar at the chat's top, left of the find bar (\(jw.window))", jw.window.height > 20 && jw.window.maxX <= jw.bar.minX && jw.window.minY < jw.bar.maxY)
        step("Show later messages at the window's end (\(jw.later))", jw.later.height > 10)
        _ = await shot("find-window-dark", dark: true)
        _ = await model.findWindowNewer(pane)
        step("Show later messages: the next part goes under", f.win?.w.items.last?.id == "old7-0" && f.win?.w.stuck == false)
        _ = await model.findWindowNewer(pane)
        let st = await shot("find-window-end", dark: false)
        step("no more after it: the button goes (\(st.later))", f.win?.w.stuck == true && st.later == .zero && st.window != .zero)
        model.findStep(1)
        let back = await shot("find-window-loaded", dark: false)
        step("a step to a loaded match closes the window", f.win == nil && back.window == .zero && f.show?.row != "old5-0")
        model.findStep(-1)
        _ = await shot("find-window-again", dark: false)
        step("the window opens again", f.win != nil)
        let nw = await shot("find-window-narrow", dark: false, size: NSSize(width: 640, height: 600))
        step("narrow: the window bar beside the find bar, whole (\(nw.window) | \(nw.bar))", nw.window.width > 150 && nw.window.maxX <= nw.bar.minX + 0.5 && nw.window.minX >= 0)
        f.closeWindow()
        let bn = await shot("find-window-back", dark: false)
        step("Back to newest: the pane's own rows again", f.win == nil && bn.window == .zero && f.open)
        model.findStep(1); model.findStep(-1)
        _ = await shot("find-window-esc", dark: false)
        let wasWin = f.win != nil
        tv.string = f.query
        step("Esc in a window: the bar and the window go", wasWin && key(#selector(NSResponder.cancelOperation(_:))) && !f.open && f.win == nil)
        let ew = await shot("find-window-closed", dark: false)
        step("after Esc: no window bar", ew.window == .zero)
        model.openFind()
        // A match deep in a tall, folded reply: the reply shown whole, the mark painted and scrolled into view.
        let tall = "Start of a long reply.\n\n" + (0..<80).map { "Paragraph \($0) of a long reply." }.joined(separator: "\n\n") + "\n\nThe **needle** is here."
        let deep = SessionLog.parse(lines: [say("q0", true, "a question"), say("tall", false, tall), say("q1", true, "next"), say("end", false, "short")])
        f.older = { _, before in before == 700 ? ChatPage.Older(items: deep, start: 100) : ChatPage.Older(items: [], start: 0) }
        f.search = { s, q, b in
            guard var (hits, done) = base(s, q, b) else { return nil }
            let at = ChatSearch.find(tall, q)
            if !at.isEmpty { hits.append(.init(row: "tall-0", user: false, ts: nil, line: 600, upto: 700, at: at)); done.hits += at.count }
            return (hits, done)
        }
        model.findTyped("needle")
        await settle()
        var painted = "", inView = false, markRect = CGRect.zero
        _ = await shot("find-mark", dark: false, waits: 20) {
            guard let v = MessageTextView.withCurrentMark, let r = v.currentMark, let rect = v.currentMarkRect(), let sv = v.enclosingScrollView else { return }
            painted = (v.string as NSString).substring(with: r)
            markRect = v.convert(rect, to: nil)
            inView = sv.convert(sv.bounds, to: nil).contains(markRect)
        }
        step("the match in the tall reply is marked (\(f.show?.row ?? "nil"), \"\(painted)\")", f.show?.row == "tall-0" && painted == "needle")
        step("the mark is in view (\(markRect))", inView)
        tv.string = f.query
        _ = key(#selector(NSResponder.cancelOperation(_:)))
        var left = true
        _ = await shot("find-mark-closed", dark: false) { left = MessageTextView.withCurrentMark != nil }
        step("Esc: no mark left", !left && !f.open)
        model.openFind()
        // A text with no match.
        model.findTyped("zzqq")
        await settle()
        step("no match: No results", f.state?.label.count == "No results")
        // Esc: the bar goes, the panel back to its place, the chat back (restore token for this pane).
        let tok = f.restore?.token ?? 0
        step("Esc closes the bar", key(#selector(NSResponder.cancelOperation(_:))) && !f.open && f.state == nil && f.restore?.pane == pane.id && f.restore?.token == tok + 1)
        let after = await shot("find-after-close", dark: false)
        step("closed again: no bar, the panel at the top again (\(after.panel))", after.bar == .zero && abs(after.panel.minY - top) < 0.5)
        // A remote agent: the note; the panel starts under the note too.
        f.open(pane: pane.id, remote: true) {}
        let rem = await shot("find-remote", dark: false)
        step("remote: the note shows, the panel under it (\(rem.panel.minY) vs bar \(rem.bar.maxY))", f.remote && rem.panel.minY >= rem.bar.maxY + 12 + 17)
        f.drop()
        // A narrow window: the bar over the drawer, within the window.
        model.openFind()
        let narrow = NSSize(width: 640, height: 600)
        let n = await shot("find-narrow", dark: false, size: narrow)
        step("narrow: the bar in the window (\(n.bar))", n.bar.width > 150 && n.bar.maxX <= narrow.width && n.bar.minX >= 0 && n.panel.minY >= n.bar.maxY)
        // Another screen: the bar goes.
        model.screen = .overview
        _ = await shot("find-overview", dark: false)
        model.screen = .tab
        step("another screen drops the bar", !f.open)
    }
}
