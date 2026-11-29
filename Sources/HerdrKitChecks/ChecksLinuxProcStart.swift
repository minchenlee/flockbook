import Foundation
@testable import HerdrKit

// Claude Code on Linux writes `procStart` in `~/.claude/sessions/<pid>.json` as `/proc/<pid>/stat` starttime (clock
// ticks after boot), not `ps lstart` text. The Mac app reads that file from another machine, so the processes exec
// there also prints the machine's boot time and clock rate. Values are synthetic (a real btime/ticks pair's shape).

/// A Claude Code agent on a Linux machine: its pid file has ticks; the log is found and mirrored.
@MainActor func checksHCRemoteLinuxClaude() async throws {
    let fake = FakeHC(path: fakeHCPath())
    try fake.start()
    defer { fake.kill() }
    fake.machines = [FakeHC.machine("lin")]
    fake.terminals = [FakeHC.terminal("lin/t1", argv: ["claude"], pid: 900, cwd: "/home/u/p")]
    let sid = "5e551011-aaaa-bbbb-cccc-000000000032"
    let log = "/home/u/.claude/projects/-home-u-p/\(sid).jsonl"
    fake.execReplies = [
        ("ps ", "/home/u\nprocclock 1788008817 100\n  900   899 Fri Nov 27 17:21:07 2026 claude\n"),
        (".claude/sessions", "900\t{\"pid\":900,\"sessionId\":\"\(sid)\",\"cwd\":\"/home/u/p\",\"procStart\":\"779125042\",\"kind\":\"interactive\"}\n"),
        (".claude/projects", log + "\n"),
    ]
    fake.files = ["lin:\(log)": "{\"type\":\"user\",\"n\":1}\n"]
    let root = NSTemporaryDirectory() + "hklinux-\(UUID().uuidString)"
    defer { try? FileManager.default.removeItem(atPath: root) }
    let hc = HCClient(session: HCSession(socketPath: fake.path))
    await hc.setMirror(root: root, poll: 0.05)
    let found = await hc.resolveRemote([SessionResolver.Need(paneId: "hc:lin/t1", kind: "claude", cwd: "/home/u/p")], claimed: [])
    let line = fake.calls.filter { $0.method == "machine.exec" }.compactMap { $0.params["line"] as? String }.first { $0.contains("ps ") } ?? ""
    check(line.contains("/proc/stat") && line.contains("CLK_TCK"), "linux procStart: the processes exec also reads btime and CLK_TCK (\(line))")
    let cp = found["hc:lin/t1"]
    check(cp?.hasPrefix(root) == true && cp?.hasSuffix("\(sid).jsonl") == true, "linux procStart: Claude on a Linux machine mirrors (\(cp ?? "nil"))")
    var text = ""
    for _ in 0..<60 { text = cp.flatMap { try? String(contentsOfFile: $0, encoding: .utf8) } ?? ""; if !text.isEmpty { break }; try? await Task.sleep(nanoseconds: 50_000_000) }
    check(text == "{\"type\":\"user\",\"n\":1}\n", "linux procStart: the mirror holds the remote log (\(text))")
    await hc.stopMirrors()
}

/// `procStart` forms: lstart text, Linux ticks with that machine's clock, a Windows FILETIME; ticks with no clock do not
/// count, and the 2 s match against the live start still guards reused pids.
@MainActor func checksLinuxProcStart() {
    let lstart = "Fri Nov 27 17:21:07 2026"
    let procs = SessionResolver.parsePS("  900   899 \(lstart) claude\n", timeZone: TimeZone(identifier: "UTC")!)
    let start = procs.first?.start
    check(start == Date(timeIntervalSince1970: 1_795_800_067), "linux procStart: ps lstart in UTC (\(String(describing: start)))")
    let clock = SessionResolver.ProcClock(line: "procclock 1788008817 100")
    check(clock == SessionResolver.ProcClock(btime: 1_788_008_817, hz: 100), "linux procStart: the clock line parses")
    for bad in ["procclock  100", "procclock 1788008817", "procclock 1788008817 0", "procclock x 100", "procclock -5 100",
                "procclock 1 2 3", "clock 1788008817 100", "", "procclock 99999999999999999999 100"] {
        check(SessionResolver.ProcClock(line: bad) == nil, "linux procStart: no clock from '\(bad)'")
    }
    let fromTicks = SessionResolver.claudeProcStart("779125042", clock: clock)
    check(fromTicks == start, "linux procStart: ticks + clock = the ps start (\(String(describing: fromTicks)))")
    check(SessionResolver.claudeProcStart("779125042", clock: nil) == nil, "linux procStart: ticks with no clock give no time")
    check(SessionResolver.claudeProcStart(lstart, clock: nil) == start && SessionResolver.claudeProcStart("Fri Nov 27  17:21:07 2026", clock: clock) == start,
          "linux procStart: lstart text, with or without a clock")
    // 2026-11-27 17:21:07 UTC as a FILETIME: (unix + 11644473600) * 10^7.
    check(SessionResolver.claudeProcStart("134402736670000000", clock: nil) == start, "linux procStart: a Windows FILETIME")
    check(SessionResolver.claudeProcStart("99999999999999999999999", clock: clock) == nil && SessionResolver.claudeProcStart("12a", clock: clock) == nil
          && SessionResolver.claudeProcStart("-779125042", clock: clock) == nil,
          "linux procStart: an overlong or non-numeric value gives no time")

    func file(_ ps: String) -> Data { Data(#"{"pid":900,"sessionId":"s-1","procStart":"\#(ps)"}"#.utf8) }
    let hit = SessionResolver.claudeSessionSource(pids: [900], procs: procs, clock: clock) { $0 == 900 ? file("779125042") : nil }
    check(hit?.sid == "s-1" && hit?.pid == 900, "linux procStart: the Linux pid file names the session (\(String(describing: hit)))")
    check(SessionResolver.claudeSessionSource(pids: [900], procs: procs) { _ in file("779125042") } == nil,
          "linux procStart: with no clock the Linux pid file does not count")
    // 3 s later (300 ticks): another process that had the same pid.
    check(SessionResolver.claudeSessionSource(pids: [900], procs: procs, clock: clock) { _ in file("779125342") } == nil,
          "linux procStart: ticks 3 s off the ps start do not count (reused pid)")
    check(SessionResolver.claudeSessionSource(pids: [900], procs: procs, clock: clock) { _ in file("779125142") }?.sid == "s-1",
          "linux procStart: ticks 1 s off still count")
}

/// A Mac machine prints no btime: no clock, and its lstart pid files still match. A Linux pid file whose ticks are
/// another process's start is not used.
@MainActor func checksHCRemoteMacClockLine() async throws {
    for (reply, procStart, want) in [("/home/u\nprocclock  100\n  900   899 Fri Nov 27 17:21:07 2026 claude\n", "Fri Nov 27 17:21:07 2026", true),
                                     ("/home/u\nprocclock 1788008817 100\n  900   899 Fri Nov 27 17:21:07 2026 claude\n", "779135042", false)] {
        let fake = FakeHC(path: fakeHCPath())
        try fake.start()
        defer { fake.kill() }
        fake.machines = [FakeHC.machine("m")]
        fake.terminals = [FakeHC.terminal("m/t1", argv: ["claude"], pid: 900, cwd: "/home/u/p")]
        let sid = "5e551011-aaaa-bbbb-cccc-000000000033"
        let log = "/home/u/.claude/projects/-home-u-p/\(sid).jsonl"
        fake.execReplies = [
            ("ps ", reply),
            (".claude/sessions", "900\t{\"pid\":900,\"sessionId\":\"\(sid)\",\"procStart\":\"\(procStart)\"}\n"),
            (".claude/projects", log + "\n"),
        ]
        fake.files = ["m:\(log)": "{\"n\":1}\n"]
        let root = NSTemporaryDirectory() + "hkmacclock-\(UUID().uuidString)"
        defer { try? FileManager.default.removeItem(atPath: root) }
        let hc = HCClient(session: HCSession(socketPath: fake.path))
        await hc.setMirror(root: root, poll: 0.05)
        let found = await hc.resolveRemote([SessionResolver.Need(paneId: "hc:m/t1", kind: "claude", cwd: "/home/u/p")], claimed: [])
        check((found["hc:m/t1"] != nil) == want, "linux procStart: \(want ? "a Mac's empty btime, lstart file found" : "ticks 100 s off, not found") (\(found))")
        await hc.stopMirrors()
    }
}
