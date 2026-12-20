import AppKit
import HerdrKit
import SwiftUI

/// One step of History's search: the hits so far, how many logs were read and how many there are.
struct HistorySearchStep: Sendable, Equatable {
    var hits: [HistorySession]
    var read: Int
    var total: Int
}

/// The History screen: the conversations Claude Code and Codex kept on this Mac (the same reading as the mod's
/// History screen). The list on the left (search, this folder or all, the agent, pinned ones, by day, runs no one sat
/// at folded); the picked one on the right: its messages, read only, with Resume (a new tab that runs the agent's own
/// resume command), Fork, Copy ID and Pin. A search opens the preview where the words are. ↑↓ pick, Enter resumes
/// (or goes to the open tab), ⌘Enter forks, Esc clears the search and then goes back. Files are read only while the
/// screen shows, off the main actor.
struct HistoryView: View {
    @Environment(AppModel.self) private var model
    @AppStorage(History.onKey, store: AppDefaults.store) private var on = true
    @AppStorage(History.pinsKey, store: AppDefaults.store) private var pinsData = Data()
    @AppStorage(ReadingSize.key, store: AppDefaults.store) private var sizeRaw = ReadingSize.m.rawValue
    private var readingSize: ReadingSize { ReadingSize(rawValue: sizeRaw) ?? .m }
    @State private var sessions: [HistorySession] = []
    @State private var loaded = false
    @State private var typed = ""
    @State private var folderOnly = false
    @State private var picked: String?
    /// The preview, and what it was read for ("path|words").
    @State private var preview: HistoryPreview?
    @State private var previewOf: String?
    @State private var info: HistoryInfo?
    @State private var infoOf: String?
    @State private var copied: String?
    /// The list stopped at its limit: older conversations exist ("Show older", or a search).
    @State private var more = false
    @State private var total: Int?
    @State private var limit = History.defaultLimit
    /// "claude", "codex", or nil for both.
    @State private var agentOnly: String?
    /// What a search found in every log, text included; nil while nothing is typed or nothing came back yet.
    @State private var found: [HistorySession]?
    @State private var searching = false
    @State private var progress: HistorySearchStep?
    @State private var searchTask: Task<Void, Never>?
    /// The days whose runs no one sat at are shown.
    @State private var folds: Set<String> = []
    /// The preview: which hit is shown, whether the messages before it are drawn, and "Jump to end" (that path).
    @State private var hitAt = 0
    @State private var showEarlier = false
    @State private var endOf: String?
    @FocusState private var searchFocused: Bool

    static let listWidth: CGFloat = 340
    static let textWidth: CGFloat = 720
    static let page = History.defaultLimit, maxLimit = 1000

    /// A row of the list.
    enum Row: Identifiable {
        case head(String)
        case session(HistorySession)
        case fold(day: String, count: Int, open: Bool)
        case older
        var id: String {
            switch self {
            case .head(let d): "head-\(d)"
            case .session(let s): "r-\(s.id)"
            case .fold(let d, _, _): "fold-\(d)"
            case .older: "older"
            }
        }
    }

    /// The folder "This folder" means: the shown tab's.
    private var folder: String? { model.tab?.panes.first?.cwd }
    private var query: String { typed.trimmingCharacters(in: .whitespaces) }
    /// "This folder" by its own name ("app"), so the choice says which one while the tab is out of view.
    private var folderLabel: String { let n = History.projectName(folder); return n.isEmpty ? "This folder" : n }
    private var pins: [HistorySession] { History.pins(pinsData).filter { agentOnly == nil || $0.agent == agentOnly } }
    /// The list for what is typed: the search's answer once it is in; while it runs, its hits so far and the loaded
    /// ones whose title, folder or id match, newest first.
    private var shown: [HistorySession] {
        let base: [HistorySession]
        if query.isEmpty { base = sessions }
        else if let found, !searching { base = found }
        else {
            let hits = found ?? []
            let seen = Set(hits.map(\.id))
            base = (hits + History.filtered(sessions, typed: typed).filter { !seen.contains($0.id) }).sorted { $0.at > $1.at }
        }
        return agentOnly.map { a in base.filter { $0.agent == a } } ?? base   // the readers already took only that agent
    }
    /// Pinned first; then by day, the runs no one sat at folded at the end of their day (not while searching), and
    /// "Show older" when the list stopped at its length.
    private var rows: [Row] {
        var out: [Row] = []
        let searchingNow = !query.isEmpty
        let pinned = searchingNow ? [] : pins
        if !pinned.isEmpty { out.append(.head("Pinned")); out += pinned.map(Row.session) }
        let paths = Set(pinned.map(\.id))
        for g in History.byDay(shown.filter { !paths.contains($0.id) }, now: Date()) {
            out.append(.head(g.day))
            let people = searchingNow ? g.items : g.items.filter { !$0.auto }
            let runs = searchingNow ? [] : g.items.filter(\.auto)
            out += people.map(Row.session)
            if !runs.isEmpty {
                let open = folds.contains(g.day)
                out.append(.fold(day: g.day, count: runs.count, open: open))
                if open { out += runs.map(Row.session) }
            }
        }
        if !searchingNow, more, limit < Self.maxLimit { out.append(.older) }
        return out
    }
    private var current: HistorySession? {
        let p = query.isEmpty ? pins : []
        return p.first { $0.id == picked } ?? shown.first { $0.id == picked } ?? p.first ?? shown.first
    }
    /// The words the preview opens at: a search's hit in the messages (not only in the title), unless "Jump to end".
    private var previewWords: String? {
        guard let s = current, s.match != nil, found != nil, endOf != s.id, !query.isEmpty else { return nil }
        return query
    }
    private var listID: String { "\(on) \(folderOnly) \(folderOnly ? folder ?? "" : "") \(agentOnly ?? "") \(limit)" }
    private var searchID: String { "\(on) \(query) \(folderOnly) \(folderOnly ? folder ?? "" : "") \(agentOnly ?? "")" }

    var body: some View {
        Group {
            if on {
                HStack(spacing: 0) {
                    list.frame(width: Self.listWidth)
                    Divider()
                    detail.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                }
            } else {
                Text("History is off. To turn it on: Settings, General, History.").foregroundStyle(.secondary).padding(36)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            }
        }
        .padding(.top, 28)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .onExitCommand { back() }
        .onAppear { searchFocused = true }
        .onChange(of: model.historyFocus) { _, _ in searchFocused = true }
        .task(id: listID) {
            guard on else { return }
            while !Task.isCancelled {
                let want = folderOnly ? folder : nil
                if folderOnly, want == nil { sessions = []; more = false; total = nil }
                else { let r = await Self.listing(folder: want, agent: agentOnly, limit: limit); sessions = r.sessions; more = r.more; total = r.total }
                loaded = true
                try? await Task.sleep(for: .seconds(30))
            }
        }
        // A search reads every log (the conversations' text too), a moment after the typing stops.
        .onChange(of: searchID, initial: true) { _, _ in startSearch() }
        // A conversation chosen in the palette (⌘K): shown here, whatever was typed or chosen before.
        .onChange(of: model.historyPick, initial: true) { _, pick in
            guard let pick else { return }
            typed = ""; folderOnly = false; agentOnly = nil; pickRow(pick)
            model.historyPick = nil
        }
        .task(id: "\(current?.id ?? "")|\(previewWords ?? "")") {
            guard let s = current else { preview = nil; previewOf = nil; return }
            let key = "\(s.id)|\(previewWords ?? "")"
            if previewOf == key { return }
            preview = nil; previewOf = nil
            let r = await Self.readPreview(path: s.path, agent: s.agent, query: previewWords)
            if Task.isCancelled { return }
            preview = r; previewOf = key
            if infoOf != s.id {
                info = nil
                let i = await Self.readInfo(path: s.path, agent: s.agent)
                if Task.isCancelled { return }
                info = i; infoOf = s.id
            }
        }
    }

    nonisolated static func listing(folder: String?, agent: String?, limit: Int) async -> (sessions: [HistorySession], more: Bool, total: Int) {
        await Task.detached(priority: .userInitiated) {
            History.listing(claudeProjects: SessionLog.defaultDir(agent: "claude"), codexSessions: SessionLog.defaultDir(agent: "codex"), folder: folder, agent: agent, limit: limit)
        }.value
    }
    /// The search's hits so far and how far it read, after each few logs; the stream ends when every log was read.
    nonisolated static func search(_ typed: String, folder: String?, agent: String?) -> AsyncStream<HistorySearchStep> {
        AsyncStream { go in
            let task = Task.detached(priority: .userInitiated) {
                _ = History.search(claudeProjects: SessionLog.defaultDir(agent: "claude"), codexSessions: SessionLog.defaultDir(agent: "codex"),
                                   folder: folder, agent: agent, typed: typed, cancelled: { Task.isCancelled },
                                   progress: { hits, read, total in go.yield(HistorySearchStep(hits: hits, read: read, total: total)) })
                go.finish()
            }
            go.onTermination = { _ in task.cancel() }
        }
    }
    nonisolated static func read(folder: String?) async -> [HistorySession] {
        await Task.detached(priority: .userInitiated) {
            History.list(claudeProjects: SessionLog.defaultDir(agent: "claude"), codexSessions: SessionLog.defaultDir(agent: "codex"), folder: folder)
        }.value
    }
    nonisolated static func readPreview(path: String, agent: String, query: String?) async -> HistoryPreview {
        await Task.detached(priority: .userInitiated) { History.preview(path: path, agent: agent, query: query) }.value
    }
    nonisolated static func readInfo(path: String, agent: String) async -> HistoryInfo {
        await Task.detached(priority: .userInitiated) { History.info(path: path, agent: agent) }.value
    }

    /// Starts the search for what is typed now (the one before stops). Hits show as they are found.
    private func startSearch() {
        searchTask?.cancel()
        found = nil; progress = nil; hitAt = 0; showEarlier = false; endOf = nil
        let q = query
        guard on, !q.isEmpty else { searching = false; searchTask = nil; return }
        let want = folderOnly ? folder : nil, agent = agentOnly
        searching = true
        searchTask = Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(350))
            if Task.isCancelled { return }
            for await step in Self.search(q, folder: want, agent: agent) {
                if Task.isCancelled { return }
                found = step.hits; progress = step
            }
            if Task.isCancelled { return }
            if found == nil { found = [] }
            searching = false; progress = nil
        }
    }
    /// Stop: what the search found so far stays.
    private func stopSearch() {
        searchTask?.cancel(); searchTask = nil
        if found == nil { found = [] }
        searching = false; progress = nil
    }
    /// Esc: the search first, then back to the tab.
    private func back() {
        if !typed.isEmpty { typed = ""; return }
        model.screen = .tab
    }
    private func pickRow(_ id: String) {
        if picked != id { hitAt = 0; showEarlier = false }
        picked = id
    }

    private var countText: String {
        if !loaded { return "" }
        if !query.isEmpty {
            if searching, found == nil { return "" }
            return shown.count == 1 ? "1 found" : "\(shown.count) found"
        }
        if more { return "Newest \(shown.count)" }
        return shown.count == 1 ? "1 conversation" : "\(shown.count) conversations"
    }

    /// The open tab whose agent runs this conversation now, with its workspace.
    private func openTab(_ s: HistorySession) -> (tab: Tab, ws: Workspace)? {
        for ws in model.store.workspaces {
            for tab in ws.tabs where tab.panes.contains(where: { p in
                guard let id = p.agent?.sessionId else { return false }
                return id == s.sessionID || id == s.path || id.hasSuffix("/\(s.sessionID).jsonl")
            }) { return (tab, ws) }
        }
        return nil
    }

    /// Enter: go to its tab when it is open, else Resume.
    private func primary() {
        guard let s = current else { return }
        if let open = openTab(s) { model.select(tab: open.tab, in: open.ws); model.screen = .tab }
        else if let argv = History.resume(s), model.layoutEnabled, model.workspace != nil { model.newTab(running: History.line(argv), cwd: s.cwd, label: s.shownTitle) }
    }
    private func fork() {
        guard let s = current, let argv = History.fork(s), model.layoutEnabled, model.workspace != nil else { return }
        model.newTab(running: History.line(argv), cwd: s.cwd, label: "Fork: " + s.shownTitle)
    }
    /// ↑/↓: the conversation above or below (folded ones are not in the list), kept in view.
    private func move(_ by: Int, _ proxy: ScrollViewProxy) -> KeyPress.Result {
        let list = rows
        let at = list.firstIndex { if case .session(let s) = $0 { return s.id == current?.id } else { return false } } ?? -1
        var i = at + by
        while i >= 0, i < list.count {
            if case .session(let s) = list[i] { pickRow(s.id); proxy.scrollTo(list[i].id, anchor: .center); break }
            i += by
        }
        return .handled
    }
    private func togglePin(_ s: HistorySession) {
        var all = History.pins(pinsData)
        if all.contains(where: { $0.id == s.id }) { all.removeAll { $0.id == s.id } } else { all.insert(s, at: 0) }
        pinsData = History.pinsData(all)
    }

    private var list: some View {
        ScrollViewReader { proxy in
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Text("History").font(.title3.weight(.semibold))
                    Spacer()
                    Text(countText).font(.callout).monospacedDigit().foregroundStyle(.tertiary)
                        .help(more && query.isEmpty ? "Only the newest \(shown.count) of \(total ?? shown.count) logs are listed. A search looks in all of them." : "")
                }
                HStack(spacing: 6) {
                    Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                    TextField("Search titles, folders and messages", text: $typed).textFieldStyle(.plain)
                        .focused($searchFocused)
                        .onSubmit { primary() }
                        .onKeyPress(.downArrow, phases: [.down, .repeat]) { _ in move(1, proxy) }
                        .onKeyPress(.upArrow, phases: [.down, .repeat]) { _ in move(-1, proxy) }
                        .onKeyPress(.return, phases: .down) { press in
                            guard press.modifiers.contains(.command) else { return .ignored }
                            fork(); return .handled
                        }
                        .onKeyPress(.escape) { back(); return .handled }
                    if !typed.isEmpty {
                        Button { typed = "" } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(.secondary) }
                            .buttonStyle(.plain).help("Clear the search (Esc)")
                    }
                }
                .padding(.horizontal, 8).frame(height: 28)
                .background(Color.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: Radius.control))
                // The filters as small gray pills (the mod's own), one row each: a segmented control and a pop-up
                // button at full size were heavier than everything else in the column.
                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 2) {
                        pill("All folders", on: !folderOnly, tip: "Every folder on this Mac") { folderOnly = false }
                        pill(folderLabel, on: folderOnly, tip: folder.map { "Only \(History.shortFolder($0)), the shown tab's folder" } ?? "This folder: the shown tab has none") { folderOnly = true }
                    }
                    HStack(spacing: 2) {
                        pill("All agents", on: agentOnly == nil, tip: "Claude Code and Codex") { agentOnly = nil }
                        pill("Claude Code", on: agentOnly == "claude", tip: "Only Claude Code") { agentOnly = "claude" }
                        pill("Codex", on: agentOnly == "codex", tip: "Only Codex") { agentOnly = "codex" }
                    }
                }
                // Under the filters, so they stay where they are while a search runs.
                if searching {
                    VStack(alignment: .leading, spacing: 3) {
                        ProgressView(value: Double(progress?.read ?? 0), total: Double(max(1, progress?.total ?? 1))).progressViewStyle(.linear).controlSize(.small)
                        HStack {
                            Text(progress.map { "Searched \($0.read.formatted()) of \($0.total.formatted()) logs…" } ?? "Searching messages…")
                            Spacer()
                            Button("Stop") { stopSearch() }.buttonStyle(.link)
                        }
                        .font(.caption).foregroundStyle(.secondary)
                    }
                }
                let all = rows
                if all.isEmpty {
                    Text(!loaded ? "Reading…" : searching ? "Searching the conversations…" : !sessions.isEmpty || !query.isEmpty ? "Nothing matches."
                         : folderOnly ? "No conversation ran in \(folder.map { History.shortFolder($0) } ?? "this folder")." : "No Claude Code or Codex conversation was found on this Mac.")
                        .font(.callout).foregroundStyle(.secondary).padding(.top, 8)
                    Spacer()
                } else {
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 1) {
                            ForEach(all) { r in rowView(r).id(r.id) }
                        }
                    }
                }
                Divider()
                // The keys as keycaps (the shortcuts panel's own).
                HStack(spacing: 4) {
                    Kbd(key: "↑"); Kbd(key: "↓"); Text("pick").padding(.trailing, 8)
                    Kbd(key: "↩"); Text("resume").padding(.trailing, 8)
                    Kbd(key: "⌘"); Kbd(key: "↩"); Text("fork").padding(.trailing, 8)
                    Kbd(key: "⎋"); Text("back")
                }
                .font(.caption).foregroundStyle(.secondary).padding(.top, 2)
            }
            .padding(.horizontal, 12).padding(.bottom, 8)
        }
    }

    @ViewBuilder private func rowView(_ r: Row) -> some View {
        switch r {
        case .head(let day):
            // Section labels as on Needs you: caption, capitals, tertiary.
            Text(day.uppercased()).font(.caption2.weight(.semibold)).foregroundStyle(.tertiary).padding(.horizontal, 8).padding(.top, 12).padding(.bottom, 4)
        case .fold(let day, let n, let open):
            Button { if open { folds.remove(day) } else { folds.insert(day) } } label: {
                HStack(spacing: 6) {
                    Image(systemName: open ? "chevron.down" : "chevron.right").font(.caption2).imageScale(.small).frame(width: 22)
                    Text(n == 1 ? "1 automated run" : "\(n) automated runs").font(.callout)
                    Spacer()
                }
                // One gray row, as done and idle agents fold on Overview.
                .foregroundStyle(.secondary).padding(.horizontal, 8).frame(height: 28)
                .background(Color.primary.opacity(0.035), in: RoundedRectangle(cornerRadius: Radius.control))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain).padding(.vertical, 2)
            .help("Runs no one sat at: claude -p, the Agent SDK, codex exec. A search finds them too.")
        case .older:
            Button("Show \(Self.page) older") { limit = min(Self.maxLimit, limit + Self.page) }
                .buttonStyle(.link).frame(maxWidth: .infinity).padding(.vertical, 10)
        case .session(let s):
            row(s)
        }
    }

    /// One filter choice: plain secondary text, the chosen one on a gray fill.
    private func pill(_ label: String, on: Bool, tip: String, _ act: @escaping () -> Void) -> some View {
        Button(action: act) {
            Text(label).font(.callout).lineLimit(1)
                .foregroundStyle(on ? Color.primary : Color.secondary)
                .padding(.horizontal, 10).frame(height: 24)
                .background(on ? Color.primary.opacity(0.1) : Color.clear, in: RoundedRectangle(cornerRadius: Radius.control))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain).help(tip)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    /// An agent's mark: a gray monogram chip, as workspaces have (gray first: colour is for state only).
    private func badge(_ agent: String, chosen: Bool) -> some View {
        Text(agent == "claude" ? "C" : agent == "codex" ? "X" : "?")
            .font(.caption2.weight(.semibold))
            .foregroundStyle(chosen ? Color.white : Color.primary.opacity(0.7))
            .frame(width: 22, height: 22)
            .background(chosen ? Color.white.opacity(0.22) : Color.primary.opacity(0.1), in: RoundedRectangle(cornerRadius: Radius.control))
            .help(History.name(agent))
    }

    /// A match line with the first word found marked, cut so the word shows.
    private func matchText(_ m: String) -> AttributedString {
        let words = History.words(query)
        let ns = m as NSString
        var first: NSRange?
        for w in words {
            let r = ns.range(of: w, options: .caseInsensitive)
            if r.location != NSNotFound, first.map({ r.location < $0.location }) ?? true { first = r }
        }
        guard let hit = first else { return AttributedString(m) }
        var pre = ns.substring(to: hit.location)
        if pre.count > 24 { pre = "…" + String(pre.suffix(24)).trimmingCharacters(in: .whitespaces) + " " }
        var word = AttributedString(ns.substring(with: hit))
        word.backgroundColor = Color(nsColor: FindColor.mark)
        return AttributedString(pre) + word + AttributedString(ns.substring(from: hit.location + hit.length))
    }

    private func row(_ s: HistorySession) -> some View {
        let chosen = current?.id == s.id
        let open = openTab(s) != nil
        // Chosen as on Needs you: the accent fill, white text.
        let second = chosen ? Color.white.opacity(0.8) : Color.secondary
        return Button { pickRow(s.id) } label: {
            HStack(alignment: .top, spacing: 10) {
                badge(s.agent, chosen: chosen)
                VStack(alignment: .leading, spacing: 1) {
                    HStack(spacing: 8) {
                        Text(s.shownTitle).fontWeight(.semibold).lineLimit(1).truncationMode(.tail)
                        Spacer(minLength: 4)
                        Text(s.at.formatted(date: .omitted, time: .shortened)).font(.caption).monospacedDigit()
                            .foregroundStyle(chosen ? Color.white.opacity(0.8) : Color(nsColor: .tertiaryLabelColor))
                    }
                    HStack(spacing: 6) {
                        if open {
                            Text("Open").font(.caption2.weight(.semibold)).padding(.horizontal, 5).frame(height: 16)
                                .background(chosen ? Color.white.opacity(0.22) : Color.primary.opacity(0.08), in: Capsule())
                                .help("Running in a tab now")
                        }
                        Text([History.projectName(s.cwd).isEmpty ? "no folder" : History.projectName(s.cwd), s.branch].compactMap { $0 }.joined(separator: " · "))
                            .font(.caption).lineLimit(1).truncationMode(.tail)
                    }
                    .foregroundStyle(second)
                    .help(s.cwd ?? "")
                    // A search's hit in what was written: the line that has it, the word marked (the find colour).
                    if let m = s.match {
                        Text(matchText(m)).font(.caption).foregroundStyle(second).lineLimit(1).truncationMode(.tail)
                    }
                }
            }
            .foregroundStyle(chosen ? Color.white : Color.primary)
            .padding(.horizontal, 12).padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(chosen ? Color.accentColor : Color.clear, in: RoundedRectangle(cornerRadius: Radius.control))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }

    private func meta(_ s: HistorySession) -> String {
        var parts = [History.name(s.agent), History.shortFolder(s.cwd)]
        if let b = info?.branch ?? s.branch { parts.append(b) }
        let end = s.at.formatted(date: .omitted, time: .shortened)
        if let start = info?.started {
            let a = History.day(start, now: Date()), b = History.day(s.at, now: Date())
            parts.append(a == b ? "\(b) \(start.formatted(date: .omitted, time: .shortened))–\(end)" : "\(a) \(start.formatted(date: .omitted, time: .shortened)) – \(b) \(end)")
            if let l = History.length(s.at.timeIntervalSince(start)) { parts.append(l) }
        } else {
            parts.append("\(History.day(s.at, now: Date())) \(end)")
        }
        if let n = info?.messages { parts.append(n == 1 ? "1 message" : "\(n) messages") }
        return parts.joined(separator: " · ")
    }

    @ViewBuilder private var detail: some View {
        if let s = current {
            let words = previewWords.map { History.words($0) } ?? []
            let p = previewOf == "\(s.id)|\(previewWords ?? "")" ? preview : nil
            let turns = p?.turns ?? []
            // What each message shows: what you typed without the picture stand-ins.
            let shownText = { (t: HistoryTurn) in t.user ? History.imagesOut(t.text).text : t.text }
            // Every place a word is, (message, which one in it), in order: "n of m" counts these, ▲▼ step through them.
            let hits: [(turn: Int, mark: Int)] = words.isEmpty ? [] : turns.indices.flatMap { i -> [(turn: Int, mark: Int)] in
                guard turns[i].hit else { return [] }
                let n = History.hitRanges(shownText(turns[i]), words: words).count
                return n == 0 ? [(turn: i, mark: -1)] : (0..<n).map { (turn: i, mark: $0) }
            }
            let at = hits.isEmpty ? 0 : min(hitAt, hits.count - 1)
            let cur = hits.isEmpty ? -1 : hits[at].turn
            let curMark = hits.isEmpty ? -1 : hits[at].mark
            // With a hit: drawn from the message before it, so the hit is near the top; "Show earlier" draws them all.
            let from = showEarlier || cur <= 0 ? 0 : cur - 1
            VStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: 6) {
                    Text(s.shownTitle).font(.title3.weight(.semibold)).lineLimit(2).frame(maxWidth: Self.textWidth + 120, alignment: .leading)
                    Text(meta(s)).font(.callout).monospacedDigit().foregroundStyle(.secondary).lineLimit(1).help(s.cwd ?? "")
                    // What was done, as the conversation's own step chips.
                    let chips = [info?.edited.flatMap { $0 > 0 ? ToolChip(symbol: "pencil", text: $0 == 1 ? "Edited 1 file" : "Edited \($0) files") : nil },
                                 info?.commands.flatMap { $0 > 0 ? ToolChip(symbol: "apple.terminal", text: $0 == 1 ? "Ran 1 command" : "Ran \($0) commands") : nil }].compactMap { $0 }
                    if !chips.isEmpty {
                        HStack(spacing: 6) { ForEach(chips) { ChipView(chip: $0) } }
                    }
                    HStack(spacing: 8) {
                        if let open = openTab(s) {
                            // Already running in a tab: a second copy of the same conversation would split it.
                            Button("Go to tab “\(open.tab.label)”") { model.select(tab: open.tab, in: open.ws); model.screen = .tab }
                                .buttonStyle(.borderedProminent)
                                .help("This conversation is open in \(open.ws.label) now (Enter)")
                        } else if let argv = History.resume(s) {
                            Button("Resume in a new tab") { model.newTab(running: History.line(argv), cwd: s.cwd, label: s.shownTitle) }
                                .buttonStyle(.borderedProminent).disabled(!model.layoutEnabled || model.workspace == nil)
                                .help(model.workspace == nil ? "Open a workspace first: the new tab goes in it"
                                      : !model.layoutEnabled ? "This workspace does not take new tabs from Flockbook"
                                      : "Opens a new tab in \(History.shortFolder(s.cwd)) and runs: \(History.line(argv)) (Enter)")
                        }
                        if let argv = History.fork(s) {
                            Button("Fork") { model.newTab(running: History.line(argv), cwd: s.cwd, label: "Fork: " + s.shownTitle) }
                                .disabled(!model.layoutEnabled || model.workspace == nil)
                                .help("A new conversation that starts from this one, in a new tab. This one stays as it is. (⌘Enter)")
                        }
                        Button(copied == s.id ? "Copied" : "Copy ID") {
                            NSPasteboard.general.clearContents()
                            NSPasteboard.general.setString(s.sessionID, forType: .string)
                            copied = s.id
                            Task { try? await Task.sleep(for: .seconds(2)); if copied == s.id { copied = nil } }
                        }
                        .help("Copies this conversation's id, to resume it yourself in a terminal with the agent's own command")
                        let pinned = History.pins(pinsData).contains { $0.id == s.id }
                        Button(pinned ? "Unpin" : "Pin") { togglePin(s) }
                            .help(pinned ? "Take it off the top of the list" : "Keep it at the top of the list")
                    }
                    .padding(.top, 4)
                }
                .padding(.horizontal, 24).padding(.bottom, 12)
                Divider()
                if previewWords != nil, p != nil {
                    HStack(spacing: 10) {
                        Text(hits.isEmpty ? "No message here has “\(query)”" : "\(at + 1) of \(hits.count) \(hits.count == 1 ? "match" : "matches") for “\(query)”")
                        if hits.count > 1 {
                            Button { hitAt = (at - 1 + hits.count) % hits.count; showEarlier = false } label: { Image(systemName: "chevron.up") }.buttonStyle(.borderless).help("The match before")
                            Button { hitAt = (at + 1) % hits.count; showEarlier = false } label: { Image(systemName: "chevron.down") }.buttonStyle(.borderless).help("The match after")
                        }
                        Spacer()
                        Button("Jump to end") { endOf = s.id }.buttonStyle(.link)
                    }
                    .font(.callout).monospacedDigit().padding(.horizontal, 24).frame(height: 32)
                    .background(Color.primary.opacity(0.035))
                    Divider()
                }
                ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 20) {
                        if p?.earlier == true || from > 0 {
                            VStack(alignment: .leading, spacing: 4) {
                                if let first = info?.first, first != s.shownTitle {
                                    Text("Started with: “\(first)”").font(.callout).foregroundStyle(.secondary).lineLimit(1)
                                }
                                if from > 0 {
                                    Button(from == 1 ? "Show 1 earlier message" : "Show \(from) earlier messages") { showEarlier = true }.buttonStyle(.link)
                                } else if p?.earlier == true {
                                    Text("Earlier messages are not shown here. Resume the conversation to see it all.").font(.callout).foregroundStyle(.secondary)
                                }
                            }
                        }
                        if p == nil {
                            Text("Reading…").font(.callout).foregroundStyle(.secondary)
                        } else if turns.isEmpty {
                            Text("No messages in this conversation.").font(.callout).foregroundStyle(.secondary)
                        }
                        ForEach(turns.indices.filter { $0 >= from }, id: \.self) { i in
                            let t = turns[i]
                            let text = shownText(t)
                            let marks = words.isEmpty ? [] : History.hitRanges(text, words: words).enumerated().map { j, r in
                                FindMark(start: r.start, end: r.end, current: i == cur && j == curMark)
                            }
                            // Drawn as the chat draws them: what you typed in the gray bubble on the right, the agent's
                            // reply as plain prose (Markdown), the words marked in the find colours.
                            // The match shown: a ring around it (around the bubble itself, not the row's width).
                            Group {
                                if t.user {
                                    let pictures = History.imagesOut(t.text).images
                                    UserBubble(text: text, size: readingSize, marks: marks,
                                               caption: pictures == 0 ? nil : pictures == 1 ? "1 image" : "\(pictures) images")
                                        .overlay {
                                            if i == cur { RoundedRectangle(cornerRadius: Radius.bubble + 4).strokeBorder(Color.accentColor.opacity(0.6)).padding(-4) }
                                        }
                                        .frame(maxWidth: .infinity, alignment: .trailing)
                                } else {
                                    MarkdownView(text: t.text, marks: marks)
                                        .padding(i == cur ? 8 : 0)
                                        .overlay {
                                            if i == cur { RoundedRectangle(cornerRadius: Radius.card).strokeBorder(Color.accentColor.opacity(0.6)) }
                                        }
                                }
                            }
                            .frame(maxWidth: Self.textWidth, alignment: .leading)
                            .id(t.id)
                        }
                        if p?.later == true {
                            Button("Later messages: jump to the end") { endOf = s.id }.buttonStyle(.link)
                        }
                    }
                    .padding(.horizontal, 24).padding(.vertical, 16)
                }
                // A hit: in view at the top. Else the newest message, as in a chat; older ones are above it.
                .onChange(of: "\(previewOf ?? "")|\(cur)") { _, _ in
                    guard p != nil else { return }
                    if cur >= 0 { proxy.scrollTo(turns[max(0, cur - 1)].id, anchor: .top) }
                    else if let last = turns.last { proxy.scrollTo(last.id, anchor: .bottom) }
                }
                }
            }
        } else {
            Color.clear
        }
    }
}

/// Settings > General > History.
struct HistoryGroup: View {
    @AppStorage(History.onKey, store: AppDefaults.store) private var on = true
    static let about = "A screen beside Overview (⌘⇧H) with the Claude Code and Codex conversations kept on this Mac. Files are only read."

    var body: some View {
        SettingsGroup("History", note: Self.about) {
            SettingsRow("History") {
                Picker("History", selection: $on) { Text("Off").tag(false); Text("On").tag(true) }
                    .pickerStyle(.segmented).labelsHidden().fixedSize()
            }
            .settingsControl(.history)
        }
    }
}
