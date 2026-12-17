import Combine
import Foundation

/// The pages presented over the sheet of the map, as they appear and go: whether
/// they cover the hint of a new message, and what a tapped notice has to wait for.
/// Pages presented from a page come later than it; closing a page takes those
/// presented from it along.
@MainActor
final class OpenPages: ObservableObject {
    enum Kind {
        /// Only shows something: closes for a tapped notice.
        case look
        /// Holds input, the camera or a choice: a tapped notice waits until it is closed.
        case input
    }

    private struct Page {
        let id: UUID
        /// nil: the message pages, which cover the hint but hold nothing back.
        let kind: Kind?
        let close: () -> Void
    }

    /// How long until `blocked` is asked again while a tap waits.
    static let lookAgain: TimeInterval = 0.3

    /// Not published: nothing draws from it, it is asked.
    private var pages: [Page] = []
    /// Something else that holds a tapped notice back, such as a voice note that runs
    /// or an alert. Asked again every `lookAgain` while a tap waits, since an alert
    /// tells nobody when it goes; `recheck()` looks at once.
    var blocked: () -> Bool = { false }
    /// What waits for the pages to go; only the last one asked for.
    private var waiting: (() -> Void)?
    /// The look page told to close, so that it is told once per tap.
    private var closing: UUID?
    /// Runs the work after the delay; on the main queue in the app.
    private let after: (TimeInterval, @escaping @MainActor @Sendable () -> Void) -> Void
    /// A look again is due.
    private var lookingAgain = false

    init(after: @escaping (TimeInterval, @escaping @MainActor @Sendable () -> Void) -> Void = { delay, work in
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) { MainActor.assumeIsolated(work) }
    }) {
        self.after = after
    }

    /// Something stands over the map and the sheet, so the hint of a new message cannot be seen.
    var coversHint: Bool { !pages.isEmpty }

    /// A page stands over the message pages or instead of them, so an open conversation cannot be seen.
    var coversChat: Bool { pages.contains { $0.kind != nil } }

    /// A page appeared; `close` closes it. Returns the id for `closed(_:)`.
    func opened(_ kind: Kind, close: @escaping () -> Void) -> UUID {
        add(kind, close: close)
    }

    /// The message pages appeared: they cover the hint, but there a tapped notice
    /// switches the conversation instead of waiting.
    func openedMessages() -> UUID {
        add(nil, close: {})
    }

    /// The page went, by itself or because it was told to.
    func closed(_ id: UUID) {
        guard pages.contains(where: { $0.id == id }) else { return }
        pages.removeAll { $0.id == id }
        if closing == id { closing = nil }
        recheck()
    }

    /// `work` runs once no page is in the way: pages that only show close, those
    /// with input are waited for, as is what `blocked` names. Only the last work
    /// asked for runs.
    func whenFree(_ work: @escaping () -> Void) {
        waiting = work
        // A page that did not close when told is told again.
        closing = nil
        recheck()
    }

    /// The account changed or its access ended: what waits is not for the next one.
    func cancel() {
        waiting = nil
        closing = nil
    }

    /// Something that held the work back may have ended.
    func recheck() {
        guard let work = waiting else { return }
        if blocked() {
            lookAgainLater()
            return
        }
        if pages.contains(where: { $0.kind == .input }) { return }
        if let look = pages.first(where: { $0.kind == .look }) {
            // The outermost; it takes those presented from it along. What waits runs
            // once it went: a page presented while another goes away is dropped.
            guard closing == nil else { return }
            closing = look.id
            look.close()
            return
        }
        waiting = nil
        work()
    }

    private func lookAgainLater() {
        guard !lookingAgain else { return }
        lookingAgain = true
        after(Self.lookAgain) { [weak self] in
            guard let self else { return }
            self.lookingAgain = false
            self.recheck()
        }
    }

    private func add(_ kind: Kind?, close: @escaping () -> Void) -> UUID {
        let id = UUID()
        pages.append(Page(id: id, kind: kind, close: close))
        return id
    }
}

/// A hold of a page on `OpenPages` that is not a presented page itself, such as a
/// conversation while the pages over it hand over to each other. Kept in `@State`: when
/// the page goes for good, also while a cover hid it, its hold goes with it.
@MainActor
final class TapHold {
    private weak var pages: OpenPages?
    private var id: UUID?

    nonisolated init() {}

    /// Holds a tapped notice back; once, however often it is asked.
    func take(_ pages: OpenPages?) {
        guard id == nil, let pages else { return }
        self.pages = pages
        id = pages.opened(.input) {}
    }

    func release() {
        guard let id else { return }
        self.id = nil
        pages?.closed(id)
    }

    deinit {
        // The state of a view may go on any thread; the pages live on the main one.
        guard let id, let pages else { return }
        DispatchQueue.main.async {
            MainActor.assumeIsolated { pages.closed(id) }
        }
    }
}

#if canImport(SwiftUI)
import SwiftUI

private struct OpenPagesKey: EnvironmentKey {
    static let defaultValue: OpenPages? = nil
}

extension EnvironmentValues {
    /// The pages over the sheet; nil where nobody keeps track of them.
    var openPages: OpenPages? {
        get { self[OpenPagesKey.self] }
        set { self[OpenPagesKey.self] = newValue }
    }
}

extension View {
    /// Tells `openPages` of this presented page while it is on screen. Put on the
    /// root of what a `.sheet` or `.fullScreenCover` shows: there `dismiss` closes it.
    func openPage(_ kind: OpenPages.Kind) -> some View {
        modifier(OpenPageModifier(kind: kind))
    }

    /// The same for the message pages, see `OpenPages.openedMessages()`.
    func openMessagesPage() -> some View {
        modifier(OpenPageModifier(kind: nil))
    }
}

private struct OpenPageModifier: ViewModifier {
    let kind: OpenPages.Kind?
    @Environment(\.openPages) private var pages
    @Environment(\.dismiss) private var dismiss
    @State private var id: UUID?

    func body(content: Content) -> some View {
        content
            .onAppear {
                guard id == nil, let pages else { return }
                if let kind {
                    let dismiss = dismiss
                    id = pages.opened(kind) { dismiss() }
                } else {
                    id = pages.openedMessages()
                }
            }
            // Also while a cover over the whole screen hides it; it comes again with `onAppear`.
            .onDisappear {
                guard let id else { return }
                self.id = nil
                pages?.closed(id)
            }
    }
}
#endif
