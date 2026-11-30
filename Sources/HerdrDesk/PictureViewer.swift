import AppKit
import HerdrKit
import SwiftUI

/// The picture viewer that is open: a row's pictures in one log (C2, as the mod's viewer.js). One at a time, held by
/// `AppModel.viewer` and drawn over the whole window by `RootView`.
@MainActor final class PictureViewer {
    /// How the viewer reads a picture (a check gives a slow or failing one).
    static var read: @MainActor (URL, LogImage.Ref) async -> NSImage? = { url, ref in
        await PictureCache.shared.load(url: url, ref: ref, maxPixel: ViewerLayout.viewSide)
    }
    let log: URL
    let state: PictureViewerState<NSImage>
    init(log: URL, refs: [LogImage.Ref], at: Int) {
        self.log = log
        state = PictureViewerState(refs: refs, at: at) { ref in await PictureViewer.read(log, ref) }
    }
}

extension AppModel {
    /// Opens the viewer on picture `at` of `refs` (a row's pictures) in the log at `log`. An open one closes.
    func openPictures(_ log: URL, _ refs: [LogImage.Ref], _ at: Int) {
        let v = PictureViewer(log: log, refs: refs, at: at)
        guard v.state.n > 0 else { return }
        viewer?.state.stop()
        viewer = v
        Task { await v.state.load() }
    }

    func closeViewer() {
        viewer?.state.stop()
        viewer = nil
    }

    /// ← or →: moves, and reads the pictures now beside it.
    func viewerStep(_ d: Int) {
        guard let v = viewer, v.state.go(d) else { return }
        Task { await v.state.load() }
    }
}

/// What a click on a picture asks for: the viewer on picture `index` of `refs` in the log at the URL. Nil where no window
/// hosts a viewer (checks of a single row): the click does nothing.
private struct OpenPicturesKey: EnvironmentKey { static let defaultValue: (@MainActor (URL, [LogImage.Ref], Int) -> Void)? = nil }
extension EnvironmentValues {
    var openPictures: (@MainActor (URL, [LogImage.Ref], Int) -> Void)? {
        get { self[OpenPicturesKey.self] }
        set { self[OpenPicturesKey.self] = newValue }
    }
}

/// The viewer over the window: a dark scrim, the picture fitted and centered, ← and → at the sides (dim at the ends),
/// "2 / 5" below, × above. A click on the scrim closes; a click on the picture does nothing. While it is open it has
/// the keyboard: ← → move, Esc closes (and only the viewer: a find bar under it stays open).
struct PictureViewerView: View {
    let viewer: PictureViewer
    var step: (Int) -> Void
    var close: () -> Void
    private let button: CGFloat = 36

    var body: some View {
        let s = viewer.state
        GeometryReader { geo in
            let size = geo.size
            ZStack(alignment: .topLeading) {
                Color.black.opacity(0.82)
                    .contentShape(Rectangle())
                    .onTapGesture { close() }
                    .accessibilityHidden(true)
                if let ref = s.ref, let fit = ViewerLayout.fit(ref, in: size) {
                    picture(s, fit: fit)
                        .frame(width: fit.width, height: fit.height)
                        .clipShape(RoundedRectangle(cornerRadius: 6))
                        .contentShape(Rectangle())
                        .onTapGesture {}
                        .offset(x: fit.minX, y: fit.minY)
                }
                if s.n > 1 {
                    let mid = (size.height - button) / 2
                    round("chevron.left", "Previous (←)", off: s.atStart) { step(-1) }
                        .offset(x: (ViewerLayout.side - button) / 2, y: mid)
                    round("chevron.right", "Next (→)", off: s.atEnd) { step(1) }
                        .offset(x: size.width - ViewerLayout.side + (ViewerLayout.side - button) / 2, y: mid)
                    if let c = s.counter {
                        Text(c)
                            .font(.system(size: 12.5)).monospacedDigit()
                            .padding(.horizontal, 12).frame(height: 28)
                            .background(.regularMaterial, in: Capsule())
                            .overlay(Capsule().strokeBorder(Color.primary.opacity(0.15), lineWidth: 0.5))
                            .frame(width: size.width)
                            .offset(y: size.height - ViewerLayout.bottom + 14)
                            .accessibilityLabel("Picture \(c)")
                    }
                }
                round("xmark", "Close (Esc)", off: false) { close() }
                    .offset(x: size.width - ViewerLayout.side + (ViewerLayout.side - button) / 2, y: (ViewerLayout.top - button) / 2)
                ViewerKeys(step: step, close: close).frame(width: 1, height: 1).accessibilityHidden(true)
            }
        }
        .environment(\.colorScheme, .dark)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Picture viewer")
    }

    @ViewBuilder private func picture(_ s: PictureViewerState<NSImage>, fit: CGRect) -> some View {
        switch s.shown {
        case .picture(let img):
            Image(nsImage: img).resizable().interpolation(.high).accessibilityLabel("Picture \(s.ref?.width ?? 0) by \(s.ref?.height ?? 0) pixels")
        case .loading:
            status("Loading…")
        case .failed:
            status("Picture not available")
        }
    }

    private func status(_ text: String) -> some View {
        ZStack {
            Color(nsColor: .windowBackgroundColor)
            Text(text).font(.system(size: 13)).foregroundStyle(.secondary).multilineTextAlignment(.center).padding(.horizontal, 12)
        }
        .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Color.primary.opacity(0.15), lineWidth: 1))
    }

    private func round(_ symbol: String, _ tip: String, off: Bool, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.system(size: 14, weight: .semibold))
                .frame(width: button, height: button)
                .background(.regularMaterial, in: Circle())
                .overlay(Circle().strokeBorder(Color.primary.opacity(0.15), lineWidth: 0.5))
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .opacity(off ? 0.4 : 1)
        .disabled(off)
        .help(tip)
        .accessibilityLabel(tip)
    }
}

/// Takes the keyboard while the viewer is open (a focused find field or composer would eat ← → and Esc), and gives it
/// back to what had it when the viewer closes.
struct ViewerKeys: NSViewRepresentable {
    var step: (Int) -> Void
    var close: () -> Void

    final class KeyView: NSView {
        var step: (Int) -> Void = { _ in }
        var close: () -> Void = {}
        weak var before: NSResponder?
        override var acceptsFirstResponder: Bool { true }
        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            guard let w = window else { return }
            if w.firstResponder !== self {
                // A field being edited has its window's field editor as the responder: give back the field.
                let r = w.firstResponder
                before = (r as? NSTextView).flatMap { $0.isFieldEditor ? $0.delegate as? NSResponder : nil } ?? r
            }
            DispatchQueue.main.async { [weak self] in if let self, let w = self.window { w.makeFirstResponder(self) } }
        }
        override func viewWillMove(toWindow w: NSWindow?) {
            if w == nil, let win = window, win.firstResponder === self {
                let back = before
                DispatchQueue.main.async { if let back, (back as? NSView)?.window === win || back === win { win.makeFirstResponder(back) } }
            }
            super.viewWillMove(toWindow: w)
        }
        override func keyDown(with e: NSEvent) {
            switch e.keyCode {
            case 123: step(-1)
            case 124: step(1)
            case 53: close()
            default: super.keyDown(with: e)
            }
        }
        override func cancelOperation(_ sender: Any?) { close() }
    }

    func makeNSView(context: Context) -> KeyView {
        let v = KeyView()
        v.step = step; v.close = close
        return v
    }
    func updateNSView(_ v: KeyView, context: Context) { v.step = step; v.close = close }
}
