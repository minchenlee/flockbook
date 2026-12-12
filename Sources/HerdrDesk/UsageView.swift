import HerdrKit
import Observation
import SwiftUI

/// The usage left of the Claude Code and Codex accounts on this Mac (`Usage.swift` in the kit; the mod shows the same
/// from its helper's `quota`). Only what the provider reports, read from files: Claude Code's from the status line
/// records (Settings > Agents > Status line must be on), Codex's from its own logs. Nothing is estimated or sent.
/// Read once a minute, and only in a real launch (`start`); Settings > General > Usage turns it off.
@MainActor @Observable
final class UsageModel {
    private(set) var readings: [UsageReading] = []
    private(set) var on = UsageModel.stored(Usage.onKey)
    /// The clock the ages count from: when the files were last read.
    private(set) var now = Int(Date().timeIntervalSince1970)
    @ObservationIgnored private var loop: Task<Void, Never>?
    @ObservationIgnored private var observer: NSObjectProtocol?
    @ObservationIgnored private var notices = UsageNotices()

    /// Both switches are on unless stored off.
    static func stored(_ key: String) -> Bool { AppDefaults.store.object(forKey: key) as? Bool ?? true }

    init(readings: [UsageReading] = []) { self.readings = readings }

    /// The accounts to draw; none while off.
    var shown: [UsageReading] { on ? readings : [] }
    /// The reading for an agent kind ("claude", "codex"); nil without one, or while off.
    func reading(kind: String?) -> UsageReading? { shown.first { $0.agent == kind } }

    func start() {
        guard loop == nil else { return }
        observer = NotificationCenter.default.addObserver(forName: UserDefaults.didChangeNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.settingsMayHaveChanged() }
        }
        loop = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                await self?.tick()
                try? await Task.sleep(for: .seconds(60))
            }
        }
    }

    private func settingsMayHaveChanged() {
        let v = Self.stored(Usage.onKey)
        guard v != on else { return }
        on = v
        if v { Task { @MainActor [weak self] in await self?.tick() } } else { readings = [] }
    }

    /// Reads the files (off the main thread) and tells a low level once. Off: nothing is read.
    func tick() async {
        guard on else { return }
        let claude = StatusLineSetup.live.folder.url
        let codex = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".codex/sessions", isDirectory: true)
        let got = await Task.detached(priority: .utility) {
            [Usage.claudeLatest(folder: claude), Usage.codexLatest(sessions: codex)].compactMap { $0 }
        }.value
        guard on else { return }
        now = Int(Date().timeIntervalSince1970)
        if got != readings { readings = got }
        let told = notices.next(got, now: now)
        guard Self.stored(Usage.noticeKey) else { return }
        for n in told { Notifier.shared.tell(id: n.id, title: n.title, body: n.body) }
    }
}

/// Two rings, one inside the other: the week outside, five hours inside. The arc is the share left, clockwise from
/// the top, to the nearest 5%; orange under 20%. A reading older than ten minutes is dim.
struct UsageRings: View {
    let reading: UsageReading
    var size: CGFloat = 18
    let now: Int

    var body: some View {
        let r = reading.rings
        ZStack {
            ring(r.outer, inset: 0)
            if r.inner != nil { ring(r.inner, inset: size * 0.2) }
        }
        .frame(width: size, height: size)
        .opacity(reading.stale(now: now) ? 0.55 : 1)
        .accessibilityElement()
        .accessibilityLabel(reading.tip(now: now))
    }

    private func ring(_ w: UsageWindow?, inset: CGFloat) -> some View {
        let line = size * 0.12
        return ZStack {
            Circle().stroke(Color.primary.opacity(0.15), lineWidth: line)
            if let w {
                Circle().trim(from: 0, to: CGFloat(Usage.step(w.left)))
                    .stroke(w.left < 20 ? Color.orange : Color.primary, style: StrokeStyle(lineWidth: line, lineCap: .round))
                    .rotationEffect(.degrees(-90))
            }
        }
        .padding(inset + line / 2)
    }
}

/// The Overview's row: each account's rings on the left, its numbers on the right. Nothing without a reading.
struct UsageRow: View {
    let usage: UsageModel

    var body: some View {
        let list = usage.shown
        if !list.isEmpty {
            HStack(spacing: 10) {
                ForEach(list, id: \.agent) { r in
                    HStack(spacing: 10) {
                        UsageRings(reading: r, size: 22, now: usage.now)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(Usage.name(r.agent)).font(.callout.weight(.semibold))
                            Text(r.text + (r.stale(now: usage.now) ? " · old" : "")).font(.caption).foregroundStyle(.secondary).monospacedDigit()
                        }
                    }
                    .padding(.horizontal, 12).padding(.vertical, 8)
                    .background { GlassReader { RoundedRectangle(cornerRadius: Radius.card).fill($0.card) } }
                    .overlay(RoundedRectangle(cornerRadius: Radius.card).stroke(Color.primary.opacity(0.09)))
                    .help(r.tip(now: usage.now))
                }
            }
        }
    }
}

/// Settings > General > Usage: the rings and the row on or off, and the low-usage notice (shown while Usage is on).
struct UsageGroup: View {
    @AppStorage(Usage.onKey, store: AppDefaults.store) private var on = true
    @AppStorage(Usage.noticeKey, store: AppDefaults.store) private var notice = true
    static let about = "What is left of your Claude Code and Codex limits: two rings in the toolbar and a row on the Overview. Only the numbers the provider reports, read from files on this Mac; nothing is estimated or sent. Claude Code reports them through its status line (Agents > Status line). Off: nothing is read. The notice comes when 20%, 10% and 5% of a limit is left."

    var body: some View {
        SettingsGroup("Usage", note: Self.about) {
            SettingsRow("Usage") {
                Picker("Usage", selection: $on) { Text("Off").tag(false); Text("On").tag(true) }
                    .pickerStyle(.segmented).labelsHidden().fixedSize()
            }
            .settingsControl(.usage)
            if on {
                SettingsRow("Low usage notice") {
                    Picker("Low usage notice", selection: $notice) { Text("Off").tag(false); Text("On").tag(true) }
                        .pickerStyle(.segmented).labelsHidden().fixedSize()
                }
                .settingsControl(.usageNotice)
            }
        }
    }
}
