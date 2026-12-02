import AppKit
import HerdrKit
import SwiftUI

/// `--snapshot-viewer <dir>`: the picture viewer (C2) over a tab, offscreen. Synthetic only: a log written to a temp
/// folder with three solid pictures, and the preview tree's agent tab under it. No key is sent to any session.
extension SnapshotRunner {
    static func runViewer(dir: String) {
        Task { @MainActor in await viewer(dir: dir) }
    }

    @MainActor private static func viewer(dir: String) async {
        try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
        var failures = 0
        func step(_ n: String, _ ok: Bool) { if !ok { failures += 1 }; print("snapshot-viewer: \(n) \(ok ? "ok" : "FAIL")") }
        defer { print("snapshot-viewer: \(failures == 0 ? "PASS" : "FAIL x\(failures)"), written to \(dir)"); exit(failures == 0 ? 0 : 1) }

        func solid(_ w: Int, _ h: Int, _ c: NSColor) -> Data {
            let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: w, pixelsHigh: h, bitsPerSample: 8, samplesPerPixel: 4,
                                       hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
            c.setFill(); NSRect(x: 0, y: 0, width: w, height: h).fill()
            NSGraphicsContext.restoreGraphicsState()
            return rep.representation(using: .png, properties: [:])!
        }
        func image(_ d: Data) -> [String: Any] { ["type": "image", "source": ["type": "base64", "media_type": "image/png", "data": d.base64EncodedString()]] }
        let tmp = URL(fileURLWithPath: NSTemporaryDirectory() + "viewer-\(UUID().uuidString)")
        try? FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tmp) }
        let file = tmp.appendingPathComponent("s.jsonl")
        let line: [String: Any] = ["type": "user", "uuid": "u1", "message": ["role": "user", "content": [
            ["type": "text", "text": "Three pictures"], image(solid(400, 200, .red)), image(solid(300, 300, .green)), image(solid(200, 400, .blue))]]]
        try? (JSONSerialization.data(withJSONObject: line) + Data("\n".utf8)).write(to: file)
        let log = SessionLog(sessionId: file.path)
        var it = log.snapshots(pollInterval: .milliseconds(20)).makeAsyncIterator()
        var items: [ConversationItem] = []
        for _ in 0..<20 where items.isEmpty { if let s = await it.next(), s.load == .ready { items = s.items } }
        let refs = items.flatMap(\.images)
        step("the log has three pictures (\(refs.count))", refs.count == 3)
        guard refs.count == 3, let url = log.url else { return }

        let model = AppModel(store: .previewWithSessions)
        guard let ws = model.store.workspaces.first(where: { $0.tabs.contains { !$0.isSplit && $0.panes.first?.agent != nil } }),
              let tab = ws.tabs.first(where: { !$0.isSplit && $0.panes.first?.agent != nil }) else {
            step("a one-pane agent tab in the preview tree", false); return
        }
        model.select(tab: tab, in: ws)
        let size = NSSize(width: 1020, height: 768)
        FindProbe.on = true
        defer { FindProbe.on = false }
        let keepRead = PictureViewer.read
        defer { PictureViewer.read = keepRead }

        func host(dark: Bool) -> (NSWindow, NSView) {
            let (win, host) = ContentTests.offscreen(ViewerTestHost().environment(model).environment(\.flatGlass, true)
                .environment(\.colorScheme, dark ? .dark : .light), size)
            win.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
            return (win, host)
        }
        func pump(_ n: Int = 4) async { for _ in 0..<n { try? await Task.sleep(for: .milliseconds(120)) } }
        func centre(_ win: NSWindow, _ name: String) -> NSColor? {
            let path = "\(dir)/\(name).png"
            ContentTests.capture(win, to: path)
            guard let rep = NSImage(contentsOfFile: path).flatMap({ $0.representations.first as? NSBitmapImageRep }) else { return nil }
            return rep.colorAt(x: rep.pixelsWide / 2, y: rep.pixelsHigh / 2)?.usingColorSpace(.deviceRGB)
        }
        func isColor(_ c: NSColor?, r: Bool, g: Bool, b: Bool) -> Bool {
            guard let c else { return false }
            return (c.redComponent > 0.6) == r && (c.greenComponent > 0.6) == g && (c.blueComponent > 0.6) == b
        }
        func key(_ win: NSWindow, _ ch: String, _ code: UInt16) {
            for t in [NSEvent.EventType.keyDown, .keyUp] {
                if let e = NSEvent.keyEvent(with: t, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: win.windowNumber,
                                            context: nil, characters: ch, charactersIgnoringModifiers: ch, isARepeat: false, keyCode: code) { win.sendEvent(e) }
            }
        }
        func gone(_ win: NSWindow) { win.orderOut(nil); win.contentView = nil }

        // Opened on the second picture: "2 / 3", the green picture in the middle; ← → move and stop at the ends.
        for dark in [false, true] {
            PictureCache.shared.removeAll()
            let (win, _) = host(dark: dark)
            model.openPictures(url, refs, 1)
            await pump()
            let c = centre(win, "viewer-\(dark ? "dark" : "light")")
            step("\(dark ? "dark" : "light"): opens on 2 / 3 (\(model.viewer?.state.counter ?? "nil")), green in the middle", model.viewer?.state.counter == "2 / 3" && isColor(c, r: false, g: true, b: false))
            if !dark {
                step("the viewer has the keyboard", win.firstResponder is ViewerKeys.KeyView)
                key(win, "\u{F702}", 123); await pump(3)
                step("← goes to 1 / 3, red", model.viewer?.state.counter == "1 / 3" && isColor(centre(win, "viewer-first"), r: true, g: false, b: false))
                key(win, "\u{F702}", 123); await pump(1)
                step("← at the first stays", model.viewer?.state.i == 0)
                key(win, "\u{F703}", 124); key(win, "\u{F703}", 124); await pump(3)
                step("→ → goes to 3 / 3, blue", model.viewer?.state.counter == "3 / 3" && isColor(centre(win, "viewer-last"), r: false, g: false, b: true))
                key(win, "\u{F703}", 124); await pump(1)
                step("→ at the last stays", model.viewer?.state.i == 2)
                key(win, "\u{1b}", 53); await pump(1)
                step("Esc closes", model.viewer == nil)
                // Clicks (scrim closes, picture stays) are not checked here: a SwiftUI tap needs a key window, and making one
                // would take the owner's focus.
            }
            model.closeViewer()
            gone(win)
        }

        // States: "Loading…" while the read is out, "Picture not available" when it fails.
        do {
            var held: CheckedContinuation<NSImage?, Never>?
            PictureViewer.read = { _, _ in await withCheckedContinuation { held = $0 } }
            let (win, _) = host(dark: false)
            model.openPictures(url, refs, 0); await pump()
            ContentTests.capture(win, to: "\(dir)/viewer-loading.png")
            if case .loading = model.viewer?.state.shown { step("Loading while the read is out", true) } else { step("Loading while the read is out", false) }
            PictureViewer.read = { _, _ in nil }
            held?.resume(returning: nil); held = nil
            _ = await CheckWait.until { if case .failed = model.viewer?.state.shown { true } else { false } }
            await pump(2)
            ContentTests.capture(win, to: "\(dir)/viewer-failed.png")
            if case .failed = model.viewer?.state.shown { step("Picture not available when the read fails", true) } else { step("Picture not available when the read fails", false) }
            model.closeViewer()
            gone(win)
            PictureViewer.read = keepRead
        }

        // Over the find bar: Esc closes the viewer only; the field gets the keyboard back, and the next Esc closes find.
        do {
            let (win, _) = host(dark: false)
            model.openFind(); await pump()
            guard let field = FindProbe.field else { step("the find field is drawn", false); gone(win); return }
            win.makeFirstResponder(field); await pump(1)
            model.openPictures(url, refs, 0); await pump()
            step("the viewer takes the keyboard from the field", win.firstResponder is ViewerKeys.KeyView)
            key(win, "\u{1b}", 53); await pump(2)
            let r = win.firstResponder
            let back = r === field || ((r as? NSTextView)?.delegate as? NSTextField) === field
            step("Esc closes the viewer, find stays open (\(model.find.open))", model.viewer == nil && model.find.open)
            step("the field has the keyboard again", back)
            key(win, "\u{1b}", 53); await pump(2)
            step("the next Esc closes find", !model.find.open)
            gone(win)
        }

        // Another tab or screen closes the viewer.
        model.openPictures(url, refs, 0)
        model.screen = .inbox
        step("another screen closes the viewer", model.viewer == nil)
        model.screen = .tab
    }
}

/// The tab with the viewer over it, wired as RootView wires them.
private struct ViewerTestHost: View {
    @Environment(AppModel.self) private var model
    var body: some View {
        ZStack { WindowSurface(glass: .off); TabScreen() }
            .environment(\.openPictures, { model.openPictures($0, $1, $2) })
            .overlay { if let v = model.viewer { PictureViewerView(viewer: v, step: { model.viewerStep($0) }, close: { model.closeViewer() }) } }
    }
}
