import AppKit
import HerdrKit
import SwiftUI

/// The chat's find bar (⌘F), as the mod's findbar.js: a field with "3 / 120", ↑ ↓ and ×, at the top of the Resources
/// column (the panel moves under it). Enter, ⌘G and ↑ go to the older match (up the chat); ⇧Enter, ⇧⌘G and ↓ to the
/// newer one. Esc closes the bar, clears the marks and puts the chat back where it was. The search is
/// `ChatSearch.run`, part after part, newest first; one search's state is `FindState`.
@MainActor @Observable
final class FindModel {
    /// A search starts this long after the last key.
    nonisolated static let typeDelay: Duration = .milliseconds(250)
    nonisolated static let height: CGFloat = 32
    /// The note under the bar for a remote agent (its log is a mirror of the newest part).
    nonisolated static let remoteNote = "Searching the loaded part"

    /// Where one pane's log is read: the file, in one part or newest first, and from which byte.
    struct Source: Sendable { var url: URL?; var whole: Bool; var floor: UInt64 }
    /// A match to show: the pane scrolls to it (each new token).
    struct Show: Equatable { var pane: String; var row: String; var start: Int; var upto: UInt64; var token: Int }
    /// The jump window (the mod's feedstate.js `win`): the rows of a part of the log away from the loaded tail, around a
    /// match that is not loaded. `gen` counts the windows: a read for an earlier one is dropped.
    struct Win: Equatable { var pane: String; var url: URL; var w: ChatWindow; var gen: Int }

    var open = false
    var query = ""
    @ObservationIgnored private(set) var closedOn: Show?
    private(set) var state: FindState?
    /// The pane the bar searches (the Resources pane when the bar opened).
    private(set) var pane: String?
    /// The pane's log is a remote mirror: only the loaded part is searched.
    private(set) var remote = false
    /// Each new value: the field takes the keyboard and selects its text.
    private(set) var focus = 0
    private(set) var show: Show?
    /// Each new value: the pane goes back to where it was when the bar opened (Esc, ×).
    private(set) var restore: (pane: String, token: Int)?
    /// Typed, not searched yet.
    private(set) var dirty = false
    /// The jump window, while one is open.
    var win: Win?
    private var gen = 0
    @ObservationIgnored private var wins = 0
    /// The window's reads (checks put their own).
    /// Checks only: the log a session's rows come from (the preview store has none).
    @ObservationIgnored var logURL: (@MainActor (String?) -> URL?)? = nil
    @ObservationIgnored var older: @Sendable (URL, UInt64) -> ChatPage.Older? = { ChatPage.older($0, before: $1) }
    @ObservationIgnored var newer: @Sendable (URL, UInt64, UInt64?) -> ChatPage.Newer? = { ChatPage.newer($0, from: $1, until: $2) }
    @ObservationIgnored private var task: Task<Void, Never>?
    @ObservationIgnored private var typing: Task<Void, Never>?
    /// One part of a search (checks put their own).
    @ObservationIgnored var search: @Sendable (Source, String, UInt64?) -> ([ChatSearch.Hit], ChatSearch.Done)? = { s, q, before in
        guard let url = s.url else { return nil }
        return ChatSearch.run(url, q: q, before: before, whole: s.whole, floor: s.floor)
    }

    /// The marks for one row while the bar is open: UTF-16 ranges in its text, and which is the current match.
    func marks(_ row: String, pane: String) -> [FindMark] {
        guard open, self.pane == pane, let s = state else { return [] }
        return s.marks(row).map { FindMark(start: $0.start, end: $0.end, current: $0.current) }
    }

    /// Opens the bar for `pane` (or takes the keyboard again).
    func open(pane id: String, remote: Bool, run: @escaping @MainActor () -> Void) {
        if !open || pane != id {
            if open { drop() }
            open = true
            pane = id
            self.remote = remote
            if !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { run() }
        }
        focus += 1
    }

    /// The field's text changed: the search under way stops, a new one starts after a pause in typing.
    func typed(_ q: String, run: @escaping @MainActor () -> Void) {
        guard q != query else { return }
        query = q
        task?.cancel(); state = nil; dirty = true
        typing?.cancel()
        typing = Task { @MainActor [weak self] in
            try? await Task.sleep(for: Self.typeDelay)
            guard !Task.isCancelled, let self, self.dirty else { return }
            run()
        }
    }

    /// A new search over `source`, part after part, newest first. The first match is shown when it comes.
    func start(_ source: Source?) {
        task?.cancel(); typing?.cancel(); dirty = false
        guard open, let pane else { state = nil; return }
        gen += 1
        let s = FindState(query, gen: gen)
        state = s
        guard s.next != nil else { return }
        guard let source else { state?.apply(nil, from: nil); return }
        let search = self.search, q = s.q, g = gen
        task = Task { @MainActor [weak self] in
            while let want = self?.state?.next, self?.state?.gen == g {
                let part = await Task.detached(priority: .userInitiated) { search(source, q, want) }.value
                guard !Task.isCancelled, let self, self.state?.gen == g, self.pane == pane else { return }
                let had = self.state?.matches.count ?? 0
                self.state?.apply(part, from: want)
                if had == 0, (self.state?.matches.count ?? 0) > 0 { self.showCurrent() }
            }
        }
    }

    /// Older (1) or newer (-1). Text typed and not searched yet is searched first.
    func step(_ dir: Int, run: @MainActor () -> Void) {
        guard open else { return }
        if dirty { run(); return }
        guard state != nil, state?.step(dir) != nil else { return }
        showCurrent()
    }

    private func showCurrent() {
        guard let pane, let m = state?.current else { return }
        show = Show(pane: pane, row: m.row, start: m.start, upto: m.hit.upto, token: (show?.token ?? 0) + 1)
    }

    /// Esc and ×: no bar, no marks, the chat back where it was.
    func close() {
        guard open, let pane else { return }
        drop()
        restore = (pane, (restore?.token ?? 0) + 1)
    }

    /// Another agent shows: the bar goes, the chat stays where it is.
    func drop() {
        task?.cancel(); typing?.cancel()
        open = false; state = nil; pane = nil; dirty = false; remote = false; win = nil; closedOn = nil
    }

    func openWindow(pane: String, url: URL, _ w: ChatWindow) {
        wins += 1
        win = Win(pane: pane, url: url, w: w, gen: wins)
    }

    /// Back to newest, a send, Show in chat: the pane shows its own rows again.
    /// The match on show then is not opened as a window again (a pane drawn anew runs its show task again).
    func closeWindow() { win = nil; closedOn = show }
}

/// The find marks' colours (the mod's mdblocks.js MARK, MARK_CURRENT): fixed, like a browser's find, the same in
/// every theme.
enum FindColor {
    static let mark = NSColor(srgbRed: 0xfa / 255, green: 0xcc / 255, blue: 0x15 / 255, alpha: 0x66 / 255)
    static let current = NSColor(srgbRed: 0xf9 / 255, green: 0x73 / 255, blue: 0x16 / 255, alpha: 0xb3 / 255)
}

/// One match in a row's text (UTF-16 offsets), and whether it is the one shown.
struct FindMark: Equatable, Hashable { var start: Int; var end: Int; var current: Bool }

extension AppModel {
    /// The log of the pane the bar searches: local Claude and Codex logs newest first; other logs in one part; a remote
    /// log only from its first mirrored byte.
    func findSource(_ pane: Pane) -> FindModel.Source? {
        guard let sid = pane.agent?.sessionId else { return nil }
        let floor = store.mirrorStart(for: sid)
        let machine = ResourcesModel.machine(pane, remote: store.session.remote)
        let split = floor == nil && machine == nil && ["claude", "codex"].contains(pane.agent?.kind ?? "")
        return .init(url: store.logURL(for: sid), whole: !split, floor: floor ?? 0)
    }

    private func findPane() -> Pane? {
        guard let id = find.pane else { return nil }
        return store.workspaces.lazy.flatMap(\.tabs).flatMap(\.panes).first { $0.id == id }
    }

    private func runFind() { find.start(findPane().flatMap(findSource)) }

    /// ⌘F: the bar for the agent on screen.
    func openFind() {
        // On History, ⌘F is its own search.
        if screen == .history { historyFocus += 1; return }
        guard screen == .tab, let p = resourcesPane else { return }
        let remote = store.mirrorStart(for: p.agent?.sessionId) != nil || ResourcesModel.machine(p, remote: store.session.remote) != nil
        find.open(pane: p.id, remote: remote) { [weak self] in self?.runFind() }
    }

    func findTyped(_ q: String) { find.typed(q) { [weak self] in self?.runFind() } }

    /// ⌘G, Enter, ↑: older (1). ⇧⌘G, ⇧Enter, ↓: newer (-1). With the bar closed, ⌘G opens it (as the mod).
    func findStep(_ dir: Int) {
        guard find.open else { openFind(); return }
        find.step(dir) { runFind() }
    }

    func closeFind() { find.close() }

    /// The jump window's rows for `pane`, while it is open on it (and on the log the pane reads now).
    private func findLogURL(_ sid: String?) -> URL? { find.logURL?(sid) ?? store.logURL(for: sid) }

    func findWindow(_ pane: Pane) -> ChatWindow? {
        guard let w = find.win, w.pane == pane.id, findLogURL(pane.agent?.sessionId) == w.url else { return nil }
        return w.w
    }

    /// The match `s` in `pane` (findbar.js show): the row to scroll to when the rows shown have it; the pane's own rows
    /// when they have it (the window closes); else the part of the log that ends with it, read and shown as a jump
    /// window. nil: nothing to show (another match came meanwhile, or the part could not be read).
    func findReveal(_ s: FindModel.Show, pane: Pane) async -> String? {
        guard let sid = pane.agent?.sessionId else { return nil }
        if let w = findWindow(pane), w.items.contains(where: { $0.id == s.row }) { return s.row }
        if store.conversation(for: sid).contains(where: { $0.id == s.row }) {
            if find.win?.pane == pane.id { find.closeWindow() }
            return s.row
        }
        // This Mac's logs only: a remote log is searched in its loaded part, so its matches are loaded.
        guard store.mirrorStart(for: sid) == nil, ResourcesModel.machine(pane, remote: store.session.remote) == nil,
              find.closedOn != s, let url = findLogURL(sid), s.upto > 0 else { return nil }
        let older = find.older, upto = s.upto, gen = find.state?.gen
        let page = await Task.detached(priority: .userInitiated) { older(url, upto) }.value
        // The query may have changed while the part was read (a new search, or typing): its old match is not shown then.
        guard find.open, find.show == s, gen != nil, find.state?.gen == gen, !find.dirty, let page, let w = ChatWindow(page, upto: s.upto), w.items.contains(where: { $0.id == s.row }) else { return nil }
        find.openWindow(pane: pane.id, url: url, w)
        return s.row
    }

    /// The window's top was reached: the part before it goes on top.
    func findWindowOlder(_ pane: Pane) async -> EarlierLoadResult {
        guard let w = find.win, w.pane == pane.id else { return .end }
        guard let from = w.w.olderFrom else { return .end }
        let older = find.older, url = w.url
        guard let page = await Task.detached(priority: .userInitiated, operation: { older(url, from) }).value else { return .failed }
        guard find.win?.gen == w.gen else { return .end }
        find.win?.w.applyOlder(page, before: from)
        return find.win?.w.olderFrom == nil ? .end : .more
    }

    /// "Show later messages" at the window's end: the part after it goes under. Once it reaches the loaded rows, the
    /// pane's own rows are read back to the window's start and the window closes. Returns the first row that came then
    /// (to keep in view), nil otherwise.
    func findWindowNewer(_ pane: Pane) async -> String? {
        guard let w = find.win, w.pane == pane.id, !w.w.stuck, let sid = pane.agent?.sessionId else { return nil }
        let newer = find.newer, url = w.url, from = w.w.end, tail = store.loadedStart(for: sid)
        guard let page = await Task.detached(priority: .userInitiated, operation: { newer(url, from, tail) }).value,
              find.win?.gen == w.gen else { return nil }
        let had = find.win?.w.items.count ?? 0
        find.win?.w.applyNewer(page, after: from)
        guard let now = find.win, let t = store.loadedStart(for: sid), now.w.joins(tail: t) else { return nil }
        let row = now.w.items.count > had ? now.w.items[had].id : now.w.items.last?.id
        if t > now.w.start { _ = await store.loadEarlier(for: sid, bytes: Int(t - now.w.start)) }
        // The older rows arrive with the next read of the log (within a poll).
        for _ in 0..<40 where !(row.map { r in store.conversation(for: sid).contains { $0.id == r } } ?? true) {
            try? await Task.sleep(for: .milliseconds(50))
        }
        guard find.win?.gen == w.gen else { return nil }
        find.closeWindow()
        return row
    }
}

/// The bar: a pill with the field, the count, ↑ ↓ and ×. Remote: a note under it.
struct FindBar: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let f = model.find
        let l = f.state?.label ?? (count: "", searching: "")
        VStack(alignment: .trailing, spacing: 4) {
            HStack(spacing: 4) {
                Image(systemName: "magnifyingglass").font(.system(size: 12)).foregroundStyle(.secondary)
                FindField(text: f.query, focus: f.focus,
                          onChange: { model.findTyped($0) },
                          onStep: { model.findStep($0) },
                          onClose: { model.closeFind() })
                    .frame(maxWidth: .infinity)
                if !l.searching.isEmpty {
                    Text(l.searching).font(.caption).foregroundStyle(.tertiary).monospacedDigit().lineLimit(1).fixedSize()
                }
                if !l.count.isEmpty {
                    Text(l.count).font(.subheadline).foregroundStyle(.secondary).monospacedDigit().lineLimit(1).fixedSize()
                        .accessibilityLabel("Match \(l.count)")
                }
                // The newest is at the bottom: ↑ goes up the chat (older, as Enter), ↓ down (newer, as ⇧Enter).
                FindButton(symbol: "chevron.up", help: "Older match (↩ or ⌘G)") { model.findStep(1) }
                FindButton(symbol: "chevron.down", help: "Newer match (⇧↩ or ⇧⌘G)") { model.findStep(-1) }
                ResourceIconButton(name: "close", help: "Close (⎋)") { model.closeFind() }
            }
            .padding(.leading, 12).padding(.trailing, 4)
            .frame(height: FindModel.height)
            .background { GlassReader { WindowSurface(glass: $0) } }
            .clipShape(Capsule())
            .overlay(Capsule().strokeBorder(Color.primary.opacity(0.12), lineWidth: 0.5))
            .shadow(color: .black.opacity(0.18), radius: 10, y: 3)
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { if FindProbe.on { FindProbe.bar = $0 } }
            if f.remote {
                Text(FindModel.remoteNote).font(.caption).foregroundStyle(.secondary).padding(.trailing, 12)
            }
        }
    }

    /// The bar's height with its note: the Resources panel starts this far down, plus a gap.
    static func height(remote: Bool) -> CGFloat { FindModel.height + (remote ? 18 : 0) }
}

private struct FindButton: View {
    let symbol: String
    let help: String
    let action: () -> Void
    @State private var hover = false
    var body: some View {
        Button(action: action) {
            Image(systemName: symbol).font(.system(size: 11, weight: .semibold))
                .frame(width: 24, height: 24)
                .foregroundStyle(hover ? .primary : .secondary)
                .background(hover ? Color.primary.opacity(0.08) : .clear, in: RoundedRectangle(cornerRadius: 6))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain).onHover { hover = $0 }.help(help).accessibilityLabel(help)
    }
}

/// The bar's field. Return: older; ⇧Return: newer; ↑ ↓ as the buttons; Esc closes the bar. Return while the input
/// method has marked text commits the text only.
struct FindField: NSViewRepresentable {
    let text: String
    let focus: Int
    var onChange: (String) -> Void
    var onStep: (Int) -> Void
    var onClose: () -> Void

    func makeNSView(context: Context) -> NSTextField {
        let f = NSTextField()
        f.isBordered = false; f.drawsBackground = false; f.focusRingType = .none
        f.font = .systemFont(ofSize: NSFont.systemFontSize)
        f.placeholderString = "Find in chat"
        f.delegate = context.coordinator
        f.cell?.lineBreakMode = .byTruncatingTail
        f.cell?.isScrollable = true
        f.setAccessibilityLabel("Find in chat")
        if FindProbe.on { FindProbe.field = f }
        return f
    }

    func updateNSView(_ f: NSTextField, context: Context) {
        context.coordinator.parent = self
        let editing = (f.currentEditor() as? NSTextView)?.hasMarkedText() == true
        if f.stringValue != text, !editing { f.stringValue = text }
        if context.coordinator.focus != focus {
            context.coordinator.focus = focus
            // Next turn: the field may not be in its window yet.
            DispatchQueue.main.async {
                guard let w = f.window else { return }
                w.makeFirstResponder(f)
                f.currentEditor()?.selectAll(nil)
            }
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    @MainActor final class Coordinator: NSObject, NSTextFieldDelegate {
        var parent: FindField
        var focus = 0
        init(_ p: FindField) { parent = p }
        func controlTextDidChange(_ n: Notification) {
            guard let f = n.object as? NSTextField, let tv = f.currentEditor() as? NSTextView, !tv.hasMarkedText() else { return }
            parent.onChange(f.stringValue)
        }
        func control(_ control: NSControl, textView: NSTextView, doCommandBy sel: Selector) -> Bool {
            switch sel {
            case #selector(NSResponder.insertNewline(_:)), #selector(NSResponder.insertLineBreak(_:)),
                 #selector(NSResponder.insertNewlineIgnoringFieldEditor(_:)):
                if textView.hasMarkedText() { textView.unmarkText(); parent.onChange(textView.string); return true }
                parent.onChange(textView.string)
                let shift = NSApp.currentEvent?.modifierFlags.contains(.shift) == true
                parent.onStep(shift ? -1 : 1)
                return true
            case #selector(NSResponder.moveUp(_:)): parent.onStep(1); return true
            case #selector(NSResponder.moveDown(_:)): parent.onStep(-1); return true
            case #selector(NSResponder.cancelOperation(_:)): parent.onClose(); return true
            default: return false
            }
        }
    }
}

/// The checks' view of the bar.
@MainActor enum FindProbe {
    static var on = false
    static var bar = CGRect.zero
    static var window = CGRect.zero
    static var later = CGRect.zero
    weak static var field: NSTextField?
}

/// Over a jump window's rows: what they are, and the way back (the mod's chat.js window bar).
struct WindowBar: View {
    var back: () -> Void
    nonisolated static let text = "Showing an older part of the conversation"

    var body: some View {
        HStack(spacing: 6) {
            Text(Self.text + " ·").foregroundStyle(.secondary).lineLimit(1).truncationMode(.tail)
            Button("Back to newest", action: back).buttonStyle(.link)
        }
        .font(.system(size: 12))
        .padding(.horizontal, 12).frame(height: 28)
        .background { GlassReader { WindowSurface(glass: $0) } }
        .clipShape(Capsule())
        .overlay(Capsule().strokeBorder(Color.primary.opacity(0.12), lineWidth: 0.5))
        .shadow(color: .black.opacity(0.12), radius: 6, y: 2)
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { if FindProbe.on { FindProbe.window = $0 } }
        .onDisappear { if FindProbe.on { FindProbe.window = .zero } }
    }
}
