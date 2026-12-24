import SwiftUI
import UIKit

/// What the bar of the own live position needs. It stands in the environment of the
/// map, from where every page presented over it inherits it: no page can forget to
/// hand it on.
struct LiveSight {
    let live: LiveController
    /// Knows the names.
    let messages: MessagesController
}

private struct LiveSightKey: EnvironmentKey {
    static let defaultValue: LiveSight? = nil
}

/// Whether a tap on the words of the bar opens "Live-Standort senden"; not on that page.
private struct LiveChangeableKey: EnvironmentKey {
    static let defaultValue = true
}

extension EnvironmentValues {
    var liveSight: LiveSight? {
        get { self[LiveSightKey.self] }
        set { self[LiveSightKey.self] = newValue }
    }

    var liveChangeable: Bool {
        get { self[LiveChangeableKey.self] }
        set { self[LiveChangeableKey.self] = newValue }
    }
}

extension View {
    /// The bar under the title line of a page that covers the map. Inside its
    /// `NavigationStack`, on every page of it.
    func liveBar() -> some View {
        safeAreaInset(edge: .top, spacing: 0) { LivePageStrip() }
    }

    /// The bar above a page of iOS, which has no room for it inside.
    func liveBarAbove() -> some View {
        VStack(spacing: 0) {
            LivePageStrip(above: true)
            self
        }
    }
}

// MARK: - The bar

/// While the own live position is sent: that it is, and "Beenden". Below it what there is
/// to say about it. For an end the server does not know yet a quiet line. Above all of it the
/// bar of a call whose page was put away, so that every page has it too. Takes no room
/// otherwise.
struct LiveStrip: View {
    @Environment(\.liveSight) private var sight
    @Environment(\.callSight) private var calls

    var body: some View {
        if let sight, let calls {
            LiveStripContent(live: sight.live, messages: sight.messages, calls: calls)
        }
    }
}

private extension LiveController {
    /// There is something to show in the strip.
    var hasStrip: Bool { status != nil || ending || message != nil }
}

private struct LiveStripContent: View {
    @ObservedObject var live: LiveController
    @ObservedObject var messages: MessagesController
    @ObservedObject var calls: CallController
    @Environment(\.liveChangeable) private var changeable
    @Environment(\.openPages) private var pages

    var body: some View {
        if live.hasStrip || calls.minimized {
            VStack(spacing: ZG.Space.s2) {
                if let call = calls.shown, calls.minimized {
                    CallBar(call: call, open: { calls.pageOpen = true }, hangup: { calls.hangup() })
                }
                if let info = live.status {
                    LiveBar(
                        info: info, names: info.recipients.map { messages.name(of: $0) }, now: live.now,
                        change: changeable
                            ? { LiveChanger.open(live: live, messages: messages, calls: calls, pages: pages) } : nil,
                        stop: { live.stop() })
                } else if live.ending {
                    LiveEndingLine()
                }
                if let message = live.message {
                    Notice(text: message, warning: true)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("live-message")
                        .onTapGesture { live.message = nil }
                }
            }
            .frame(maxWidth: 480)
        }
    }
}

/// The same with the margins of a page.
struct LivePageStrip: View {
    /// Above a page of iOS, in a sheet that may reach the top of the screen.
    var above = false
    @Environment(\.liveSight) private var sight
    @Environment(\.callSight) private var calls

    var body: some View {
        if let sight, let calls {
            LivePageStripContent(live: sight.live, calls: calls, above: above)
        }
    }
}

private struct LivePageStripContent: View {
    @ObservedObject var live: LiveController
    @ObservedObject var calls: CallController
    let above: Bool

    var body: some View {
        if live.hasStrip || calls.minimized {
            LiveStrip()
                .padding(.horizontal, ZG.Space.s3)
                .padding(.top, ZG.Space.s1)
                .padding(.bottom, ZG.Space.s2)
                .modifier(ClearOfStatusBar(active: above))
                .frame(maxWidth: .infinity)
                .background(ZG.Color.surface)
        }
    }
}

/// A sheet raised to the top has no safe area there, so the bar would lie on the clock and
/// the battery: as far down as the status bar reaches into it.
private struct ClearOfStatusBar: ViewModifier {
    let active: Bool
    @State private var top: CGFloat = 0

    func body(content: Content) -> some View {
        if active {
            content
                .padding(.top, top)
                .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).minY } action: { y in
                    top = max(0, Self.statusBar - y)
                }
        } else {
            content
        }
    }

    @MainActor private static var statusBar: CGFloat {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let scene = scenes.first { $0.activationState == .foregroundActive } ?? scenes.first
        return scene?.statusBarManager?.statusBarFrame.height ?? 0
    }
}

/// "Du sendest deinen Standort an Anna", how long still, and "Beenden", which asks nothing.
/// A tap on the words opens "Live-Standort senden" with those who get it, to change them.
private struct LiveBar: View {
    let info: LiveInfo
    /// Of those who get it, as they come from the server.
    let names: [String]
    let now: Date
    /// Nil on the page that would open.
    let change: (() -> Void)?
    let stop: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize

    private var problem: String? { LiveTexts.problem(info, now: now) }

    var body: some View {
        // With large type "Beenden" goes below the words, where it has room.
        let layout = typeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: ZG.Space.s1))
            : AnyLayout(HStackLayout(spacing: ZG.Space.s2))
        let shape = RoundedRectangle(cornerRadius: ZG.Radius.tile)
        return layout {
            if let change {
                Button(action: change) { words.contentShape(Rectangle()) }
                    .buttonStyle(.plain)
                    .accessibilityHint(LiveTexts.changeHint)
                    .accessibilityIdentifier("live-change")
            } else {
                words
            }
            stopButton
        }
        .padding(.leading, 10)
        .padding(.trailing, ZG.Space.s1)
        .padding(.vertical, 1)
        .background(ZG.Color.selected, in: shape)
        .overlay(shape.stroke(problem == nil ? ZG.Color.accent : ZG.Color.danger, lineWidth: 1))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("live-bar")
    }

    private var words: some View {
        HStack(spacing: ZG.Space.s2) {
            Image(systemName: problem == nil ? LiveSymbol.name : "wifi.slash")
                .font(.system(size: 20))
                .foregroundStyle(problem == nil ? ZG.Color.accent : ZG.Color.danger)
                .accessibilityHidden(true)
            lines
                .font(.footnote)
                .monospacedDigit()
                .foregroundStyle(ZG.Color.text)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.vertical, ZG.Space.s1)
    }

    @ViewBuilder private var lines: some View {
        if let problem {
            Text(verbatim: problem)
                .fontWeight(.semibold)
                .accessibilityIdentifier("live-problem")
        } else {
            VStack(alignment: .leading, spacing: 1) {
                Text(verbatim: LiveTexts.sending(to: names.first ?? ""))
                    .fontWeight(.semibold)
                remaining
                    .foregroundStyle(ZG.Color.muted)
            }
        }
    }

    private var remaining: Text {
        let time = Text(verbatim: LiveTexts.remaining(info.untilMs, now: now))
        guard let others = LiveTexts.others(recipients: names.count) else { return time }
        let who = Text(verbatim: others).fontWeight(.semibold).foregroundColor(ZG.Color.text)
        return who + Text(verbatim: " · ") + time
    }

    private var stopButton: some View {
        Button(LiveTexts.stop, action: stop)
            .buttonStyle(BarButtonStyle())
            .fixedSize()
            .layoutPriority(1)
            .accessibilityLabel(LiveTexts.stopLabel)
            .accessibilityIdentifier("live-stop")
    }
}

/// Opens "Live-Standort senden" from the bar, over whatever is in front: the bar stands on
/// pages that are themselves presented, and the map always presents its sheet, so a
/// `.sheet` of the bar's own would not show. Once open, the bar on it opens nothing more.
/// It tells `pages` of itself like every other page with input, so that a tapped notice
/// waits for it instead of being presented under it or closing the page below.
@MainActor
enum LiveChanger {
    static func open(live: LiveController, messages: MessagesController, calls: CallController, pages: OpenPages?) {
        guard !live.starting, var front = frontController() else { return }
        while let next = front.presentedViewController, !next.isBeingDismissed { front = next }
        guard !(front is Host) else { return }
        let host = Host(rootView: AnyView(EmptyView()))
        host.rootView = AnyView(
            LiveStartSheet(live: live, messages: messages, peer: nil) { [weak host] in
                host?.dismiss(animated: true)
            }
            .openPage(.input)
            .environment(\.openPages, pages)
            .environment(\.liveSight, LiveSight(live: live, messages: messages))
            .environment(\.callSight, calls))
        // The app sets its own look; the page in front has it.
        host.overrideUserInterfaceStyle = front.traitCollection.userInterfaceStyle
        front.present(host, animated: true)
    }

    private static func frontController() -> UIViewController? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let scene = scenes.first { $0.activationState == .foregroundActive } ?? scenes.first
        return scene?.keyWindow?.rootViewController
    }

    private final class Host: UIHostingController<AnyView> {}
}

/// In place of the bar once it is ended, while the others still see the last position.
/// Nothing to tap: it goes by itself.
private struct LiveEndingLine: View {
    var body: some View {
        let shape = RoundedRectangle(cornerRadius: ZG.Radius.tile)
        HStack(spacing: ZG.Space.s2) {
            Image(systemName: "wifi.slash")
                .font(.system(size: 20))
                .accessibilityHidden(true)
            Text(LiveTexts.ending)
                .font(.footnote)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityIdentifier("live-ending")
        }
        .foregroundStyle(ZG.Color.muted)
        .padding(.horizontal, 10)
        .padding(.vertical, ZG.Space.s2)
        .background(ZG.Color.surface, in: shape)
        .overlay(shape.stroke(ZG.Color.line, lineWidth: 1))
    }
}

/// The compact button of the app, for a finger as high as any other. Also on the bar of a call.
struct BarButtonStyle: ButtonStyle {
    var kind = ZGButtonStyle.Kind.neutral

    func makeBody(configuration: Configuration) -> some View {
        ZGButtonStyle(kind, compact: true).makeBody(configuration: configuration)
            .frame(minHeight: 44)
            .contentShape(Rectangle())
    }
}

/// The sign of the live position.
enum LiveSymbol {
    static let name = "dot.radiowaves.left.and.right"
}

// MARK: - At the name of somebody who sends

/// Under the title line of a conversation while the other one sends: how old the
/// position is, and the way to it on the map.
struct LivePersonArea: View {
    @ObservedObject var live: LiveController
    let peer: String
    /// The messages of the conversation.
    let messages: [MessageInfo]
    let show: () -> Void

    var body: some View {
        if sends(at: Date()) != nil {
            // Also before a position came and once the time ran out, which the controller
            // does not count for; a timeline rests while it is not on screen.
            TimelineView(.periodic(from: .now, by: 10)) { context in
                if let sends = sends(at: context.date) {
                    LivePersonButton(sends: sends, now: context.date, show: show)
                        .padding(.horizontal, ZG.Space.s3)
                        .padding(.top, ZG.Space.s1)
                        .padding(.bottom, ZG.Space.s2)
                }
            }
        }
    }

    private func sends(at now: Date) -> LiveAtName? {
        LiveAtName(of: peer, people: live.people, messages: messages, now: now)
    }
}

/// "Live-Standort · vor 2 min", "bis 15:30" and "Auf Karte"; paler once it is old, locked
/// while there is no position.
private struct LivePersonButton: View {
    let sends: LiveAtName
    let now: Date
    let show: () -> Void

    private var position: LivePositionInfo? {
        guard case .position(let position) = sends else { return nil }
        return position
    }

    /// The newest position is fresh.
    private var fresh: Bool {
        position.map { !LiveTexts.stale($0.atMs, now: now) } ?? false
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 22)
        Button(action: show) {
            HStack(spacing: 10) {
                sign
                words
                toMap
            }
            .padding(.leading, 6)
            .padding(.trailing, ZG.Space.s4)
            .padding(.vertical, ZG.Space.s1)
            .frame(maxWidth: .infinity, minHeight: 44)
            .background(ZG.Color.tile, in: shape)
            .overlay(shape.stroke(ZG.Color.line, lineWidth: 1))
            .contentShape(shape)
        }
        .buttonStyle(.plain)
        .disabled(position == nil)
        .accessibilityIdentifier("live-person")
    }

    private var sign: some View {
        Image(systemName: LiveSymbol.name)
            .font(.system(size: 16))
            .foregroundStyle(fresh ? ZG.Color.surface : ZG.Color.muted)
            .frame(width: 32, height: 32)
            .background(fresh ? ZG.Color.text : ZG.Color.surface, in: Circle())
            .overlay(Circle().stroke(fresh ? Color.clear : ZG.Color.muted, lineWidth: 2))
            .accessibilityHidden(true)
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(verbatim: LiveTexts.personTitle(position, now: now))
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(fresh ? ZG.Color.text : ZG.Color.muted)
            Text(verbatim: LiveTexts.personDetail(position, calendar: .current))
                .font(.caption)
                .foregroundStyle(ZG.Color.muted)
        }
        .monospacedDigit()
        .multilineTextAlignment(.leading)
        .fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var toMap: some View {
        HStack(spacing: ZG.Space.s1) {
            Image(systemName: "map")
                .accessibilityHidden(true)
            Text(LiveTexts.onMap)
        }
        .font(.subheadline.weight(.semibold))
        .foregroundStyle(ZG.Color.accent)
        .opacity(position == nil ? 0.4 : 1)
    }
}

// MARK: - Starting

/// The way to the page that starts it, on top of "Nachrichten". Not there while it is
/// sent: the bar stands on the page then.
struct LiveEntryRow: View {
    @ObservedObject var live: LiveController
    let open: () -> Void

    var body: some View {
        if live.status == nil {
            Button(action: open) {
                HStack(spacing: ZG.Space.s3) {
                    Image(systemName: LiveSymbol.name)
                        .font(.system(size: 20))
                        .foregroundStyle(ZG.Color.accent)
                        .frame(width: 44, height: 44)
                        .background(ZG.Color.selected, in: Circle())
                        .accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(LiveTexts.title)
                            .font(.body.weight(.semibold))
                            .foregroundStyle(ZG.Color.text)
                        Text(LiveTexts.sendTo)
                            .font(.subheadline)
                            .foregroundStyle(ZG.Color.muted)
                    }
                    Spacer(minLength: 0)
                }
                .padding(.vertical, ZG.Space.s1)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("messages-live")
        }
    }
}

/// "Live-Standort senden": to whom and for how long. It closes once the sending began; an
/// error shows on it, in the strip every page has.
struct LiveStartSheet: View {
    @ObservedObject var live: LiveController
    @ObservedObject var messages: MessagesController
    let close: () -> Void
    @State private var choice: LiveChoice

    /// `peer`: the other of the conversation it was opened from.
    init(live: LiveController, messages: MessagesController, peer: String?, close: @escaping () -> Void) {
        self.live = live
        self.messages = messages
        self.close = close
        _choice = State(initialValue: LiveChoice(peer: peer, running: live.status?.recipients ?? []))
    }

    private var contacts: [MessageContact] { messages.contacts.filter { $0.listed } }
    private var recipients: [String] { choice.recipients(among: messages.contacts) }

    var body: some View {
        NavigationStack {
            List {
                whom
                howLong
            }
            .listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .disabled(live.starting)
            .safeAreaInset(edge: .bottom, spacing: 0) {
                SendBar(
                    notice: LiveTexts.whileLocked, text: "", sending: live.starting, enabled: !recipients.isEmpty,
                    identifier: "live-go", send: { live.start(to: recipients, lasting: choice.duration) })
            }
            .liveBar()
            .environment(\.liveChangeable, false)
            .background(ZG.Color.ground)
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("live-start")
            .navigationTitle(LiveTexts.send)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(MessageTexts.cancel, action: cancel)
                        .accessibilityIdentifier("live-cancel")
                }
            }
        }
        .interactiveDismissDisabled(live.starting)
        .onChange(of: live.begun) { _ in close() }
    }

    private var whom: some View {
        Section {
            if contacts.isEmpty {
                Text(MessageTexts.noContacts)
                    .font(.callout)
                    .foregroundStyle(ZG.Color.muted)
                    .accessibilityIdentifier("live-nobody")
            }
            ForEach(Array(contacts.enumerated()), id: \.element.id) { index, contact in
                LiveContactRow(
                    name: MessageTexts.name(contact.name), chosen: choice.chosen.contains(contact.id),
                    toggle: { choice.toggle(contact.id) })
                    .accessibilityIdentifier("live-contact-\(index + 1)")
            }
        } header: {
            Text(LiveTexts.whom).textCase(nil)
        }
    }

    private var howLong: some View {
        Section {
            ForEach(LiveDuration.allCases, id: \.self) { duration in
                durationRow(duration)
            }
        } header: {
            Text(LiveTexts.howLong).textCase(nil)
        }
    }

    private func durationRow(_ duration: LiveDuration) -> some View {
        let chosen = choice.duration == duration
        return Button {
            choice.duration = duration
        } label: {
            HStack {
                Text(LiveTexts.duration(duration))
                    .foregroundStyle(ZG.Color.text)
                Spacer(minLength: 0)
                if chosen {
                    Image(systemName: "checkmark")
                        .font(.body.weight(.semibold))
                        .foregroundStyle(ZG.Color.accent)
                        .accessibilityHidden(true)
                }
            }
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(chosen ? .isSelected : [])
        .accessibilityIdentifier(Self.identifier(duration))
    }

    private static func identifier(_ duration: LiveDuration) -> String {
        switch duration {
        case .hour: return "live-hour"
        case .fourHours: return "live-four-hours"
        case .untilOff: return "live-until-off"
        }
    }

    private func cancel() {
        live.cancelStart()
        close()
    }
}

/// A contact to tick; several can be.
private struct LiveContactRow: View {
    let name: String
    let chosen: Bool
    let toggle: () -> Void

    var body: some View {
        Button(action: toggle) {
            HStack(spacing: ZG.Space.s3) {
                MessageAvatar(name: name)
                Text(verbatim: name)
                    .foregroundStyle(ZG.Color.text)
                Spacer(minLength: 0)
                Image(systemName: chosen ? "checkmark.circle.fill" : "circle")
                    .font(.title2)
                    .foregroundStyle(chosen ? ZG.Color.accent : ZG.Color.line)
                    .accessibilityHidden(true)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }
}
