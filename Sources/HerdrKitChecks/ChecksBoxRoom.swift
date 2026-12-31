import Foundation
@testable import HerdrKit

/// Claude Code's box as it was seen live (2.1.358): its mark ("❯", or "!" in shell mode), its text and the one it has
/// set aside; Ctrl+S, Ctrl+U and a message do what they did there. On a `FakeHC` terminal "t1".
private final class FakeBox: @unchecked Sendable {
    struct State: Equatable { var mark = "❯", text = "", aside: String? }
    private let lock = NSLock()
    private var s = State()
    private var _got: String?
    private let fake: FakeHC
    /// The core answers a send, but the agent got nothing.
    var deaf = false
    /// Text the person types right when Ctrl+A comes.
    var typedMeanwhile: String?
    init(_ fake: FakeHC) { self.fake = fake }
    var state: State { lock.withLock { s } }
    var got: String? { lock.withLock { _got } }

    func set(_ mark: String, _ text: String, _ aside: String?) {
        lock.withLock { s = State(mark: mark, text: text, aside: aside) }
        draw(text)
    }
    /// The screen, with `shown` as the box's text.
    func draw(_ shown: String) {
        let s = state, rule = String(repeating: "─", count: 60)
        let note = s.aside == nil ? "◐ medium · /effort" : "◐ medium · /effort · draft stashed"
        fake.setScreen("t1", "● Done.\n\n                    \(note)\n\(rule)\n\(s.mark)\u{a0}\(shown)\n\(rule)\n  Haiku 5.5\n")
    }
    func key(_ k: String) {
        let s = state
        switch (k, s.text.isEmpty, s.aside) {
        case ("ctrl+a", _, _): if let t = typedMeanwhile { set("❯", t, s.aside) }
        case ("ctrl+s", false, _): set("❯", "", "\(s.mark) \(s.text)")
        case ("ctrl+s", true, let a?): set(String(a.prefix(1)), String(a.dropFirst(2)), nil)
        case ("ctrl+u", _, let a): set(s.mark, "", a)
        default: break
        }
    }
    func message(_ m: String) {
        guard !deaf else { return }
        let s = state
        lock.withLock { _got = (s.mark == "!" ? "!" : "") + s.text + m }
        // A text from shell mode stays set aside.
        if let a = s.aside, a.hasPrefix("❯ ") { set("❯", String(a.dropFirst(2)), nil) } else { set("❯", "", s.aside) }
    }
}

/// A chat message while something is typed in the agent's terminal: the text there is set aside, the message goes alone,
/// and the text comes back. Twin of `flockbook-modfeed` tests/room.rs.
@MainActor func checksBoxRoom() async throws {
    let fake = FakeHC(path: fakeHCPath())
    try fake.start()
    defer { fake.kill() }
    fake.terminals = [FakeHC.terminal("t1", status: "idle")]
    let hc = HCClient(session: HCSession(socketPath: fake.path))
    let agent = try await hc.snapshot().flatMap(\.tabs).flatMap(\.panes).first?.agent
    let gate = KeyGate(agent: agent, allowed: { true })
    typealias S = FakeBox.State

    func start(_ mark: String, _ text: String, _ aside: String?) -> FakeBox {
        let box = FakeBox(fake)
        fake.onKeys = { _, keys in for k in keys { box.key(k) } }
        fake.onSend = { _, text in box.message(text) }
        box.set(mark, text, aside)
        return box
    }
    /// The result, and the keys that went.
    func send(gate g: KeyGate? = nil) async -> (BoxRoom.Result, [String]) {
        let before = fake.calls.count
        let r = await BoxRoom.around(hc: hc, paneId: "hc:t1", gate: g ?? gate, typed: { AgentBox.claudeShell($0) ? true : AgentBox.hasText(kind: "claude", screen: $0) }) {
            await hc.deliver(text: "hello", to: "hc:t1")
        }
        return (r, fake.calls.dropFirst(before).filter { $0.method == "terminal.keys" }.flatMap { $0.params["keys"] as? [String] ?? [] })
    }

    var box = start("❯", "my own draft", nil)
    var (r, keys) = await send()
    check(r == .went(.sent) && box.got == "hello" && box.state == S(text: "my own draft"), "room: a draft is set aside, the message goes alone, the draft is back (\(r), \(box.got ?? "nil"), \(box.state))")
    check(keys == ["ctrl+s", "ctrl+u"], "room: Claude Code put it back itself (\(keys))")

    box = start("!", "echo hi", nil)
    (r, keys) = await send()
    check(r == .went(.sent) && box.got == "hello" && box.state == S(mark: "!", text: "echo hi"), "room: a shell draft: the message did not run in the shell, and the draft is put back (\(box.got ?? "nil"), \(box.state))")
    check(keys == ["ctrl+s", "ctrl+u", "ctrl+s"], "room: put back here (\(keys))")

    box = start("❯", "draft B", "❯ draft A")
    (r, keys) = await send()
    check(r == .refused(BoxRoom.twoDrafts) && box.got == nil && keys.isEmpty && box.state == S(text: "draft B", aside: "❯ draft A"), "room: a second draft never replaces the first (\(r), \(keys))")

    box = start("❯", "", nil)
    (r, keys) = await send()
    check(r == .went(.sent) && box.got == "hello" && keys == ["ctrl+a", "ctrl+s", "ctrl+u"], "room: an empty box is told to the core first (\(keys))")
    box = start("❯", "", "❯ mine")
    (r, keys) = await send()
    check(box.got == "hello" && box.state == S(text: "mine") && keys == ["ctrl+a", "ctrl+u"], "room: one the person set aside themselves comes back with the message (\(keys))")

    box = start("❯", "my own draft", nil)
    box.draw("")   // Claude Code has the keys, the screen does not show them
    (r, keys) = await send()
    check(box.got == "hello" && box.state == S(text: "my own draft") && keys == ["ctrl+a", "ctrl+s", "ctrl+u"], "room: a draft not drawn yet is set aside too (\(box.got ?? "nil"), \(keys))")

    box = start("❯", "", nil)
    box.typedMeanwhile = "just typed"
    (r, keys) = await send()
    check(box.got == "hello" && box.state == S(text: "just typed"), "room: typing that starts meanwhile is set aside too (\(box.got ?? "nil"), \(box.state))")

    box = start("❯", "my own draft", nil)
    box.deaf = true
    (r, keys) = await send()
    check(box.got == nil && box.state == S(text: "my own draft"), "room: a send that failed gives the draft back (\(box.state))")

    // Another program in the terminal: no key, no text.
    box = start("❯", "my own draft", nil)
    var other = agent
    other?.process = "1@1"
    (r, keys) = await send(gate: KeyGate(agent: other, allowed: { true }))
    check(r == .changed && box.got == nil && keys.isEmpty, "room: another agent is there now: nothing goes (\(r), \(keys))")
    // No box to read (a dialog): the send goes as before, with no key.
    box = start("❯", "", nil)
    fake.setScreen("t1", " Do you want to proceed?\n ❯ 1. Yes\n")
    (r, keys) = await send()
    check(r == .went(.sent) && keys.isEmpty, "room: no box found: as before (\(r), \(keys))")

    // A program that just started: hc types nothing and says so. The message waits and goes once.
    func sends(_ refused: Int, gate: KeyGate?) async -> (DeliveryOutcome, Int) {
        fake.stillStarting = refused
        let before = fake.calls.count
        let o = await hc.deliver(text: "hello", to: "hc:t1", gate: gate)
        fake.stillStarting = 0
        return (o, fake.calls.dropFirst(before).filter { $0.method == "terminal.send" }.count)
    }
    _ = start("❯", "", nil)
    var (o, n) = await sends(2, gate: gate)
    check(o == .sent && n == 3, "send: a program still starting is tried again (\(o), \(n))")
    (o, n) = await sends(2, gate: nil)
    check(o == .sent && n == 3, "send: the same with no gate (\(o), \(n))")
    (o, n) = await sends(9, gate: KeyGate(agent: other, allowed: { true }))
    check(o == .failed && n == 1, "send: another agent came meanwhile: no second try (\(o), \(n))")
    fake.terminals = [FakeHC.terminal("t1", argv: ["codex"], status: "idle")]
    fake.setScreen("t1", "• Ran ls\n\n› mine\n\n  GPT-6.3 · Context 100% left\n")
    let codex = try await hc.snapshot().flatMap(\.tabs).flatMap(\.panes).first?.agent
    (o, n) = await sends(9, gate: KeyGate(agent: codex, allowed: { true }))
    check(codex?.kind == "codex" && o == .failed && n == 1, "send: a text typed meanwhile: no second try (\(o), \(n))")
    fake.terminals = [FakeHC.terminal("t1", status: "idle")]

    // Read at the box only.
    let rule = String(repeating: "─", count: 40)
    func s(_ over: String, _ under: String) -> String { "● The box said draft stashed\n● Done.\n\(over)\n\(rule)\n❯\u{a0}Try \"x\"\n\(rule)\n\(under)\n" }
    check(BoxRoom.setAside(s("      ◐ medium · /effort · draft stashed", "  Haiku")), "room: set aside, over the box")
    check(BoxRoom.setAside(s("", "  Haiku 5.5      ◐ medium · draft stashed")), "room: set aside, a low terminal")
    check(!BoxRoom.setAside(s("", "  Haiku")), "room: only the conversation says it")
    check(!BoxRoom.setAside(s("             draft restored", "  Haiku")), "room: restored")
    check(!BoxRoom.setAside("draft stashed"), "room: no box")
    // The companion of a wide terminal beside all of it (Claude Code 2.1.358 at 120 columns).
    func pad(_ s: String, _ n: Int) -> String { s + String(repeating: " ", count: n - s.count) }
    func art(_ over: String) -> String { "\(over)\n\(rule)    [___]\n\(pad("❯\u{a0}Try \"x\"", rule.count + 2))n  ____  n\n\(rule)  | |✦  ✦| |\n" }
    let note = "      ◐ medium · draft stashed"
    check(BoxRoom.setAside(art(note)), "room: set aside, a companion beside the box")
    check(BoxRoom.setAside(art(pad(note, rule.count + 3) + "\\o/")), "room: set aside, a companion as high as the note")
    check(!BoxRoom.setAside(art("")), "room: a companion, nothing set aside")
}

/// The green check goes when someone looks at the chat: Herdr's own label, one look for every window.
@MainActor func checksSeen() async throws {
    func status(_ word: String, turn: Int, seen: String?) -> AgentStatus? {
        var labels = ["herdr.space": "s1", "herdr.tab": "a"]
        labels["herdr.seen"] = seen
        return HCMapper.workspaces(terminals: [FakeHC.terminal("t1", labels: labels, status: word, turn: turn)], appDoc: nil).first?.tabs.first?.status
    }
    check(status("done", turn: 3, seen: nil) == .done, "seen: finished, not looked at: the check")
    check(status("done", turn: 3, seen: "3") == .idle, "seen: looked at: an empty circle")
    check(status("error", turn: 3, seen: "4") == .idle, "seen: an error looked at")
    check(status("done", turn: 4, seen: "3") == .done, "seen: finished again since: the check is back")
    check(status("done", turn: 3, seen: "x") == .done, "seen: a label that is no number")
    check(status("working", turn: 3, seen: "3") == .working && status("blocked", turn: 3, seen: "3") == .blocked, "seen: only a finished agent")

    let fake = FakeHC(path: fakeHCPath())
    try fake.start()
    defer { fake.kill() }
    fake.writable = true
    let hc = HCClient(session: HCSession(socketPath: fake.path))
    func labels() -> [[String: String]] { fake.calls.filter { $0.method == "terminal.label" }.map { $0.params["labels"] as? [String: String] ?? [:] } }
    fake.terminals = [FakeHC.terminal("t1", status: "working", turn: 2)]
    check(try await !hc.markSeen(paneId: "hc:t1") && labels().isEmpty, "seen: an agent that works again keeps its next check")
    fake.terminals = [FakeHC.terminal("t1", status: "done", turn: 2)]
    check(try await hc.markSeen(paneId: "hc:t1") && labels() == [["herdr.seen": "2"]], "seen: noted with the turn (\(labels()))")
    check(try await hc.snapshot().first?.tabs.first?.status == .idle, "seen: the next snapshot shows no check")
    check(try await !hc.markSeen(paneId: "hc:t1") && labels().count == 1, "seen: noted once")

    // The phone page of the Mac hub: `seen` from a device with input, for a pane there is.
    let devices = MemoryDeviceStore()
    devices.add(token: "tok-read", device: HubDevice(id: "d-read", name: "Phone", level: .read))
    devices.add(token: "tok-input", device: HubDevice(id: "d-input", name: "Tablet", level: .input))
    let agent = Agent(name: "claude", kind: "claude", status: .done, sessionId: "s1", title: "")
    let pane = Pane(id: "hc:t1", terminalId: "t1", cwd: "/tmp", agent: agent, backend: .hc)
    let b = FakeHubBackend(workspaces: [Workspace(id: "w1", label: "w", tabs: [Tab(id: "a", label: "a", number: 1, panes: [pane], status: .done)])])
    func ask(_ token: String, _ pane: String) async -> (welcome: HubWelcome?, reply: HubReply?) {
        let s = HubSession(backend: b, devices: devices)
        let hello = await s.receive(Data(#"{"v":1,"type":"hello","id":"h","token":"\#(token)","client":"t","clientVersion":"1"}"#.utf8))
        let out = await s.receive(Data(#"{"v":1,"type":"seen","id":"x","pane":"\#(pane)"}"#.utf8))
        return (hello.lazy.compactMap { if case .welcome(let w) = $0 { w } else { nil } }.first,
                out.last.flatMap { if case .reply(let r) = $0 { r } else { nil } })
    }
    let read = await ask("tok-read", "hc:t1")
    check(read.reply?.error?.code == .readOnly && b.seenPanes.isEmpty, "seen: a read-only device notes nothing")
    let gone = await ask("tok-input", "hc:t9")
    check(gone.reply?.error?.code == .notFound && b.seenPanes.isEmpty, "seen: no such pane")
    let ok = await ask("tok-input", "hc:t1")
    check(ok.welcome?.seen == true && ok.reply?.ok == true && b.seenPanes == ["hc:t1"], "seen: the hub offers it and notes the pane")
}
