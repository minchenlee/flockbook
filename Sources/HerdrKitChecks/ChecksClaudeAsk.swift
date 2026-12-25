import Foundation
@testable import HerdrKit

// Claude Code's newer question picker, against screens recorded from the real program (claude-picker-captures.json:
// the screen before each key of an answer, and the one after the last). Twin of `claude_picker_captures` and
// `claude_ask_*` in herdr-core/src/question/tests.rs.

/// One recorded answer.
struct PickerCapture {
    let name: String, request: QuestionRequest, answers: [QuestionAnswer], keys: [String], screens: [String]

    static func all() -> [PickerCapture] {
        let list = try! JSONSerialization.jsonObject(with: fixture("claude-picker-captures.json")) as! [[String: Any]]
        return list.map { c in
            var q = QuestionAdapter.claude(id: "toolu_cap", input: ["questions": c["questions"]!])!
            q.headers = []
            let answers = (c["answers"] as! [[String: Any]]).map { QuestionAnswer(picks: $0["picks"] as! [Int], other: $0["other"] as? String) }
            // A named key is recorded as a list of one.
            let keys = (c["keys"] as! [Any]).map { $0 as? String ?? ($0 as! [String])[0] }
            return PickerCapture(name: c["name"] as! String, request: q, answers: answers, keys: keys, screens: c["screens"] as! [String])
        }
    }
}

func checksClaudeAskScreens() {
    let caps = PickerCapture.all()
    let two = caps.first { $0.name == "two questions, own answer first" }!
    let first = two.screens[0]
    let exact = { (s: String) in QuestionAdapter.claudeExact(two.request, question: 0, screen: s, other: nil, focus: .auto, checks: nil) }
    check(exact(first) && QuestionAdapter.screenShows(two.request, screen: first), "ask picker: the live screen is question 1")
    check(!QuestionAdapter.claudeExact(two.request, question: 1, screen: first, other: nil, focus: .any, checks: nil), "ask picker: and not question 2")
    // A layout this does not know is refused.
    for (from, to) in [("esc to cancel", "esc to leave"), ("enter to select · ", ""), ("Type something else", "Something else"),
                       ("  Ask  Sprache", "  Asks  Sprache"), ("Extras   Submit", "Extras   Send"), ("    2. Bash", "    2) Bash"),
                       ("    2. Bash", "  ❯ 2. Bash"), ("    3. Node", "    3. Deno"), ("esc to cancel", "esc to cancel\n  more")] {
        check(first.contains(from) && !exact(first.replacingOccurrences(of: from, with: to)), "ask picker: \(from) -> \(to) is refused")
    }
    // Read from the screen, without the hook.
    let read = QuestionAdapter.claudeParse(first)
    check(read?.headers == ["Sprache", "Extras"] && read?.question.options.map(\.label) == ["Python", "Bash", "Node"] && read?.typed == nil && read?.focusMarks == 1,
          "ask picker: read from the screen (\(String(describing: read)))")
    let four = caps.first { $0.name.hasPrefix("four questions") }!
    check(QuestionAdapter.claudeScreen(four.screens[3])?.headers == ["Architecture", "Architecture", "Data storage", "Ask  Submit"], "ask picker: tabs on two lines, a quoted header")
    let review = two.screens[two.screens.count - 2]
    check(QuestionAdapter.claudeScreen(review) == nil && QuestionAdapter.pickerShown(two.request, screen: review), "ask picker: its review is no question, but still the picker")
    // The review proves these answers only.
    let other = [two.answers[0], QuestionAnswer(picks: [0])]
    check(QuestionAdapter.showsReview(two.request, screen: review, answers: two.answers) && !QuestionAdapter.showsReview(two.request, screen: review, answers: other), "ask picker: the review of these answers only")
    check(!QuestionAdapter.showsReview(two.request, screen: review.replacingOccurrences(of: "  Extras:   Tests", with: "            Note: x\n  Extras:   Tests"), answers: two.answers), "ask picker: a note in the review is refused")
    // "1" would pick a row: an open question is never a permission prompt.
    let yes = first.replacingOccurrences(of: "Welche Sprache soll das Skript haben?", with: "Do you want a script?")
        .replacingOccurrences(of: "1. Python (Recommended)", with: "1. Yes").replacingOccurrences(of: "Type something else", with: "mine")
    check(!PermissionGate.screenShowsPrompt(yes), "ask picker: a question with Yes is no permission prompt")
    let placeholder = [QuestionAnswer(other: "Type something else"), two.answers[1]]
    check((try? QuestionAdapter.steps(for: two.request, answers: placeholder)) == nil, "ask picker: its placeholder is no answer")
}

/// Every recorded answer again: the same keys, each on the screen it was recorded for.
@MainActor func checksClaudeAskAnswers() async throws {
    let agent = Agent(name: "c", kind: "claude", status: .blocked, sessionId: "sess-1", title: "")
    let fake = FakeHerdr(path: NSTemporaryDirectory() + "ask-\(getpid()).sock")
    try fake.start()
    defer { fake.kill() }
    let client = HerdrClient(session: HerdrSession(name: "fake", socketPath: fake.path))
    fake.agents = #"[{"pane_id":"w1:p1","agent":"claude","name":"claude","agent_status":"blocked","agent_session":{"agent":"claude","kind":"id","source":"herdr:claude","value":"sess-1"}}]"#
    for c in PickerCapture.all() {
        let n = fake.requests.count
        let sent: @Sendable () -> [String] = {
            fake.requests.dropFirst(n).filter { ["pane.send_keys", "pane.send_text", "pane.send_input"].contains($0.method) }
                .map { ($0.params["keys"] as? [String])?.joined(separator: ",") ?? ($0.params["text"] as? String ?? "?") }
        }
        let screens = c.screens
        fake.screen = screens[0]
        fake.onInput = { _, _ in fake.screen = screens[min(sent().count, screens.count - 1)] }
        var err: Error?
        do { try await client.answerQuestion(paneId: "w1:p1", request: c.request, answers: c.answers, gate: KeyGate(agent: agent, allowed: { true })) } catch { err = error }
        fake.onInput = nil
        check(err == nil && sent() == c.keys, "picker capture, \(c.name): \(sent()) (\(String(describing: err)))")
    }
}
