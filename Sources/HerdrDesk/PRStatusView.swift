import HerdrKit
import SwiftUI

/// The status of the pull requests the Resources panel shows (the mod's prstatus.js): asked from the person's own
/// `gh`, one at a time, each at most once a minute, kept in memory only.
@MainActor @Observable
final class PRStatusModel {
    struct Entry: Equatable {
        var at: Date
        var status: PRStatus?
        /// Why there is no status, in a few words.
        var why: String?
    }
    private(set) var entries: [String: Entry] = [:]
    @ObservationIgnored private var busy = false
    /// Test hook: in place of `gh`.
    @ObservationIgnored var fetchHook: ((String) async -> Result<PRStatus, PRStatus.Failure>)?

    func entry(_ target: String) -> Entry? { PRStatus.ref(target).flatMap { entries[$0.url] } }

    /// Asks about the first of `targets` (pull request addresses, newest first) that is due. One each call.
    func poll(_ targets: [String], now: Date = Date()) async {
        guard !busy else { return }
        var seen = Set<String>()
        let urls = targets.compactMap { PRStatus.ref($0)?.url }.filter { seen.insert($0).inserted }.prefix(PRStatus.most)
        guard let due = urls.first(where: { now.timeIntervalSince(entries[$0]?.at ?? .distantPast) >= PRStatus.again }) else { return }
        busy = true
        defer { busy = false }
        let result: Result<PRStatus, PRStatus.Failure>
        if let fetchHook { result = await fetchHook(due) } else { result = await PRStatus.fetch(url: due) }
        switch result {
        case .success(let s): entries[due] = Entry(at: now, status: s, why: nil)
        // A failure keeps the last answer (shown as it was); with none, the reason shows.
        case .failure(let f): entries[due] = Entry(at: now, status: entries[due]?.status, why: f.text)
        }
    }
}

extension PRStatus.Tone {
    var color: Color {
        switch self {
        case .bad: .orange
        case .wait: .yellow
        case .good: .green
        case .plain: .secondary
        }
    }
}

/// The small line of a pull request's row: a mark and the words; a click shows the details in place.
struct PRStatusLine: View {
    let status: PRStatus
    let open: Bool
    let toggle: () -> Void

    var body: some View {
        Button(action: toggle) {
            HStack(spacing: 5) {
                Circle().fill(status.tone.color).frame(width: 7, height: 7).accessibilityHidden(true)
                Text(status.line).font(.subheadline).foregroundStyle(.secondary).lineLimit(1).truncationMode(.tail)
                Spacer(minLength: 2)
                Image(systemName: open ? "chevron.down" : "chevron.right").font(.caption2).foregroundStyle(.secondary)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(open ? "Hide the details" : "Show the details")
        .accessibilityLabel("Pull request status: \(status.line)")
    }
}

/// The details under the line: the failing checks, the comments not resolved, and "Hand to agent".
struct PRStatusDetails: View {
    let status: PRStatus
    let handed: Bool
    let hand: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            ForEach(status.notes, id: \.self) { Text($0).font(.subheadline) }
            if status.failed > 0 { Text("Failing checks").font(.caption.weight(.semibold)).foregroundStyle(.secondary).padding(.top, 2) }
            ForEach(Array(status.failing.enumerated()), id: \.offset) { _, c in
                HStack(spacing: 6) {
                    Circle().fill(Color.orange).frame(width: 6, height: 6).accessibilityHidden(true)
                    Text(c.name).font(.subheadline).lineLimit(1).truncationMode(.tail)
                }
            }
            if status.failed > status.failing.count {
                Text("and \(status.failed - status.failing.count) more failing").font(.subheadline).foregroundStyle(.secondary)
            }
            if status.unresolved > 0 { Text("Unresolved review comments").font(.caption.weight(.semibold)).foregroundStyle(.secondary).padding(.top, 2) }
            ForEach(Array(status.threads.enumerated()), id: \.offset) { _, t in
                VStack(alignment: .leading, spacing: 0) {
                    Text("\(t.path ?? "(no file)")\(t.line.map { ":\($0)" } ?? "")\(t.outdated ? " · outdated" : "")")
                        .font(.caption.monospaced()).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                    Text("\(t.author.map { "\($0): " } ?? "")\(t.text)").font(.subheadline).lineLimit(3)
                }
            }
            if status.unresolved > status.threads.count {
                Text("and \(status.unresolved - status.threads.count) more unresolved").font(.subheadline).foregroundStyle(.secondary)
            }
            if status.needsWork {
                Button("Hand to agent", action: hand).controlSize(.small).padding(.top, 3)
                    .help("Puts what is wrong in the reply box. Nothing is sent.")
                if handed { Text("In the reply box. Read it, then send.").font(.subheadline).foregroundStyle(.secondary) }
            } else {
                Text(status.state == "open" ? "Nothing waits on this pull request." : "This pull request is not open.").font(.subheadline).foregroundStyle(.secondary)
            }
        }
        .padding(.top, 4)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Settings > General > PR status.
struct PRStatusGroup: View {
    @AppStorage(PRStatus.onKey, store: AppDefaults.store) private var on = true
    static let about = "In Resources, each pull request shows its checks, its review state and its unresolved review comments. Flockbook asks your own gh, only while the panel shows a pull request. Off: gh is never run."

    var body: some View {
        SettingsGroup("PR status", note: Self.about) {
            SettingsRow("PR status") {
                Picker("PR status", selection: $on) { Text("Off").tag(false); Text("On").tag(true) }
                    .pickerStyle(.segmented).labelsHidden().fixedSize()
            }
            .settingsControl(.prStatus)
        }
    }
}
