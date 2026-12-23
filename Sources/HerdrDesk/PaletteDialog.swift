import SwiftUI
import HerdrKit

extension AppModel {
    /// Runs a Flockbook command of the palette (`Palette.commands`) by its id.
    func runCommand(_ command: String) {
        switch command {
        case "needs": screen = .inbox
        case "overview": screen = .overview
        case "history": if AppDefaults.store.object(forKey: History.onKey) as? Bool ?? true { screen = .history }
        case "resources": toggleResources()   // it goes to the tab screen itself, and keeps an open panel open
        case "terminal": screen = .tab; showTerminal = true
        case "sidebar": toggleSidebar()
        case "find": screen = .tab; openFind()
        case "settings": showSettings()
        case "new-tab": screen = .tab; newTab()
        case "shortcuts": ShortcutsPanel.toggle()
        default: break
        }
    }
}

/// The command palette (⌘K): a dialog over the whole window, as the mod's. Type a few letters and jump to a tab of
/// any workspace, a workspace, something the shown agent pointed to (the Resources list), a conversation of the History, or run a
/// Flockbook command. Up and Down move, Return goes, Esc or a click outside closes. The rows and their order are
/// `Palette.grouped`, the same rules as the mod.
struct PaletteDialog: View {
    @Environment(AppModel.self) private var model
    @State private var typed = ""
    @State private var at = 0
    @FocusState private var focused: Bool
    @AppStorage(History.onKey, store: AppDefaults.store) private var historyOn = true
    @State private var sessions: [HistorySession] = []
    /// The entries' ids in their order for `typed` (`reorder`).
    @State private var order: (typed: String, ids: [String])?

    static let placeholder = "Jump to a tab, a workspace, a pull request or a command"

    /// A row with what choosing it does.
    struct Row { let entry: Palette.Entry; let status: AgentStatus?; let go: () -> Void }

    /// Everything the dialog lists, in the kinds' order (what is typed only decides which History conversations are in it).
    private func all() -> [Row] {
        var out: [Row] = []
        let spaces = model.store.workspaces
        for ws in spaces {
            for tab in ws.tabs {
                let agent = tab.primaryAgent?.name
                let title = Self.tabTitle(tab)
                // The workspace, the agent's program and its folder: a few letters of any of them find the tab.
                let folder = tab.panes.first.map { History.shortFolder($0.cwd) }
                let sub = [Monogram.displayName(ws.label), agent == title ? nil : agent, folder].compactMap { $0 }.joined(separator: " · ")
                out.append(Row(entry: Palette.Entry(id: "tab-\(tab.id)", kind: .tab, title: title, sub: sub), status: tab.status,
                               go: { model.select(tab: tab, in: ws) }))
            }
        }
        for ws in spaces {
            out.append(Row(entry: Palette.Entry(id: "space-\(ws.id)", kind: .space, title: Monogram.displayName(ws.label), sub: "Workspace"), status: nil,
                           go: { model.select(workspace: ws.id) }))
        }
        // History is left out while it is off (Settings > General > History): choosing it would do nothing.
        for c in Palette.commands where historyOn || c.id != "history" {
            out.append(Row(entry: Palette.Entry(id: "cmd-\(c.id)", kind: .command, title: c.title, sub: c.keys), status: nil,
                           go: { model.runCommand(c.id) }))
        }
        if let key = model.resourcesKey, let pane = model.resourcesPane {
            let machine = ResourcesModel.machine(pane, remote: model.store.session.remote)
            for it in model.resources.items(key).filter({ $0.kind != "cmd" && !$0.target.isEmpty }).prefix(60) {
                out.append(Row(entry: Palette.Entry(id: "res-\(it.id)", kind: .resource, title: it.title.isEmpty ? it.target : it.title,
                                                    sub: it.title.isEmpty ? "" : it.target), status: nil,
                               go: { model.resources.click(it, machine: machine) }))
            }
        }
        // History's conversations (read when the dialog opens; none with History off).
        for h in Palette.sessions(sessions, typed: typed) {
            out.append(Row(entry: Palette.Entry(id: "session-\(h.id)", kind: .session, title: h.shownTitle, sub: "History · \(History.shortFolder(h.cwd))"),
                           status: nil, go: { model.historyPick = h.id; model.screen = .history }))
        }
        return out
    }

    /// The rows for what is typed, under their headers' order. The order is worked out when the typing or the
    /// History list changes (`order`), not on every key: holding Down redraws the list many times a second.
    private func rows() -> [Row] {
        let list = all()
        var byID: [String: Row] = [:]
        for r in list where byID[r.entry.id] == nil { byID[r.entry.id] = r }
        let ids = order?.ids ?? Palette.grouped(list.map(\.entry), typed: typed).map(\.id)
        return ids.compactMap { byID[$0] }
    }

    /// Works out `order` for what is typed now (a tab or workspace added while the dialog is open shows at the next key).
    private func reorder() {
        order = (typed, Palette.grouped(all().map(\.entry), typed: typed).map(\.id))
    }

    /// One step up or down the list (also while the key is held).
    private func step(_ by: Int) -> KeyPress.Result {
        let n = rows().count
        if n > 0 { at = (min(at, n - 1) + by + n) % n }
        return .handled
    }

    private func close() { model.paletteOpen = false }

    /// A tab's name in the list. herdr names an unnamed tab by its number ("1"), which says nothing in a search:
    /// then the agent's title, else the folder it runs in, says what it is.
    static func tabTitle(_ tab: Tab) -> String {
        guard tab.label.isEmpty || tab.label.allSatisfy(\.isNumber) else { return tab.label }
        if let t = tab.primaryAgent?.title.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty { return t }
        if let cwd = tab.panes.first?.cwd, !cwd.isEmpty { return (cwd as NSString).lastPathComponent + " (tab \(tab.label))" }
        return "Tab \(tab.label)"
    }
    private func choose(_ row: Row?) {
        guard let row else { return }
        close()
        row.go()
    }

    private static func icon(_ kind: Palette.Kind) -> String {
        switch kind {
        case .tab: "rectangle"
        case .space: "square.grid.2x2"
        case .command: "command"
        case .resource: "link"
        case .session: "clock.arrow.circlepath"
        }
    }

    var body: some View {
        let rows = rows()
        let chosen = min(at, max(rows.count - 1, 0))
        ZStack(alignment: .top) {
            // A click outside the dialog closes it.
            Color.black.opacity(0.18).ignoresSafeArea().contentShape(Rectangle()).onTapGesture { close() }
            VStack(spacing: 0) {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                    TextField(Self.placeholder, text: $typed)
                        .textFieldStyle(.plain).font(.title3)
                        .focused($focused)
                        .onSubmit { choose(rows.indices.contains(chosen) ? rows[chosen] : nil) }
                        .onKeyPress(.downArrow, phases: [.down, .repeat]) { _ in step(1) }
                        .onKeyPress(.upArrow, phases: [.down, .repeat]) { _ in step(-1) }
                        .onKeyPress(.escape) { close(); return .handled }
                        .accessibilityLabel("Command palette")
                }
                .padding(.horizontal, 14).padding(.vertical, 12)
                Divider()
                if rows.isEmpty {
                    VStack(spacing: 4) {
                        Text("Nothing matches “\(typed)”").font(.headline)
                        Text("Try a part of a tab, a workspace or a command.").font(.callout).foregroundStyle(.secondary)
                    }
                    .padding(.vertical, 32)
                } else {
                    ScrollViewReader { proxy in
                        ScrollView {
                            LazyVStack(alignment: .leading, spacing: 0) {
                                ForEach(Array(rows.enumerated()), id: \.element.entry.id) { i, row in
                                    if i == 0 || rows[i - 1].entry.kind != row.entry.kind {
                                        Text(row.entry.kind.rawValue).font(.caption).fontWeight(.semibold).foregroundStyle(.secondary)
                                            .padding(.horizontal, 14).padding(.top, 10).padding(.bottom, 4)
                                    }
                                    line(row, chosen: i == chosen)
                                        .id(row.entry.id)
                                        .contentShape(Rectangle())
                                        .onTapGesture { choose(row) }
                                }
                            }
                            .padding(.bottom, 6)
                        }
                        .frame(maxHeight: 360)
                        .onChange(of: at) { _, _ in
                            let rows = self.rows()
                            if rows.indices.contains(at) { proxy.scrollTo(rows[at].entry.id) }
                        }
                    }
                }
                Divider()
                HStack(spacing: 6) {
                    if !rows.isEmpty { Text("\(chosen + 1) of \(rows.count)").monospacedDigit() }
                    Spacer()
                    KbdGroup(caps: ["↑", "↓"]); Text("move").padding(.trailing, 6)
                    KbdGroup(caps: ["↩"]); Text("go").padding(.trailing, 6)
                    KbdGroup(caps: ["⎋"]); Text("close")
                }
                .font(.caption).foregroundStyle(.secondary)
                .padding(.horizontal, 14).frame(height: 34)
                .accessibilityHidden(true)
            }
            .frame(width: 620)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12))
            .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(.separator) }
            .shadow(color: .black.opacity(0.25), radius: 24, y: 8)
            .padding(.top, 90)
        }
        .onChange(of: typed) { _, _ in at = 0; reorder() }
        .onChange(of: sessions) { _, _ in reorder() }
        .onAppear { focused = true; reorder() }
        // The field takes the keys as soon as the dialog shows, also when a terminal or the reply box had them: once
        // the field is in the window, and again a moment later in case the view that had the keys took them back.
        .background(PaletteFocus(placeholder: Self.placeholder))
        .task {
            for wait in [0, 60, 250] {
                try? await Task.sleep(for: .milliseconds(wait))
                if Task.isCancelled { return }
                focused = true
            }
        }
        .task {
            guard historyOn else { return }
            sessions = await HistoryView.read(folder: nil)
        }
        .onExitCommand { close() }
    }

    @ViewBuilder private func line(_ row: Row, chosen: Bool) -> some View {
        HStack(spacing: 8) {
            let command = row.entry.kind == .command ? Palette.commands.first { "cmd-\($0.id)" == row.entry.id } : nil
            if let s = row.status { StatusGlyph(status: s).frame(width: 18) }
            else { Image(systemName: command?.symbol ?? Self.icon(row.entry.kind)).foregroundStyle(.secondary).frame(width: 18) }
            Text(row.entry.title).foregroundStyle(.primary).lineLimit(1)
            Spacer(minLength: 12)
            if let command { KbdGroup(caps: command.caps) }
            else { Text(row.entry.sub).font(.callout).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle) }
        }
        .padding(.horizontal, 10).frame(height: 30)
        .background(chosen ? Color.accentColor.opacity(0.22) : .clear, in: RoundedRectangle(cornerRadius: 6))
        .padding(.horizontal, 6)
    }
}

extension Palette.Command {
    /// Its own symbol, the sidebar's and the toolbar's for the same thing.
    var symbol: String {
        switch id {
        case "needs": "tray"
        case "overview": "square.grid.2x2"
        case "history": "clock.arrow.circlepath"
        case "resources": "link"
        case "terminal": "apple.terminal"
        case "sidebar": "sidebar.left"
        case "find": "magnifyingglass"
        case "settings": "gearshape"
        case "new-tab": "square.and.pencil"
        case "shortcuts": "keyboard"
        default: "command"
        }
    }
    /// Its keys, one keycap each: "⌘⇧I" is ⌘, ⇧ and I.
    var caps: [String] { keys.map(String.init) }
}

/// Makes the palette's field the window's first responder when the dialog shows. SwiftUI's focus alone does not
/// always take the keys from an AppKit view that has them (a terminal pane, the reply box).
private struct PaletteFocus: NSViewRepresentable {
    let placeholder: String

    func makeNSView(context: Context) -> NSView { Grabber(placeholder: placeholder) }
    func updateNSView(_ v: NSView, context: Context) {}

    final class Grabber: NSView {
        let placeholder: String
        init(placeholder: String) { self.placeholder = placeholder; super.init(frame: .zero) }
        required init?(coder: NSCoder) { nil }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            guard window != nil else { return }
            for wait in [0.0, 0.06, 0.25] {
                DispatchQueue.main.asyncAfter(deadline: .now() + wait) { [weak self] in self?.grab() }
            }
        }

        func grab() {
            guard let w = window, let root = w.contentView, let f = Self.field(in: root, placeholder: placeholder) else { return }
            // Already typing there: leave the caret where it is.
            if let ed = w.firstResponder as? NSTextView, ed.delegate as? NSTextField === f { return }
            w.makeFirstResponder(f)
        }

        static func field(in v: NSView, placeholder: String) -> NSTextField? {
            if let f = v as? NSTextField, f.placeholderString == placeholder, f.isEditable { return f }
            for s in v.subviews { if let f = field(in: s, placeholder: placeholder) { return f } }
            return nil
        }
    }
}
