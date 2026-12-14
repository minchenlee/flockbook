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

    /// The folder "This folder" means: the shown tab's.
    private var folder: String? { model.tab?.panes.first?.cwd }
    private var shown: [HistorySession] { History.filtered(sessions, typed: typed) }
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
        .task(id: "\(on) \(folderOnly) \(folderOnly ? folder ?? "" : "")") {
            guard on else { return }
            while !Task.isCancelled {
                let want = folderOnly ? folder : nil
                if folderOnly, want == nil { sessions = [] } else { sessions = await Self.read(folder: want) }
                loaded = true
                try? await Task.sleep(for: .seconds(30))
            }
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

    nonisolated static func read(folder: String?) async -> [HistorySession] {
        await Task.detached(priority: .userInitiated) {
            History.list(claudeProjects: SessionLog.defaultDir(agent: "claude"), codexSessions: SessionLog.defaultDir(agent: "codex"), folder: folder)
        }.value
    }
    nonisolated static func readTurns(path: String, agent: String) async -> (turns: [HistoryTurn], earlier: Bool) {
        await Task.detached(priority: .userInitiated) { History.turns(path: path, agent: agent) }.value
    }

    private var list: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("History").font(.title2.bold())
                Spacer()
                Text(shown.count == 1 ? "1 conversation" : "\(shown.count) conversations").foregroundStyle(.secondary)
            }
            TextField("Search conversations", text: $typed).textFieldStyle(.roundedBorder)
            Picker("Folders", selection: $folderOnly) { Text("All folders").tag(false); Text("This folder").tag(true) }
                .pickerStyle(.segmented).labelsHidden().fixedSize()
                .help(folder.map { "This folder: \(History.shortFolder($0)), the shown tab's folder" } ?? "This folder: the shown tab has none")
            let groups = History.byDay(shown, now: Date())
            if groups.isEmpty {
                Text(!loaded ? "Reading…" : !sessions.isEmpty ? "Nothing matches."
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
            }
            .padding(.horizontal, 10).frame(height: 52)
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
                        if let argv = History.resume(s) {
                            Button("Resume in a new tab") { model.newTab(running: History.line(argv), cwd: s.cwd) }
                                .buttonStyle(.borderedProminent).disabled(!model.layoutEnabled || model.workspace == nil)
                                .help("Opens a new tab in \(History.shortFolder(s.cwd)) and runs: \(History.line(argv))")
                        }
                        if let argv = History.fork(s) {
                            Button("Fork") { model.newTab(running: History.line(argv), cwd: s.cwd) }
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
                        }
                    }
                    .padding(.horizontal, 24).padding(.vertical, 12)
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
