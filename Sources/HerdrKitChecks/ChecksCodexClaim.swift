import Foundation
@testable import HerdrKit

/// Owner bug 2026-10-31: herdr's TUI reported the hc Codex's rollout id for a TUI pane in another folder. That claim
/// hid the rollout from the hc pane, whose cwd and start time match it. A claim from a pane in a different cwd than the
/// rollout's own cwd is wrong and must not block the cwd + time match.
@MainActor func checksCodexForeignClaim() async throws {
    let root = NSTemporaryDirectory() + "hkcx-\(UUID().uuidString)"
    defer { try? FileManager.default.removeItem(atPath: root) }
    let start = Date().addingTimeInterval(-120)
    let t = start.addingTimeInterval(5)
    let c = Calendar.current.dateComponents([.year, .month, .day], from: t)
    let day = String(format: "%@/%04d/%02d/%02d", root, c.year!, c.month!, c.day!)
    try FileManager.default.createDirectory(atPath: day, withIntermediateDirectories: true)
    let f = DateFormatter(); f.locale = Locale(identifier: "en_US_POSIX"); f.dateFormat = "yyyy-MM-dd'T'HH-mm-ss"
    let iso = ISO8601DateFormatter(); iso.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    let id = "01a192a3-11b5-78a2-9440-4e4d9874a762"
    let path = "\(day)/rollout-\(f.string(from: t))-\(id).jsonl"
    let meta = #"{"timestamp":"x","type":"session_meta","payload":{"id":"\#(id)","timestamp":"\#(iso.string(from: t))","cwd":"/w/desk"}}"# + "\n"
    FileManager.default.createFile(atPath: path, contents: Data(meta.utf8))

    let procs = [SessionResolver.Proc(pid: 900_001, ppid: 1, start: start, line: "node /opt/bin/codex HC_TERMINAL_ID=t3")]
    let need = SessionResolver.Need(paneId: "hc:t3", kind: "codex", cwd: "/w/desk", pids: [900_001])
    func resolve(_ claimedCwd: [String: String]) async -> String? {
        await SessionResolver(socketPath: "/nonexistent", codexDir: root).resolve([need], claimed: [id], claimedCwd: claimedCwd, procs: procs)["hc:t3"]
    }
    check(await resolve([id: "/w/other/in-ac"]) == path, "codex claim: a claim from a pane in another cwd does not hide the matching rollout")
    check(await resolve([id: "/w/desk"]) == nil, "codex claim: a claim from a pane in the rollout's cwd still counts")
    check(await resolve([:]) == nil, "codex claim: a claim without a known cwd still counts")
}

/// Codex writes a rollout for each subagent it starts (the approvals reviewer "guardian", `spawn_agent` helpers) in the
/// same cwd, with `source: {"subagent": ...}`, and keeps it open. It is not the pane's conversation: not a cwd
/// candidate, and not among the pane's open rollouts (herdr-core resolver.rs, the same rules).
@MainActor func checksCodexSubagentRollouts() async throws {
    let home = NSTemporaryDirectory() + "hkcs-\(UUID().uuidString)"
    defer { try? FileManager.default.removeItem(atPath: home) }
    let root = home + "/.codex/sessions"
    let start = Date().addingTimeInterval(-120)
    let c = Calendar.current.dateComponents([.year, .month, .day], from: start)
    let day = String(format: "%@/%04d/%02d/%02d", root, c.year!, c.month!, c.day!)
    try FileManager.default.createDirectory(atPath: day, withIntermediateDirectories: true)
    let f = DateFormatter(); f.locale = Locale(identifier: "en_US_POSIX"); f.dateFormat = "yyyy-MM-dd'T'HH-mm-ss"
    let iso = ISO8601DateFormatter(); iso.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    func roll(_ dt: TimeInterval, _ id: String, source: String) -> String {
        let t = start.addingTimeInterval(dt)
        let p = "\(day)/rollout-\(f.string(from: t))-\(id).jsonl"
        let meta = #"{"timestamp":"x","type":"session_meta","payload":{"id":"\#(id)","timestamp":"\#(iso.string(from: t))","cwd":"/w/lead","source":\#(source)}}"# + "\n"
        FileManager.default.createFile(atPath: p, contents: Data(meta.utf8))
        return p
    }
    let lead = roll(2, "lead", source: #""cli""#)
    let guardian = roll(40, "guardian", source: #"{"subagent":{"other":"guardian"}}"#)
    typealias R = SessionResolver
    check(R.codexMeta(guardian) == nil, "codex subagent: a subagent rollout has no pane meta")
    check(R.codexMeta(lead)?.cwd == "/w/lead", "codex subagent: a cli rollout still reads")
    check(R.codexCandidates(dir: root, cwd: "/w/lead", after: start) == [lead], "codex subagent: the subagent rollout is not a cwd candidate")

    let procs = [R.Proc(pid: 900_004, ppid: 1, start: start, line: "node /opt/bin/codex HC_TERMINAL_ID=t6")]
    let need = R.Need(paneId: "hc:t6", kind: "codex", cwd: "/w/lead", pids: [900_004])
    let viaCwd = await R(socketPath: "/nonexistent", codexDir: root, openFiles: { _ in [] }).resolve([need], claimed: [], procs: procs)["hc:t6"]
    check(viaCwd == lead, "codex subagent: the lead's rollout resolves by cwd although its guardian wrote one there")
    // The open-file route alone (no rollout folder to fall back on): both rollouts open, the pane is the lead's.
    let open = [lead, guardian]
    let viaOpen = await R(socketPath: "/nonexistent", codexDir: home + "/no-rollout-folder", home: home,
                          openFiles: { $0.contains(900_004) ? open : [] }).resolve([need], claimed: [], procs: procs)["hc:t6"]
    check(viaOpen == lead, "codex subagent: the lead's open rollout, not its guardian's (\(viaOpen ?? "none"))")
}

/// Issue #17: Codex TUIs that connect to a shared `codex app-server` keep no rollout open (the daemon does), so panes
/// fall back to cwd + start time. A parent and two children in one cwd: each one's start splits the rollouts between
/// them, as for pi (herdr-core resolver.rs, the same rule).
@MainActor func checksCodexSiblings() async throws {
    let root = NSTemporaryDirectory() + "hkck-\(UUID().uuidString)"
    defer { try? FileManager.default.removeItem(atPath: root) }
    let s = Date().addingTimeInterval(-600)
    let f = DateFormatter(); f.locale = Locale(identifier: "en_US_POSIX"); f.dateFormat = "yyyy-MM-dd'T'HH-mm-ss"
    let iso = ISO8601DateFormatter(); iso.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    func dayOf(_ root: String, _ t: Date) throws -> String {   // its own day: s + 130 s can be past midnight
        let c = Calendar.current.dateComponents([.year, .month, .day], from: t)
        let day = String(format: "%@/%04d/%02d/%02d", root, c.year!, c.month!, c.day!)
        try FileManager.default.createDirectory(atPath: day, withIntermediateDirectories: true)
        return day
    }
    func roll(_ dt: TimeInterval, _ id: String) throws -> String {
        let t = s.addingTimeInterval(dt)
        let day = try dayOf(root, t)
        let p = "\(day)/rollout-\(f.string(from: t))-\(id).jsonl"
        let meta = #"{"timestamp":"x","type":"session_meta","payload":{"id":"\#(id)","timestamp":"\#(iso.string(from: t))","cwd":"/w/kids","source":"vscode"}}"# + "\n"
        FileManager.default.createFile(atPath: p, contents: Data(meta.utf8))
        return p
    }
    let a = try roll(65, "child-a"), b = try roll(130, "child-b")
    typealias R = SessionResolver
    let procs = [
        R.Proc(pid: 910_001, ppid: 1, start: s, line: "node /opt/bin/codex HC_TERMINAL_ID=t1"),
        R.Proc(pid: 910_002, ppid: 1, start: s.addingTimeInterval(60), line: "node /opt/bin/codex HC_TERMINAL_ID=t2"),
        R.Proc(pid: 910_003, ppid: 1, start: s.addingTimeInterval(120), line: "node /opt/bin/codex HC_TERMINAL_ID=t3"),
    ]
    let needs = [
        R.Need(paneId: "hc:t1", kind: "codex", cwd: "/w/kids", pids: [910_001]),
        R.Need(paneId: "hc:t2", kind: "codex", cwd: "/w/kids", pids: [910_002]),
        R.Need(paneId: "hc:t3", kind: "codex", cwd: "/w/kids/", pids: [910_003]),
    ]
    let got = await R(socketPath: "/nonexistent", codexDir: root, openFiles: { _ in [] }).resolve(needs, claimed: [], procs: procs)
    check(got["hc:t2"] == a, "codex siblings: the earlier child gets its own rollout, not none (\(got["hc:t2"] ?? "none"))")
    check(got["hc:t3"] == b, "codex siblings: the later child gets its own rollout")
    check(got["hc:t1"] == nil, "codex siblings: the parent with no rollout of its own gets none, not a child's")
    let alone = await R(socketPath: "/nonexistent", codexDir: root, openFiles: { _ in [] }).resolve([needs[1]], claimed: [], procs: procs)
    check(alone["hc:t2"] == nil, "codex siblings: without the rival in the pass, two candidates stay ambiguous")
    let other = [needs[1], R.Need(paneId: "hc:t3", kind: "codex", cwd: "/w/elsewhere", pids: [910_003])]
    let apart = await R(socketPath: "/nonexistent", codexDir: root, openFiles: { _ in [] }).resolve(other, claimed: [], procs: procs)
    check(apart["hc:t2"] == nil, "codex siblings: a Codex in another cwd does not split this cwd's rollouts")

    // Started in the same second (lstart has whole seconds): neither can tell whose rollout it is, so neither takes it.
    let same = [R.Proc(pid: 910_001, ppid: 1, start: s.addingTimeInterval(60), line: "node /opt/bin/codex HC_TERMINAL_ID=t1"), procs[1]]
    let one = NSTemporaryDirectory() + "hkco-\(UUID().uuidString)"
    defer { try? FileManager.default.removeItem(atPath: one) }
    func rollIn(_ dir: String, _ dt: TimeInterval, _ id: String) throws -> String {
        let t = s.addingTimeInterval(dt)
        let p = "\(try dayOf(dir, t))/rollout-\(f.string(from: t))-\(id).jsonl"
        let meta = #"{"timestamp":"x","type":"session_meta","payload":{"id":"\#(id)","timestamp":"\#(iso.string(from: t))","cwd":"/w/kids"}}"# + "\n"
        FileManager.default.createFile(atPath: p, contents: Data(meta.utf8))
        return p
    }
    _ = try rollIn(one, 65, "child-only")   // only the child has a rollout
    let tie = await R(socketPath: "/nonexistent", codexDir: one, openFiles: { _ in [] }).resolve(Array(needs[..<2]), claimed: [], procs: same)
    check(tie["hc:t1"] == nil, "codex siblings: a Codex started in the same second does not take the other's rollout")

    // A Codex that keeps its own (older) rollout open resolves by it and is no rival.
    let home = NSTemporaryDirectory() + "hkch-\(UUID().uuidString)"
    defer { try? FileManager.default.removeItem(atPath: home) }
    let oldDay = try dayOf(home + "/.codex/sessions", s)
    let old = "\(oldDay)/rollout-\(f.string(from: s.addingTimeInterval(-3600)))-resumed.jsonl"
    FileManager.default.createFile(atPath: old, contents: Data((#"{"timestamp":"x","type":"session_meta","payload":{"id":"resumed","timestamp":"2026-01-01T00:00:00Z","cwd":"/w/kids"}}"# + "\n").utf8))
    let late = NSTemporaryDirectory() + "hkcl-\(UUID().uuidString)"
    defer { try? FileManager.default.removeItem(atPath: late) }
    let mine = try rollIn(late, 130, "child-late")   // written after t3 started; the only one in the folder
    let byOpen = await R(socketPath: "/nonexistent", codexDir: late, home: home, openFiles: { $0.contains(910_003) ? [old] : [] })
        .resolve(Array(needs[1...]), claimed: [], procs: procs)
    check(byOpen["hc:t3"] == old, "codex siblings: the later Codex resolves by its open rollout")
    check(byOpen["hc:t2"] == mine, "codex siblings: an open-file Codex does not split the rollouts (\(byOpen["hc:t2"] ?? "none"))")
}

/// Review: a Codex that resolves by its own open rollout is no rival, but its rollout is taken: an earlier Codex in the
/// cwd must not take it through the cwd + start match (herdr-core resolver.rs, the same rule).
@MainActor func checksCodexOpenRivalKeepsRollout() async throws {
    let home = NSTemporaryDirectory() + "hkcr-\(UUID().uuidString)"
    defer { try? FileManager.default.removeItem(atPath: home) }
    let root = home + "/.codex/sessions"
    let s = Date().addingTimeInterval(-600)
    let f = DateFormatter(); f.locale = Locale(identifier: "en_US_POSIX"); f.dateFormat = "yyyy-MM-dd'T'HH-mm-ss"
    let iso = ISO8601DateFormatter(); iso.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    func roll(_ dt: TimeInterval, _ id: String) throws -> String {
        let t = s.addingTimeInterval(dt)
        let c = Calendar.current.dateComponents([.year, .month, .day], from: t)
        let day = String(format: "%@/%04d/%02d/%02d", root, c.year!, c.month!, c.day!)
        try FileManager.default.createDirectory(atPath: day, withIntermediateDirectories: true)
        let p = "\(day)/rollout-\(f.string(from: t))-\(id).jsonl"
        let meta = #"{"timestamp":"x","type":"session_meta","payload":{"id":"\#(id)","timestamp":"\#(iso.string(from: t))","cwd":"/w/kids"}}"# + "\n"
        FileManager.default.createFile(atPath: p, contents: Data(meta.utf8))
        return p
    }
    let b = try roll(65, "b-open"), c = try roll(130, "c-daemon")
    typealias R = SessionResolver
    let procs = [
        R.Proc(pid: 920_001, ppid: 1, start: s, line: "node /opt/bin/codex HC_TERMINAL_ID=t1"),
        R.Proc(pid: 920_002, ppid: 1, start: s.addingTimeInterval(60), line: "node /opt/bin/codex HC_TERMINAL_ID=t2"),
        R.Proc(pid: 920_003, ppid: 1, start: s.addingTimeInterval(120), line: "node /opt/bin/codex HC_TERMINAL_ID=t3"),
    ]
    let needs = ["t1", "t2", "t3"].enumerated().map { i, t in R.Need(paneId: "hc:\(t)", kind: "codex", cwd: "/w/kids", pids: [920_001 + Int32(i)]) }
    let got = await R(socketPath: "/nonexistent", codexDir: root, home: home, openFiles: { $0.contains(920_002) ? [b] : [] })
        .resolve(needs, claimed: [], procs: procs)
    check(got["hc:t2"] == b, "codex open rival: the open-file Codex keeps its own rollout")
    check(got["hc:t1"] == nil, "codex open rival: the earlier Codex does not take it (\(got["hc:t1"] ?? "none"))")
    check(got["hc:t3"] == c, "codex open rival: the later Codex gets its own rollout")
}
