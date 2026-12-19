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
    /// Codex's limits that are one model's own, for the card.
    private(set) var models: [ModelUsage] = []
    /// The account the toolbar shows: "auto", "claude" or "codex" (the card's Pin).
    private(set) var pin = AppDefaults.store.string(forKey: Usage.pinKey) ?? "auto"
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
    /// The account the toolbar shows for the shown agent's kind ("claude", "codex"); nil without one, or while off.
    func reading(kind: String?) -> UsageReading? { Usage.pinned(shown, pin: pin, kind: kind) }

    func setPin(_ value: String) {
        pin = value
        AppDefaults.store.set(value, forKey: Usage.pinKey)
    }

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
        let p = AppDefaults.store.string(forKey: Usage.pinKey) ?? "auto"
        if p != pin { pin = p }
        let v = Self.stored(Usage.onKey)
        guard v != on else { return }
        on = v
        if v { Task { @MainActor [weak self] in await self?.tick() } } else { readings = []; models = [] }
    }

    /// Reads the files (off the main thread) and tells a low level once. Off: nothing is read.
    func tick() async {
        guard on else { return }
        let claude = StatusLineSetup.live.folder.url
        let codex = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".codex/sessions", isDirectory: true)
        let (got, own) = await Task.detached(priority: .utility) {
            ([Usage.claudeLatest(folder: claude), Usage.codexLatest(sessions: codex)].compactMap { $0 }, Usage.codexModels(sessions: codex))
        }.value
        guard on else { return }
        now = Int(Date().timeIntervalSince1970)
        if got != readings { readings = got }
        if own != models { models = own }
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

/// The toolbar's button: the rings of one account (the pinned one, or the shown agent's). A click opens the card.
struct UsageButton: View {
    let usage: UsageModel
    let reading: UsageReading
    @State private var open = false

    var body: some View {
        Button { open.toggle() } label: { UsageRings(reading: reading, size: 18, now: usage.now) }
            .help(reading.tip(now: usage.now) + ". Click for all")
            .accessibilityLabel("Usage left")
            .popover(isPresented: $open, arrowEdge: .bottom) { UsageCard(usage: usage) }
    }
}

/// The card: a block for each account with its rings, a bar for each window (the share left, when it starts again),
/// Codex's own model limits under it, and Pin, which makes it the one the toolbar shows.
struct UsageCard: View {
    let usage: UsageModel

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Usage left").font(.headline)
                Spacer()
                Text("as each provider reports it").font(.caption).foregroundStyle(.secondary)
            }
            Text("Each bar: what is left of a limit · time: until it starts again").font(.caption2).foregroundStyle(.secondary)
            ForEach(usage.shown, id: \.agent) { r in
                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 8) {
                        UsageRings(reading: r, size: 18, now: usage.now)
                        Text(Usage.name(r.agent) + r.oldText(now: usage.now)).font(.callout.weight(.semibold))
                        Spacer()
                        pinButton(r.agent)
                    }
                    ForEach(r.windows, id: \.minutes) { bar($0) }
                    if r.agent == "codex" {
                        ForEach(usage.models, id: \.id) { m in
                            Text(m.name ?? m.id).font(.caption).foregroundStyle(.secondary).padding(.top, 2)
                            ForEach(m.windows, id: \.minutes) { bar($0) }
                        }
                    }
                }
            }
            Divider()
            HStack {
                Text("Toolbar: the account of the agent on screen").font(.caption).foregroundStyle(.secondary)
                Spacer()
                pinButton("auto")
            }
        }
        .padding(14)
        .frame(width: 300)
    }

    private func pinButton(_ value: String) -> some View {
        let on = usage.pin == value || (value == "auto" && usage.pin != "claude" && usage.pin != "codex")
        return Button(value == "auto" ? (on ? "Following" : "Follow") : on ? "Pinned" : "Pin") { usage.setPin(value) }
            .controlSize(.small)
            .disabled(on)
            .help(value == "auto" ? (on ? "The toolbar shows the account of the agent on screen" : "Make the toolbar show the account of the agent on screen")
                : on ? "The toolbar always shows this account" : "Always show this account in the toolbar")
    }

    private func bar(_ w: UsageWindow) -> some View {
        HStack(spacing: 8) {
            Text(w.label).font(.caption).foregroundStyle(.secondary).frame(width: 22, alignment: .leading)
            ProgressView(value: Double(w.left), total: 100).tint(w.left < 20 ? Color.orange : Color.primary)
            Text("\(w.left)% left").font(.caption).monospacedDigit().foregroundStyle(w.left < 20 ? Color.orange : Color.primary)
                .frame(width: 58, alignment: .leading)
            Text(w.resetsAt.map { Usage.countdown($0, now: usage.now) } ?? "").font(.caption2).foregroundStyle(.secondary)
                .frame(width: 54, alignment: .leading)
        }
        .help(Usage.windowTip(w, now: usage.now))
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
                            Text(r.text + r.oldText(now: usage.now)).font(.caption).foregroundStyle(.secondary).monospacedDigit()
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
    static let about = "What is left of your Claude Code and Codex limits, as the provider reports it: rings in the toolbar (click them for every account), a row on the Overview, a notice at 20%, 10% and 5%. Read from files on this Mac; nothing is estimated or sent. Claude Code needs Agents > Status line on."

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
