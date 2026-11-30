import CoreGraphics
import Observation

/// The in-app picture viewer (the mod's viewer.js, C2): where the picture goes in the window, the place in the row's
/// pictures, and the files it has read. ← and → stop at the first and the last (no wrap); the counter shows for two or more.
public enum ViewerLayout {
    /// Room around the picture: the arrows at the sides, the close button above, the counter below.
    public static let side: CGFloat = 64, top: CGFloat = 56, bottom: CGFloat = 56
    /// The viewer's picture is read at most this many pixels on its long side.
    public static let viewSide = 2048

    /// The next place from `i` of `n` going `d` (-1, +1, or 0 to clamp): it stops at the ends.
    public static func step(_ i: Int, _ n: Int, _ d: Int) -> Int { Swift.max(0, Swift.min(n - 1, i + d)) }
    /// "2 / 5"; nil for one picture.
    public static func counter(_ i: Int, _ n: Int) -> String? { n > 1 ? "\(i + 1) / \(n)" : nil }

    /// `width` × `height` scaled down to fit `maxW` × `maxH`, whole points, never larger, at least 1. Nil with no size or no room.
    public static func fitSize(width: CGFloat, height: CGFloat, maxW: CGFloat, maxH: CGFloat) -> CGSize? {
        guard width > 0, height > 0, maxW > 0, maxH > 0 else { return nil }
        let k = Swift.min(1, maxW / width, maxH / height)
        return CGSize(width: Swift.max(1, (width * k).rounded()), height: Swift.max(1, (height * k).rounded()))
    }

    /// Where the picture goes in a window of `size`: its viewer size (`viewSide` at most) fitted in the room between
    /// the controls, centered. Nil with no room or no size.
    public static func fit(_ r: LogImage.Ref, in size: CGSize) -> CGRect? {
        let side = CGFloat(viewSide)
        guard let own = fitSize(width: CGFloat(r.width), height: CGFloat(r.height), maxW: side, maxH: side),
              let s = fitSize(width: own.width, height: own.height, maxW: size.width - 2 * self.side, maxH: size.height - top - bottom)
        else { return nil }
        let roomH = size.height - top - bottom
        return CGRect(x: ((size.width - s.width) / 2).rounded(), y: (top + (roomH - s.height) / 2).rounded(), width: s.width, height: s.height)
    }
}

/// The viewer's pictures and where it is. It reads the shown picture first, then the ones beside it (so ← and → show at
/// once), one read at a time: a quick run of → does not start a read for each picture passed. `stop()` ends the reads.
@MainActor @Observable public final class PictureViewerState<Picture> {
    public enum Shown { case loading, picture(Picture), failed }

    public let refs: [LogImage.Ref]
    public private(set) var i: Int
    private var files: [Int: Shown] = [:]
    @ObservationIgnored private var asked: Set<Int> = []
    @ObservationIgnored private var busy = false
    @ObservationIgnored private var stopped = false
    @ObservationIgnored private let ask: @MainActor (LogImage.Ref) async -> Picture?

    /// `refs`: a row's pictures; those with no size are left out. `at`: the place in what is left, clamped.
    public init(refs: [LogImage.Ref], at: Int, ask: @escaping @MainActor (LogImage.Ref) async -> Picture?) {
        self.refs = refs.filter { $0.width > 0 && $0.height > 0 }
        self.i = ViewerLayout.step(at, self.refs.count, 0)
        self.ask = ask
    }

    public var n: Int { refs.count }
    public var ref: LogImage.Ref? { refs.indices.contains(i) ? refs[i] : nil }
    public var atStart: Bool { i <= 0 }
    public var atEnd: Bool { i >= n - 1 }
    public var counter: String? { ViewerLayout.counter(i, n) }
    public var shown: Shown { files[i] ?? .loading }

    /// Moves; true when it did (not at an end).
    @discardableResult public func go(_ d: Int) -> Bool {
        let j = ViewerLayout.step(i, n, d)
        guard j != i else { return false }
        i = j
        return true
    }

    /// The next place to read: the shown one, then the ones beside it; nil when they are all asked.
    public var wanted: Int? {
        guard !stopped else { return nil }
        return [i, i + 1, i - 1].first { $0 >= 0 && $0 < n && !asked.contains($0) }
    }

    /// Reads what `wanted` names until nothing is left. A second call while one runs returns at once (the running one
    /// follows where the viewer is).
    public func load() async {
        guard !busy else { return }
        busy = true
        defer { busy = false }
        while let j = wanted {
            asked.insert(j)
            files[j] = .loading
            let p = await ask(refs[j])
            files[j] = p.map { .picture($0) } ?? .failed
        }
    }

    public func stop() { stopped = true }
}
