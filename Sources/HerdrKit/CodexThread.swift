import Foundation

/// Which rollout a Codex terminal shows now. "/clear" starts another one in the same process, once the next message is
/// sent, and nothing in it names the process: the terminal's title names the thread. Rust: `codex_pick` in `resolver.rs`.
extension SessionResolver {
    /// Another Codex in the same folder: its start, and the thread its title names.
    struct Rival { var start: Date; var thread: String? }

    /// The thread a Codex title names: "⠴ Count to sixty in words | folder". Only the folder: none (no message yet).
    static func codexThread(_ title: String) -> String? {
        var t = Substring(title.trimmingCharacters(in: .whitespacesAndNewlines))
        while let c = t.unicodeScalars.first, (0x2800...0x28FF).contains(c.value) { t = t.dropFirst() }
        guard let bar = t.range(of: " | ", options: .backwards) else { return nil }
        let thread = t[..<bar.lowerBound].trimmingCharacters(in: .whitespaces)
        return thread.isEmpty ? nil : thread
    }

    /// The rollout of a Codex among `c`, the ones in its folder since it started:
    /// 1. The one its title names.
    /// 2. Without those another Codex's title names, or that started after a later one did: the only one; or the newest,
    ///    when no other Codex in the folder can have written it.
    /// Nil when it cannot tell: an old chat, or an empty one, is better than another agent's.
    /// `had`: the one it had before. `strangers`: a Codex that is no need may run in the folder (asked at most once, and
    /// only when it matters: it lists open files). `named`: whether a rollout is of a thread.
    static func codexPick(_ c: [String], thread: String?, start: Date, rivals: [Rival], had: String?,
                          strangers: () -> Bool, named: (String, String) -> Bool) -> String? {
        func newest(_ c: [String]) -> String? {
            c.max { ((codexMeta($0)?.start ?? .distantPast), $0) < ((codexMeta($1)?.start ?? .distantPast), $1) }
        }
        var other: Bool?
        func alone() -> Bool {
            if let other { return !other }
            let o = strangers()
            other = o
            return !o
        }
        if let t = thread, !rivals.contains(where: { $0.thread == t }) {
            let mine = c.filter { named($0, t) }
            if mine.count == 1 || (!mine.isEmpty && rivals.isEmpty && alone()) { return newest(mine) }
        }
        let others = rivals.compactMap(\.thread).filter { $0 != thread }
        let free = c.filter { p in !others.contains { named(p, $0) } }
        let mine = codexBeforeRivals(free, after: start, rivals: rivals.map(\.start))
        let first = rivals.allSatisfy { $0.start > start }
        var pick: String?
        if mine.count == 1, had == nil || had == mine[0] { pick = mine[0] }
        else if !mine.isEmpty, first, alone() { pick = newest(mine) }
        // One it had from its title, after a later one started, is not given up for an older one.
        return newest([pick, had.flatMap { free.contains($0) ? $0 : nil }].compactMap { $0 })
    }

    /// Whether the rollout is of the thread a title names: its name in Codex's own index (`session_index.jsonl`, beside
    /// `codexDir`), or its first message (Codex renames a thread a moment later). A long name ends in "..." in the title.
    static func codexNamed(_ rollout: String, thread: String, codexDir: String) -> Bool {
        func flat(_ s: String) -> String { s.split(whereSeparator: \.isWhitespace).joined(separator: " ") }
        let want = flat(thread)
        let cut = ["...", "…"].first { want.hasSuffix($0) }
        func same(_ name: String) -> Bool {
            guard let cut else { return flat(name) == want }
            return flat(name).hasPrefix(want.dropLast(cut.count).trimmingCharacters(in: .whitespaces))
        }
        func lines(_ d: Data) -> [[String: Any]] {
            d.split(separator: 0x0A).compactMap { try? JSONSerialization.jsonObject(with: Data($0)) as? [String: Any] }
        }
        // rollout-2026-12-31T07-29-07-<id>.jsonl
        let id = String((((rollout as NSString).lastPathComponent as NSString).deletingPathExtension).dropFirst(28))
        let index = (codexDir as NSString).deletingLastPathComponent + "/session_index.jsonl"
        if lines(read(index, tail: true)).contains(where: { $0["id"] as? String == id && ($0["thread_name"] as? String).map(same) == true }) {
            return true
        }
        for l in lines(read(rollout, tail: false)) where l["type"] as? String == "response_item" {
            guard let p = l["payload"] as? [String: Any], p["type"] as? String == "message" else { continue }
            let role = p["role"] as? String
            if role == "assistant" { return false }
            guard role == "user", let content = p["content"] as? [[String: Any]] else { continue }
            if content.contains(where: { ($0["text"] as? String).map(same) == true }) { return true }
        }
        return false
    }

    /// The first or last 1 MB of a file; empty when it cannot be read.
    private static func read(_ path: String, tail: Bool) -> Data {
        guard let fh = FileHandle(forReadingAtPath: path) else { return Data() }
        defer { try? fh.close() }
        if tail, let end = try? fh.seekToEnd() { try? fh.seek(toOffset: end > 1 << 20 ? end - (1 << 20) : 0) }
        return (try? fh.read(upToCount: 1 << 20)) ?? Data()
    }

    /// `codex exec` writes its rollout beside the terminals' ones (`originator` "codex_exec", `source` "exec").
    static func codexExecRollout(_ path: String) -> Bool {
        let first = read(path, tail: false).split(separator: 0x0A, maxSplits: 1).first ?? Data()
        guard let o = try? JSONSerialization.jsonObject(with: Data(first)) as? [String: Any], let p = o["payload"] as? [String: Any] else { return false }
        return (p["originator"] as? String)?.contains("exec") == true || p["source"] as? String == "exec"
    }

    private static func words(_ p: Proc) -> [String] { p.line.split(separator: " ", maxSplits: 8).prefix(8).map(String.init) }

    /// The agent is a `codex exec` run itself.
    static func codexExecs(_ p: Proc) -> Bool { words(p).contains { $0 == "exec" || $0 == "e" } }

    /// The Codex terminals that are none of `known` (agent processes) nor what those run under (`node …/codex`), without
    /// Codex's server and runs that have no terminal.
    static func codexStrangers(known: [Int32], procs: [Proc]) -> [Int32] {
        var mine = Set(known.flatMap { subtree($0, procs: procs) })
        while let up = procs.first(where: { mine.contains($0.pid) && $0.ppid > 1 && !mine.contains($0.ppid) }) { mine.insert(up.ppid) }
        return procs.filter { p in
            guard !mine.contains(p.pid), runs(p, kind: "codex") else { return false }
            let w = words(p)
            guard let i = w.prefix(2).firstIndex(where: { ($0 as NSString).lastPathComponent.hasPrefix("codex") }), i + 1 < w.count else { return true }
            return !["app-server", "exec", "e", "mcp-server", "mcp"].contains(w[i + 1])
        }.map(\.pid)
    }
}
