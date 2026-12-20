import AppKit
import HerdrKit
import SwiftUI

/// The History screen: the conversations Claude Code and Codex kept on this Mac (the same reading as the mod's
/// History screen). The list on the left (search, this folder or all, by day); the picked one on the right: its last
/// messages, read only, with Resume (a new tab that runs the agent's own resume command), Fork and Copy ID.
/// Files are read only while the screen shows, off the main actor.
struct HistoryView: View {
    @Environment(AppModel.self) private var model
    @AppStorage(History.onKey, store: AppDefaults.store) private var on = true
    @State private var sessions: [HistorySession] = []
    @State private var loaded = false
    @State private var typed = ""
    @State private var folderOnly = false
    @State private var picked: String?
    @State private var turns: [HistoryTurn] = []
    @State private var earlier = false
    @State private var turnsOf: String?
    @State private var copied: String?
    /// The list stopped at its limit: older conversations exist (found by a search).
    @State private var more = false
    /// "claude", "codex", or nil for both.
    @State private var agentOnly: String?
    /// What a search found in every log, text included; nil while nothing is typed or the search has not ended.
    @State private var found: [HistorySession]?
    @State private var searching = false

    /// The folder "This folder" means: the shown tab's.
    private var folder: String? { model.tab?.panes.first?.cwd }
    /// The list for what is typed: the search's answer once it is in; while it runs, its hits so far and the loaded
    /// ones whose title, folder or id match, newest first.
    private var shown: [HistorySession] {
        let base: [HistorySession]
        if typed.trimmingCharacters(in: .whitespaces).isEmpty { base = sessions }
        else if let found, !searching { base = found }
        else {
            let hits = found ?? []
            let seen = Set(hits.map(\.id))
            base = (hits + History.filtered(sessions, typed: typed).filter { !seen.contains($0.id) }).sorted { $0.at > $1.at }
        }
        return agentOnly.map { a in base.filter { $0.agent == a } } ?? base   // the readers already took only that agent
    }
    private var current: HistorySession? { shown.first { $0.id == picked } ?? shown.first }

    var body: some View {
        Group {
            if on {
                HStack(spacing: 0) {
                    list.frame(width: 340)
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
        .task(id: "\(on) \(folderOnly) \(folderOnly ? folder ?? "" : "") \(agentOnly ?? "")") {
            guard on else { return }
            while !Task.isCancelled {
                let want = folderOnly ? folder : nil
                if folderOnly, want == nil { sessions = []; more = false } else { (sessions, more) = await Self.listing(folder: want, agent: agentOnly) }
                loaded = true
                try? await Task.sleep(for: .seconds(30))
            }
        }
        // A search reads every log (the conversations' text too), a moment after the typing stops.
        .task(id: "\(typed) \(folderOnly) \(folderOnly ? folder ?? "" : "") \(agentOnly ?? "")") {
            let q = typed.trimmingCharacters(in: .whitespaces)
            found = nil
            guard on, !q.isEmpty else { searching = false; return }
            try? await Task.sleep(for: .milliseconds(350))
            if Task.isCancelled { return }
            searching = true
            // Hits show as they are found; "Searching…" stays until every log was read.
            for await r in Self.search(q, folder: folderOnly ? folder : nil, agent: agentOnly) {
                if Task.isCancelled { return }
                found = r
            }
            if Task.isCancelled { return }
            if found == nil { found = [] }
            searching = false
        }
        // A conversation chosen in the palette (⌘K): shown here, whatever was typed or chosen before.
        .onChange(of: model.historyPick, initial: true) { _, pick in
            guard let pick else { return }
            typed = ""; folderOnly = false; picked = pick
            model.historyPick = nil
        }
        .task(id: current?.id) {
            guard let s = current else { turns = []; turnsOf = nil; return }
            if turnsOf == s.id { return }
            turns = []; earlier = false; turnsOf = nil
            let r = await Self.readTurns(path: s.path, agent: s.agent)
            if Task.isCancelled { return }
            turns = r.turns; earlier = r.earlier; turnsOf = s.id
        }
    }

    nonisolated static func listing(folder: String?, agent: String?) async -> (sessions: [HistorySession], more: Bool) {
        await Task.detached(priority: .userInitiated) {
            History.listing(claudeProjects: SessionLog.defaultDir(agent: "claude"), codexSessions: SessionLog.defaultDir(agent: "codex"), folder: folder, agent: agent)
        }.value
    }
    /// The search's hits so far, each time more are found; the stream ends when every log was read.
    nonisolated static func search(_ typed: String, folder: String?, agent: String?) -> AsyncStream<[HistorySession]> {
        AsyncStream { go in
            let task = Task.detached(priority: .userInitiated) {
                _ = History.search(claudeProjects: SessionLog.defaultDir(agent: "claude"), codexSessions: SessionLog.defaultDir(agent: "codex"),
                                   folder: folder, agent: agent, typed: typed, cancelled: { Task.isCancelled }, progress: { go.yield($0) })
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
    nonisolated static func readTurns(path: String, agent: String) async -> (turns: [HistoryTurn], earlier: Bool) {
        await Task.detached(priority: .userInitiated) { History.turns(path: path, agent: agent) }.value
    }

    private var countText: String {
        if !loaded { return "" }
        if !typed.trimmingCharacters(in: .whitespaces).isEmpty {
            if searching { return "Searching…" }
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

    private var list: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("History").font(.title2.bold())
                Spacer()
                Text(countText).foregroundStyle(.secondary)
                    .help(more && typed.isEmpty ? "Only the newest \(History.defaultLimit) are listed. A search looks in all of them." : "")
            }
            TextField("Search titles and what was said", text: $typed).textFieldStyle(.roundedBorder)
            HStack(spacing: 8) {
                Picker("Folders", selection: $folderOnly) { Text("All folders").tag(false); Text("This folder").tag(true) }
                    .pickerStyle(.segmented).labelsHidden().fixedSize()
                    .help(folder.map { "This folder: \(History.shortFolder($0)), the shown tab's folder" } ?? "This folder: the shown tab has none")
                Picker("Agent", selection: $agentOnly) {
                    Text("All agents").tag(String?.none); Text("Claude Code").tag(String?.some("claude")); Text("Codex").tag(String?.some("codex"))
                }
                .labelsHidden().fixedSize()
            }
            let groups = History.byDay(shown, now: Date())
            if groups.isEmpty {
                Text(!loaded ? "Reading…" : searching ? "Searching the conversations…" : !sessions.isEmpty ? "Nothing matches."
                     : folderOnly ? "No conversation ran in \(folder.map { History.shortFolder($0) } ?? "this folder")." : "No Claude Code or Codex conversation was found on this Mac.")
                    .font(.callout).foregroundStyle(.secondary).padding(.top, 8)
                Spacer()
            } else {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 1) {
                        ForEach(groups, id: \.day) { g in
                            Text(g.day).font(.caption.weight(.semibold)).foregroundStyle(.secondary).padding(.horizontal, 10).padding(.top, 10).padding(.bottom, 4)
                            ForEach(g.items) { s in row(s) }
                        }
                    }
                }
            }
        }
        .padding(.horizontal, 12).padding(.bottom, 8)
    }

    private func row(_ s: HistorySession) -> some View {
        let chosen = current?.id == s.id
        return Button { picked = s.id } label: {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 8) {
                    Text(s.shownTitle).lineLimit(1).truncationMode(.tail).foregroundStyle(.primary)
                    Spacer(minLength: 4)
                    Text(s.at.formatted(date: .omitted, time: .shortened)).font(.caption).foregroundStyle(.secondary)
                }
                Text("\(History.name(s.agent)) · \(History.shortFolder(s.cwd))").font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.head)
                // A search's hit in what was written: the line that has it.
                if let m = s.match {
                    Text(m).font(.caption).foregroundStyle(.secondary).italic().lineLimit(1).truncationMode(.tail)
                }
            }
            .padding(.horizontal, 10).frame(height: s.match == nil ? 52 : 68)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(chosen ? Color.primary.opacity(0.10) : Color.clear, in: RoundedRectangle(cornerRadius: 8))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }

    @ViewBuilder private var detail: some View {
        if let s = current {
            VStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: 6) {
                    Text(s.shownTitle).font(.title3.bold()).lineLimit(1)
                    Text("\(History.name(s.agent)) · \(History.shortFolder(s.cwd)) · \(History.day(s.at, now: Date())) \(s.at.formatted(date: .omitted, time: .shortened))")
                        .font(.callout).foregroundStyle(.secondary).lineLimit(1)
                    HStack(spacing: 8) {
                        if let open = openTab(s) {
                            // Already running in a tab: a second copy of the same conversation would split it.
                            Button("Go to its tab") { model.select(tab: open.tab, in: open.ws); model.screen = .tab }
                                .buttonStyle(.borderedProminent)
                                .help("This conversation is open in \(open.ws.label) now")
                        } else if let argv = History.resume(s) {
                            Button("Resume in a new tab") { model.newTab(running: History.line(argv), cwd: s.cwd, label: s.shownTitle) }
                                .buttonStyle(.borderedProminent).disabled(!model.layoutEnabled || model.workspace == nil)
                                .help(model.workspace == nil ? "Open a workspace first: the new tab goes in it"
                                      : !model.layoutEnabled ? "This workspace does not take new tabs from Flockbook"
                                      : "Opens a new tab in \(History.shortFolder(s.cwd)) and runs: \(History.line(argv))")
                        }
                        if let argv = History.fork(s) {
                            Button("Fork") { model.newTab(running: History.line(argv), cwd: s.cwd, label: "Fork: " + s.shownTitle) }
                                .disabled(!model.layoutEnabled || model.workspace == nil)
                                .help("A new conversation that starts from this one, in a new tab. This one stays as it is.")
                        }
                        Button(copied == s.id ? "Copied" : "Copy ID") {
                            NSPasteboard.general.clearContents()
                            NSPasteboard.general.setString(s.sessionID, forType: .string)
                            copied = s.id
                        }
                        .help("Copies this conversation's id, to resume it yourself in a terminal with the agent's own command")
                    }
                    .padding(.top, 4)
                }
                .padding(.horizontal, 24).padding(.bottom, 12)
                Divider()
                ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 14) {
                        if earlier {
                            Text("Earlier messages are not shown here. Resume the conversation to see it all.").font(.callout).foregroundStyle(.secondary)
                        }
                        if turnsOf != s.id {
                            Text("Reading…").font(.callout).foregroundStyle(.secondary)
                        } else if turns.isEmpty {
                            Text("No messages in this conversation.").font(.callout).foregroundStyle(.secondary)
                        }
                        ForEach(turnsOf == s.id ? turns : []) { t in
                            VStack(alignment: .leading, spacing: 3) {
                                Text(t.user ? "You" : History.name(s.agent)).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                                // The agent's reply as Markdown (the chat's own view); what you typed stays as typed.
                                if t.user {
                                    Text(t.text).textSelection(.enabled)
                                        .padding(.horizontal, 10).padding(.vertical, 6)
                                        .background(Color.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 10))
                                } else {
                                    MarkdownView(text: t.text)
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .id(t.id)
                        }
                    }
                    .padding(.horizontal, 24).padding(.vertical, 12)
                }
                // The newest message first in view, as in a chat; older ones are above it.
                .onChange(of: turnsOf) { _, now in
                    if now == s.id, let last = turns.last { proxy.scrollTo(last.id, anchor: .bottom) }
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
