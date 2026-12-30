import Foundation

/// Room for a chat message in Claude Code's input box, on an hc terminal. Twin of `flockbook-modfeed` `room.rs` (its
/// head tells what was seen live), with the same steps and the same checks.
///
/// - Text in the box: Ctrl+S sets it aside ("draft stashed"), the message goes alone, and Claude Code puts the text back
///   by itself; from shell mode it does not, so that is done here (`giveBack`). It keeps one such text only: a second
///   Ctrl+S would lose the first, so then nothing is pressed and the send is refused.
/// - A box that looks empty can hold text not drawn yet: Ctrl+S goes there too (with nothing in it, it does nothing).
/// - Ctrl+U tells herdr-core that no unsent text waits in the box, before the send only.
///
/// Keys wait until the person has been quiet for about 3 s, so the box is read again after each.
public enum BoxRoom {
    enum Made: Sendable, Hashable {
        /// Nothing was in the box, or it cannot be read (then the send goes as before).
        case free
        /// The person's text is set aside.
        case kept
        /// Text is in the box and stays there; `two`: another one is set aside already.
        case text(two: Bool)
        /// Another agent is there now, or it cannot be told.
        case changed
    }
    /// How a send that made room ended. `refused`: the note for the person. `changed`: another agent is in the pane, or
    /// the input is not allowed any more. Nothing was sent in both.
    public enum Result: Sendable, Hashable { case went(DeliveryOutcome), refused(String), changed }

    /// The note when the box has text and Claude Code keeps another one aside (Rust: `cards::TWO_DRAFTS`).
    public static let twoDrafts = "The agent's box has text in it, and it keeps another text set aside. Send or clear the one in the box first. Nothing was sent."

    private static let look: Duration = .milliseconds(150)
    /// How long the box may take to show what a key did, and Claude Code to put the text back after a message.
    private static let shown: Duration = .milliseconds(1500)

    /// Whether Claude Code says that a text is set aside: at the end of the row over its box, or of one under it (a low
    /// terminal). Only there: the conversation can hold the same words.
    static func setAside(_ screen: String) -> Bool {
        let lines = screen.components(separatedBy: "\n").map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
        let rules = lines.indices.filter { QueuePull.isRule(lines[$0]) }
        guard rules.count >= 2 else { return false }
        func says(_ l: String) -> Bool { l.hasSuffix("draft stashed") || l.contains("Stashed (auto-restores") }
        if let over = lines[..<rules[rules.count - 2]].last(where: { !$0.isEmpty }), says(over) { return true }
        return lines[rules[rules.count - 1]...].contains(where: says)
    }

    /// Makes room, runs `send`, and puts the person's text back. `typed(screen)`: whether text a person typed is in the
    /// box (nil: the box is not found). `send` gives nil when it did not send because the pane changed.
    public static func around(hc: HCClient, paneId: String, gate: KeyGate?, typed: @MainActor @Sendable (String) async -> Bool?,
                              send: @MainActor @Sendable () async -> DeliveryOutcome?) async -> Result {
        let made = await make(hc: hc, paneId: paneId, gate: gate, typed: typed)
        switch made {
        case .changed: return .changed
        case .text(let two): return .refused(two ? twoDrafts : AgentBox.notEmpty)
        case .free, .kept: break
        }
        // That took time: another agent may have come in meanwhile.
        guard await hc.passes(gate, paneId: paneId) else { return .changed }
        let outcome = await send()
        // Not after "unconfirmed": the message may still be on its way into the box.
        if made == .kept, outcome != .unconfirmed { await giveBack(hc: hc, paneId: paneId, gate: gate) }
        return outcome.map(Result.went) ?? .changed
    }

    static func make(hc: HCClient, paneId: String, gate: KeyGate?, typed: @MainActor @Sendable (String) async -> Bool?) async -> Made {
        func read() async -> String { (try? await hc.visibleText(paneId: paneId)) ?? "" }
        /// Whether the key went; nil: the gate said no.
        func press(_ key: String) async -> Bool? {
            guard await hc.passes(gate, paneId: paneId) else { return nil }
            do { try await hc.sendNamedKeys([key], to: paneId); return true } catch { return false }
        }
        var now = await read()
        guard var text = await typed(now) else { return .free }
        if !text {
            // To the start of the line: changes nothing, and comes back once nobody types.
            guard await press("ctrl+a") != nil else { return .changed }
            now = await read()
            guard let again = await typed(now) else { return .free }
            text = again
        }
        var made = Made.free, pressed = false
        if text {
            if setAside(now) { return .text(two: true) }
            guard let went = await press("ctrl+s") else { return .changed }
            guard went else { return .text(two: false) }
            pressed = true
            let end = ContinuousClock.now + shown
            while true {
                now = await read()
                if setAside(now) { made = .kept; break }
                // Sent by the person meanwhile. (`hasText`: `typed` may look at the terminal's paint, once is enough.)
                if AgentBox.hasText(kind: "claude", screen: now) == false { break }
                if ContinuousClock.now >= end { return .text(two: false) }
                try? await Task.sleep(for: look)
            }
            guard let left = await typed(now) else { return made }
            if left { return .text(two: setAside(now)) }
        }
        // Not after the Ctrl+S above: a second one would bring that text back.
        if !setAside(now), !pressed {
            guard await press("ctrl+s") != nil else { return .changed }
            made = .kept
        }
        guard await press("ctrl+u") != nil else { return .changed }
        return made
    }

    /// After a send that had set a text aside: back into the box, when Claude Code did not do it.
    static func giveBack(hc: HCClient, paneId: String, gate: KeyGate?) async {
        let end = ContinuousClock.now + shown
        while true {
            guard let s = try? await hc.visibleText(paneId: paneId), setAside(s) else { return }
            if ContinuousClock.now >= end { break }
            try? await Task.sleep(for: look)
        }
        // Ctrl+S on an empty box brings it back; with text in the box it would replace it.
        let empty: @Sendable (String) -> Bool = { setAside($0) && AgentBox.hasText(kind: "claude", screen: $0) == false && !AgentBox.claudeShell($0) }
        // `passes` reads the screen only with a gate; a caller without one still needs the check.
        guard await hc.passes(gate ?? KeyGate(agent: nil, allowed: nil), paneId: paneId, screen: empty) else { return }
        try? await hc.sendNamedKeys(["ctrl+s"], to: paneId)
    }
}
