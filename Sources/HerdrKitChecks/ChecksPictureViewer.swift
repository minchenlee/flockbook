import CoreGraphics
import Foundation
import HerdrKit

/// The picture viewer, as the mod's test/viewer.test.mjs: the ends, the counter, the fit, the read order.
@MainActor func checksPictureViewer() async {
    func ref(_ d: UInt64, _ w: Int = 400, _ h: Int = 200) -> LogImage.Ref { LogImage.Ref(format: .png, width: w, height: h, offset: 1, index: 0, digest: d) }
    check(ViewerLayout.step(0, 3, -1) == 0 && ViewerLayout.step(0, 3, 1) == 1 && ViewerLayout.step(2, 3, 1) == 2, "viewer: step stops at the ends (no wrap)")
    check(ViewerLayout.step(5, 3, 0) == 2, "viewer: a place past the end is the last")
    check(ViewerLayout.counter(1, 5) == "2 / 5" && ViewerLayout.counter(0, 1) == nil, "viewer: counter \"2 / 5\", none for one picture")

    let (side, top, bottom) = (ViewerLayout.side, ViewerLayout.top, ViewerLayout.bottom)
    let s = ViewerLayout.fit(ref(1, 300, 200), in: CGSize(width: 1200, height: 800))
    check(s?.size == CGSize(width: 300, height: 200) && s?.minX == (1200 - 300) / 2 && s?.minY == top + (800 - top - bottom - 200) / 2,
          "viewer: a small picture keeps its size, centered in the room (\(String(describing: s)))")
    let w = ViewerLayout.fit(ref(2, 8000, 2000), in: CGSize(width: 1200, height: 800))
    check(w.map { $0.width == 1200 - 2 * side && abs($0.width / $0.height - 4) < 0.02 && $0.minX >= side && $0.minY >= top && $0.maxY <= 800 - bottom } == true,
          "viewer: a wide picture fits the room's width, keeps its ratio (\(String(describing: w)))")
    let t = ViewerLayout.fit(ref(3, 1000, 4000), in: CGSize(width: 1200, height: 800))
    check(t?.height == 800 - top - bottom, "viewer: a tall picture fits the room's height")
    check(ViewerLayout.fit(ref(4), in: CGSize(width: 100, height: 100)) == nil && ViewerLayout.fit(ref(5, 0, 0), in: CGSize(width: 1200, height: 800)) == nil,
          "viewer: no room or no size, no place")

    // Opens on the 2nd of 3; reads the shown one, then its right, then its left. The 3rd cannot be read.
    var asked: [UInt64] = []
    let v = PictureViewerState<String>(refs: [ref(1), ref(2), ref(3)], at: 1) { r in asked.append(r.digest); return r.digest == 3 ? nil : "p\(r.digest)" }
    check(v.i == 1 && v.n == 3 && !v.atStart && !v.atEnd && v.counter == "2 / 3", "viewer state: opens at the place asked")
    if case .loading = v.shown { check(true, "viewer state: loading before the read") } else { check(false, "viewer state: loading before the read") }
    await v.load()
    check(asked == [2, 3, 1], "viewer state: the shown picture first, then its neighbours (\(asked))")
    if case .picture(let p) = v.shown { check(p == "p2", "viewer state: the shown picture is read") } else { check(false, "viewer state: the shown picture is read") }
    check(v.go(1), "viewer state: → moves")
    if case .failed = v.shown { check(true, "viewer state: a picture not read is failed") } else { check(false, "viewer state: a picture not read is failed") }
    check(!v.go(1) && v.atEnd, "viewer state: stops at the last")
    v.go(-1); v.go(-1)
    check(!v.go(-1) && v.atStart && v.counter == "1 / 3", "viewer state: stops at the first")
    await v.load()
    check(asked.count == 3, "viewer state: each picture is read once")
    let drop = PictureViewerState<String>(refs: [ref(1, 0, 0), ref(2)], at: 5) { _ in "x" }
    check(drop.n == 1 && drop.i == 0 && drop.counter == nil, "viewer state: pictures with no size are left out; the place is clamped")

    // One read at a time however fast it moves; after the first, it follows where the viewer is.
    var waits: [CheckedContinuation<Void, Never>] = [], asked2: [UInt64] = []
    let many = PictureViewerState<String>(refs: (1...8).map { ref(UInt64($0)) }, at: 0) { r in
        asked2.append(r.digest)
        await withCheckedContinuation { waits.append($0) }
        return "p\(r.digest)"
    }
    let run = Task { await many.load() }
    for _ in 0..<50 where waits.isEmpty { await Task.yield() }
    for _ in 0..<7 { many.go(1); await many.load() }
    check(waits.count == 1, "viewer state: one read in flight (\(waits.count))")
    for _ in 0..<500 {
        if !waits.isEmpty { waits.removeFirst().resume() }
        await Task.yield()
    }
    await run.value
    check(asked2 == [1, 8, 7], "viewer state: after the first, the shown one, then its neighbour (\(asked2))")
    if case .picture(let p) = many.shown { check(p == "p8", "viewer state: shows where it is") } else { check(false, "viewer state: shows where it is") }

    // Stopped (the viewer closed): no more reads.
    var asked3 = 0
    let gone = PictureViewerState<String>(refs: [ref(1), ref(2)], at: 0) { _ in asked3 += 1; return "x" }
    gone.stop()
    await gone.load()
    check(asked3 == 0, "viewer state: a stopped viewer reads nothing")
}
