import Foundation

// Claude Code's newer question picker (seen live in 2.1.346 to 2.1.358; 2.1.330 still draws the older one): an "Ask"
// bar, every line two columns in, no separator and no "Chat about this" row, and a lower-case key line. This file
// reads the frame, the bar and the review screen; the rows go through `claudeExact` and `claudeParse` as in the older
// picker. Anything else on screen is not this picker. Twin of herdr-core `question::claude_ask`.
extension QuestionAdapter {
    /// The Other row while empty.
    static let askPlaceholder = "Type something else"
    /// On the review screen, and nowhere on a question.
    static let askReview = "1. Submit answers"
    /// The title of Claude's older review screen.
    static let olderReview = "Review your answers"

    /// The picker's frame: its bar (one line, more in a narrow pane) and the lines between the bar and the key line.
    struct AskScreen {
        var bar: [String]
        var body: [String]
        /// The bar down to the key line.
        var all: [String]
        /// The pane's width, from the rule above the bar; 0 when there is none.
        var width: Int

        /// The body without the picker's two-column margin. Nil when a line starts in it.
        var region: [String]? {
            var out: [String] = []
            for l in body {
                if l.trimmingCharacters(in: .whitespaces).isEmpty { out.append("") }
                else if l.hasPrefix("  ") { out.append(String(l.dropFirst(2))) }
                else { return nil }
            }
            return out
        }

        /// The bar is `q`'s: "Ask · Header" for one question, else "Ask  A ✔   B   Submit" (✔: answered, Claude's own
        /// state). Returns the headers as shown: Claude puts one with two spaces in a row in quotes.
        func shownHeaders(of q: QuestionRequest) -> [String]? {
            var s = Substring(bare(bar.joined()))
            func take(_ lit: String) -> Bool { guard s.hasPrefix(lit) else { return false }; s = s.dropFirst(lit.count); return true }
            let one = q.questions.count == 1
            guard take("Ask"), !one || take("·") else { return nil }
            var shown: [String] = []
            for k in q.questions {
                let quoted = "\"\(k.header)\""
                if take(bare(k.header)) { shown.append(k.header) }
                else if take(bare(quoted)) { shown.append(quoted) }
                else { return nil }
                if !one { _ = take("✔") }
            }
            return s == (one ? "" : "Submit") ? shown : nil
        }

        /// The bar's headers, for a request read from the screen.
        var headers: [String]? {
            let line = bar.joined(separator: "   ").trimmingCharacters(in: .whitespaces)
            guard line.hasPrefix("Ask") else { return nil }
            let rest = line.dropFirst(3)
            if rest.hasPrefix(" ·") { return [rest.dropFirst(2).trimmingCharacters(in: .whitespaces)] }
            var out = rest.matches(of: /"[^"]*"|\S+(?: \S+)*/).map { String($0.0) }.filter { $0 != "✔" }.map { h -> String in
                let h = h.hasSuffix(" ✔") ? String(h.dropLast(2)) : h
                guard h.count > 2, h.hasPrefix("\""), h.hasSuffix("\""), h.contains("  ") else { return h }
                return String(h.dropFirst().dropLast())
            }
            guard out.popLast() == "Submit", !out.isEmpty else { return nil }
            return out
        }
    }

    /// The key line: these parts in this order. A narrow pane leaves parts out from the left; the one that says what
    /// Enter or Space does must be there.
    static func askKeyLine(_ line: String) -> Bool {
        let s = line.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        var last = 0, action = false
        for p in s.components(separatedBy: " · ") {
            let rank: Int
            switch p {
            case "↑/↓ to navigate": rank = 1
            case "←/→ to switch": rank = 2
            case "enter to select", "enter to submit", "enter to confirm", "space to toggle": rank = 3
            case "esc to cancel": rank = 5
            default:
                guard p.hasPrefix("ctrl+g to edit in "), p.count > "ctrl+g to edit in ".count else { return false }
                rank = 4
            }
            guard rank > last else { return false }
            if rank == 3 { action = true }
            last = rank
        }
        return action && last == 5
    }

    /// The newer picker (a question or its review) is open: its key line is the screen's last line, its bar above it.
    static func askScreen(_ screen: String) -> AskScreen? {
        let lines = screen.components(separatedBy: "\n")
        let blank: (String) -> Bool = { $0.trimmingCharacters(in: .whitespaces).isEmpty }
        guard let foot = lines.lastIndex(where: { !blank($0) }), askKeyLine(lines[foot]),
              let head = lines[..<foot].lastIndex(where: { $0.firstMatch(of: /^\s*Ask(?: ·|  )\s*\S/) != nil }),
              let end = lines[head..<foot].firstIndex(where: blank) else { return nil }
        let above = head > 0 ? lines[head - 1].trimmingCharacters(in: .whitespaces) : ""
        return AskScreen(bar: Array(lines[head..<end]), body: Array(lines[end..<foot]), all: Array(lines[head...foot]),
                         width: above.allSatisfy { $0 == "─" } ? displayWidth(above) : 0)
    }

    /// The newer review of `q` with `answers`: the bar, one row per question in order ("Header:", then the answer in a
    /// column of its own, wrapped lines too), "1. Submit answers" and "2. Cancel". Every answer must read as the one
    /// given and as no other choice.
    static func askReviewExact(_ q: QuestionRequest, answers: [QuestionAnswer], screen: String) -> Bool {
        guard q.agent == "claude", q.questions.count > 1, answers.count == q.questions.count,
              q.questions.allSatisfy(validateQuestionCaps),
              zip(q.questions, answers).allSatisfy({ validateAnswerCaps($0, $1) == nil }),
              let a = askScreen(screen), let headers = a.shownHeaders(of: q), let region = a.region else { return false }
        var lines = region.map { l -> String in
            var s = Substring(l)
            while let c = s.last, c.isWhitespace { s = s.dropLast() }
            return String(s)
        }
        while lines.last?.isEmpty == true { lines.removeLast() }
        while lines.first?.isEmpty == true { lines.removeFirst() }
        guard lines.count > 3, lines[lines.count - 3].isEmpty,
              [["❯ 1. Submit answers", "  2. Cancel"], ["  1. Submit answers", "❯ 2. Cancel"]].contains(Array(lines.suffix(2))) else { return false }
        let widest = headers.map(displayWidth).max() ?? 0
        let indent = String(repeating: " ", count: widest + 3)   // "Header:" and two spaces
        var values: [String] = []
        for l in lines.dropLast(3) {
            if l.hasPrefix(indent) {
                guard !values.isEmpty else { return false }
                values[values.count - 1] += bare(l)
            } else {
                guard values.count < headers.count else { return false }
                let h = headers[values.count]
                let start = h + ":" + String(repeating: " ", count: widest + 2 - displayWidth(h))
                guard l.hasPrefix(start) else { return false }
                values.append(bare(String(l.dropFirst(start.count))))
            }
        }
        return values.count == headers.count && q.questions.indices.allSatisfy { readsAs(q.questions[$0], answers[$0], values[$0]) }
    }
}
