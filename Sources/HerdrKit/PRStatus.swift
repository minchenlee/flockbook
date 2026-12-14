import Foundation

/// What GitHub says about one pull request: its checks, its review state and its unresolved review comments. The same
/// reading as the helper's `pr-status` (xplat/flockbook-modfeed/src/prstatus.rs): one GraphQL read by the person's own
/// `gh`, with the login it already has. Nothing is written and no token is kept.
public struct PRStatus: Equatable, Sendable {
    public struct Check: Equatable, Sendable { public var name: String; public var url: String? }
    public struct Thread: Equatable, Sendable { public var path: String?; public var line: Int?; public var outdated: Bool; public var author: String?; public var text: String }
    public struct Part: Equatable, Sendable { public var text: String; public var tone: Tone }
    public enum Tone: String, Sendable { case bad, wait, good, plain }

    public var url: String
    public var number: Int
    public var title: String
    public var state: String            // open, closed, merged
    public var draft: Bool
    public var review: String           // approved, changes_requested, review_required, none
    public var requestedBy: [String]    // who asked for changes
    public var mergeable: String        // mergeable, conflicting, unknown
    public var passed: Int, failed: Int, pending: Int, skipped: Int
    public var failing: [Check]
    public var unresolved: Int
    public var threads: [Thread]

    /// UserDefaults key of the setting (a Bool, on when never set).
    public static let onKey = "prStatus"
    public static let listMax = 10
    static let textCharacters = 200
    /// One pull request is asked again after this many seconds.
    public static let again: TimeInterval = 60
    /// The newest pull requests of a list that are asked.
    public static let most = 8

    static let query = "query($o:String!,$r:String!,$n:Int!){repository(owner:$o,name:$r){pullRequest(number:$n){"
        + "number title url state isDraft reviewDecision mergeable headRefName "
        + "reviewThreads(first:100){nodes{isResolved isOutdated path line comments(first:1){nodes{author{login} body}}}} "
        + "latestReviews(first:20){nodes{author{login} state}} "
        + "commits(last:1){nodes{commit{statusCheckRollup{state contexts(first:100){nodes{__typename "
        + "... on CheckRun{name status conclusion detailsUrl} ... on StatusContext{context state targetUrl}}}}}}}}}}"

    public struct Ref: Equatable, Sendable {
        public var owner: String, repo: String, number: Int
        public var url: String { "https://github.com/\(owner)/\(repo)/pull/\(number)" }
    }

    static func nameOK(_ s: String) -> Bool {
        !s.isEmpty && s.count <= 100 && !s.hasPrefix("-")
            && s.unicodeScalars.allSatisfy { $0.isASCII && (CharacterSet.alphanumerics.contains($0) || $0 == "-" || $0 == "_" || $0 == ".") }
    }

    /// Only github.com, only plain owner and repository names, only a number: nothing else reaches `gh`.
    public static func ref(_ url: String) -> Ref? {
        let prefix = "https://github.com/"
        guard url.hasPrefix(prefix) else { return nil }
        let rest = url.dropFirst(prefix.count).prefix { $0 != "?" && $0 != "#" }
        let seg = rest.split(separator: "/", omittingEmptySubsequences: false).map(String.init)
        guard seg.count >= 4, seg[2] == "pull", nameOK(seg[0]), nameOK(seg[1]), !seg[3].isEmpty, seg[3].count <= 9,
              seg[3].unicodeScalars.allSatisfy({ $0.value >= 48 && $0.value <= 57 }), let n = Int(seg[3]) else { return nil }
        return Ref(owner: seg[0], repo: seg[1], number: n)
    }

    /// The arguments for `gh` (after its name).
    public static func arguments(_ r: Ref) -> [String] {
        ["api", "graphql", "-f", "query=\(query)", "-f", "o=\(r.owner)", "-f", "r=\(r.repo)", "-F", "n=\(r.number)"]
    }

    /// A line of a comment as plain words: without pictures (`![alt](address)`, a review bot's badge), HTML tags
    /// (`<sub>`) and the stars of bold text.
    static func plain(_ line: String) -> String {
        let c = Array(line)
        var out = "", i = 0
        while i < c.count {
            if c[i] == "!", i + 1 < c.count, c[i + 1] == "[",
               let close = c[i...].firstIndex(of: "]"), close + 1 < c.count, c[close + 1] == "(", let end = c[close...].firstIndex(of: ")") {
                i = end + 1; continue
            }
            if c[i] == "<", i + 1 < c.count, c[i + 1].isASCII, c[i + 1].isLetter || c[i + 1] == "/", let end = c[i...].firstIndex(of: ">") {
                i = end + 1; continue
            }
            if c[i] == "*", i + 1 < c.count, c[i + 1] == "*" { i += 2; continue }
            out.append(c[i]); i += 1
        }
        return out.split(whereSeparator: \.isWhitespace).joined(separator: " ")
    }

    static func cut(_ s: String) -> String {
        let line = s.split(whereSeparator: \.isNewline).map { plain(String($0)) }.first { !$0.isEmpty } ?? ""
        return line.count <= textCharacters ? line : String(line.prefix(textCharacters)) + "…"
    }

    /// One check's outcome: passed, failed, pending or skipped.
    static func outcome(_ c: [String: Any]) -> String {
        if (c["__typename"] as? String) == "StatusContext" {
            switch c["state"] as? String { case "SUCCESS": return "passed"; case "FAILURE", "ERROR": return "failed"; default: return "pending" }
        }
        if (c["status"] as? String) != "COMPLETED" { return "pending" }
        switch c["conclusion"] as? String { case "SUCCESS": return "passed"; case "NEUTRAL", "SKIPPED": return "skipped"; default: return "failed" }
    }

    /// The status from GitHub's answer (`gh api graphql`). Nil when the answer has no pull request.
    public static func parse(_ data: Data, ref r: Ref) -> PRStatus? {
        guard let top = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let pr = ((top["data"] as? [String: Any])?["repository"] as? [String: Any])?["pullRequest"] as? [String: Any] else { return nil }
        func nodes(_ v: Any?) -> [[String: Any]] { ((v as? [String: Any])?["nodes"] as? [Any])?.compactMap { $0 as? [String: Any] } ?? [] }
        let commit = nodes(pr["commits"]).first?["commit"] as? [String: Any]
        let checks = nodes((commit?["statusCheckRollup"] as? [String: Any])?["contexts"])
        var s = PRStatus(url: r.url, number: r.number, title: pr["title"] as? String ?? "", state: "open", draft: (pr["isDraft"] as? Bool) == true,
                         review: "none", requestedBy: [], mergeable: "unknown", passed: 0, failed: 0, pending: 0, skipped: 0, failing: [], unresolved: 0, threads: [])
        for c in checks {
            switch outcome(c) {
            case "passed": s.passed += 1
            case "skipped": s.skipped += 1
            case "pending": s.pending += 1
            default:
                s.failed += 1
                if s.failing.count < listMax {
                    let stat = (c["__typename"] as? String) == "StatusContext"
                    s.failing.append(Check(name: c[stat ? "context" : "name"] as? String ?? "", url: c[stat ? "targetUrl" : "detailsUrl"] as? String))
                }
            }
        }
        // GitHub's own verdict over every check: the list is the first 100 only, so a failure or a running check past
        // them still counts (as one, without a name).
        switch (commit?["statusCheckRollup"] as? [String: Any])?["state"] as? String {
        case "FAILURE", "ERROR": if s.failed == 0 { s.failed = 1; s.failing.append(Check(name: "a check past the first 100", url: nil)) }
        case "PENDING", "EXPECTED": if s.failed == 0, s.pending == 0 { s.pending = 1 }
        default: break
        }
        let open = nodes(pr["reviewThreads"]).filter { ($0["isResolved"] as? Bool) == false }
        s.unresolved = open.count
        s.threads = open.prefix(listMax).map { t in
            let first = nodes(t["comments"]).first
            return Thread(path: t["path"] as? String, line: t["line"] as? Int, outdated: (t["isOutdated"] as? Bool) == true,
                          author: (first?["author"] as? [String: Any])?["login"] as? String, text: cut(first?["body"] as? String ?? ""))
        }
        s.requestedBy = nodes(pr["latestReviews"]).filter { ($0["state"] as? String) == "CHANGES_REQUESTED" }.compactMap { ($0["author"] as? [String: Any])?["login"] as? String }
        switch pr["reviewDecision"] as? String {
        case "APPROVED": s.review = "approved"
        case "CHANGES_REQUESTED": s.review = "changes_requested"
        case "REVIEW_REQUIRED": s.review = "review_required"
        default: break
        }
        switch pr["state"] as? String { case "MERGED": s.state = "merged"; case "CLOSED": s.state = "closed"; default: break }
        switch pr["mergeable"] as? String { case "MERGEABLE": s.mergeable = "mergeable"; case "CONFLICTING": s.mergeable = "conflicting"; default: break }
        return s
    }

    static func count(_ n: Int, _ one: String, _ many: String) -> String { "\(n) \(n == 1 ? one : many)" }

    /// The words of the status, in reading order (the mod's prParts).
    public var parts: [Part] {
        var out: [Part] = []
        // A merged or closed one is over: its last checks and reviews are no longer something to act on.
        if state == "merged" { return [Part(text: "Merged", tone: .good)] }
        if state == "closed" { return [Part(text: "Closed", tone: .plain)] }
        if draft { out.append(Part(text: "Draft", tone: .plain)) }
        if failed > 0 { out.append(Part(text: Self.count(failed, "check failing", "checks failing"), tone: .bad)) }
        else if pending > 0 { out.append(Part(text: Self.count(pending, "check running", "checks running"), tone: .wait)) }
        else if passed > 0 { out.append(Part(text: "Checks pass", tone: .good)) }
        else { out.append(Part(text: "No checks", tone: .plain)) }
        if review == "approved" { out.append(Part(text: "Approved", tone: .good)) }
        else if review == "changes_requested" { out.append(Part(text: "Changes requested", tone: .bad)) }
        else if review == "review_required", state == "open" { out.append(Part(text: "Review needed", tone: .wait)) }
        if unresolved > 0 { out.append(Part(text: "\(unresolved) unresolved", tone: .bad)) }
        if mergeable == "conflicting", state == "open" { out.append(Part(text: "Conflicts", tone: .bad)) }
        return out
    }
    /// The status line's text: the number first, so the row and the text for the agent name the same pull request.
    public var line: String { (["#\(number)"] + parts.map(\.text)).joined(separator: " · ") }
    /// What the short words mean, as sentences for the details (the failing checks and the comments are listed apart).
    public var notes: [String] {
        guard state == "open" else { return [] }
        var out: [String] = []
        if draft { out.append("A draft: not marked ready for review yet.") }
        if mergeable == "conflicting" { out.append("It has merge conflicts with its base branch.") }
        if review == "changes_requested" { out.append("Changes were requested\(requestedBy.isEmpty ? "" : " by \(requestedBy.joined(separator: ", "))").") }
        else if review == "review_required" { out.append("It waits for a review.") }
        if failed == 0, pending > 0 { out.append("\(Self.count(pending, "check is", "checks are")) still running.") }
        return out
    }
    /// The row's mark: the worst tone of its parts.
    public var tone: Tone {
        let tones = parts.map(\.tone)
        return [Tone.bad, .wait, .good].first { tones.contains($0) } ?? .plain
    }
    /// Whether there is something to do: what "Hand to agent" is for.
    public var needsWork: Bool { state == "open" && (failed > 0 || unresolved > 0 || review == "changes_requested" || mergeable == "conflicting") }

    /// The text "Hand to agent" puts in the reply box. The person reads it, changes it and sends it.
    public var handText: String {
        var lines = ["Please look at pull request #\(number) (\(url))."]
        if failed > 0 {
            lines.append("Failing checks: \(failing.map(\.name).joined(separator: ", "))\(failed > failing.count ? ", and \(failed - failing.count) more" : "").")
        }
        if mergeable == "conflicting" { lines.append("It has merge conflicts with its base branch.") }
        if review == "changes_requested" { lines.append("Changes were requested\(requestedBy.isEmpty ? "" : " by \(requestedBy.joined(separator: ", "))").") }
        if unresolved > 0 {
            lines.append("Unresolved review comments (\(unresolved)):")
            for t in threads {
                lines.append("- \(t.path ?? "(no file)")\(t.line.map { ":\($0)" } ?? "")\(Self.who(t)): \(t.text)")
            }
            if unresolved > threads.count { lines.append("- and \(unresolved - threads.count) more") }
        }
        if draft, state == "open" { lines.insert("It is still a draft.", at: 1) }
        let things = failed + unresolved + (mergeable == "conflicting" ? 1 : 0)
        lines.append(things > 1 ? "Find the cause of each, fix what needs fixing, and tell me what you changed." : "Find the cause, fix it, and tell me what you changed.")
        return lines.joined(separator: "\n")
    }
    /// " (ann, outdated)", " (ann)", " (outdated)" or "".
    static func who(_ t: Thread) -> String {
        let parts = [t.author, t.outdated ? "outdated" : nil].compactMap { $0 }
        return parts.isEmpty ? "" : " (\(parts.joined(separator: ", ")))"
    }

    public enum Failure: Error, Equatable, Sendable {
        case noGH, failed(String)
        public var text: String {
            switch self {
            case .noGH: "gh is not installed"
            case .failed(let why): why.contains("gh auth login") ? "gh is not signed in: run gh auth login in a terminal" : why
            }
        }
    }

    /// Asks `gh` about the pull request at `url` (a GitHub pull request address, checked first).
    public static func fetch(url: String, runner: any SummaryRunner = ProcessRunner()) async -> Result<PRStatus, Failure> {
        guard let r = ref(url) else { return .failure(.failed("Not a GitHub pull request address.")) }
        let out = await runner.run(argv: ["gh"] + arguments(r), input: "", cwd: NSHomeDirectory(), timeout: 20)
        if out.missing { return .failure(.noGH) }
        if out.timedOut { return .failure(.failed("gh did not answer in 20 s.")) }
        guard out.code == 0 else { return .failure(.failed(cut(out.stderr).isEmpty ? "gh failed." : cut(out.stderr))) }
        guard let s = parse(Data(out.stdout.utf8), ref: r) else { return .failure(.failed("GitHub has no such pull request, or this login cannot see it.")) }
        return .success(s)
    }
}
