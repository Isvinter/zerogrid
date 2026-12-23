import SwiftUI
import UIKit

private struct CallSightKey: EnvironmentKey {
    static let defaultValue: CallController? = nil
}

extension EnvironmentValues {
    /// The calls, for the bar on every page; beside `liveSight`, whose strip shows it.
    var callSight: CallController? {
        get { self[CallSightKey.self] }
        set { self[CallSightKey.self] = newValue }
    }
}

/// The telephone in the title line of a conversation.
struct CallButton: View {
    let name: String
    let call: () -> Void

    var body: some View {
        Button(action: call) {
            Image(systemName: "phone")
                .frame(minWidth: 44, minHeight: 44)
                .contentShape(Rectangle())
        }
        .accessibilityLabel(CallTexts.callLabel(name))
        .accessibilityIdentifier("call-start")
    }
}

/// Where the call stands, or how long it lasts: that counts on only while it is on screen.
private struct CallStateText: View {
    let call: CallShown

    var body: some View {
        if let state = CallTexts.state(call.phase) {
            Text(verbatim: state)
        } else if let since = call.talkingSince {
            // In step with the call, so that it changes when a second is full.
            TimelineView(.periodic(from: since, by: 1)) { context in
                Text(verbatim: CallTexts.lasting(since: since, now: context.date))
                    .monospacedDigit()
            }
        }
    }
}

// MARK: - The bar

/// While a call goes on and its page was put away: with whom, how long, and "Auflegen". A tap
/// on the words opens the page again. For a moment after the end it says why.
struct CallBar: View {
    let call: CallShown
    let open: () -> Void
    let hangup: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize

    private var over: Bool {
        if case .over = call.phase { return true }
        return false
    }

    var body: some View {
        // With large type "Auflegen" goes below the words, where it has room.
        let layout = typeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: ZG.Space.s1))
            : AnyLayout(HStackLayout(spacing: ZG.Space.s2))
        let shape = RoundedRectangle(cornerRadius: ZG.Radius.tile)
        return layout {
            Button(action: open) { words.contentShape(Rectangle()) }
                .buttonStyle(.plain)
                .accessibilityHint(CallTexts.openHint)
                .accessibilityIdentifier("call-bar-open")
            if !over {
                Button(CallTexts.hangup, action: hangup)
                    .buttonStyle(BarButtonStyle(kind: .danger))
                    .fixedSize()
                    .layoutPriority(1)
                    .accessibilityIdentifier("call-bar-hangup")
            }
        }
        .padding(.leading, 10)
        .padding(.trailing, ZG.Space.s1)
        .padding(.vertical, 1)
        .background(ZG.Color.selected, in: shape)
        .overlay(shape.stroke(ZG.Color.accent, lineWidth: 1))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("call-bar")
    }

    private var words: some View {
        HStack(spacing: ZG.Space.s2) {
            Image(systemName: "phone")
                .font(.system(size: 20))
                .foregroundStyle(ZG.Color.accent)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 1) {
                Text(verbatim: CallTexts.with(call.name))
                    .fontWeight(.semibold)
                    .foregroundStyle(ZG.Color.text)
                CallStateText(call: call)
                    .foregroundStyle(ZG.Color.muted)
            }
            .font(.footnote)
            .multilineTextAlignment(.leading)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.vertical, ZG.Space.s1)
        .frame(minHeight: 44)
    }
}

// MARK: - The page

/// A call over the whole screen: with whom, where it stands, and the buttons, large enough for
/// gloves. Shown by `CallWindow`.
struct CallPage: View {
    @ObservedObject var calls: CallController
    @ObservedObject var route: CallRoute
    /// The call as last seen: it stays on the page while that goes.
    @State private var last: CallShown?
    @Environment(\.verticalSizeClass) private var heightClass

    private var call: CallShown? { calls.shown ?? last }
    private var onItsSide: Bool { heightClass == .compact }

    var body: some View {
        ZStack {
            ZG.Color.surface.ignoresSafeArea()
            if let call { page(call) }
        }
        .onAppear { last = calls.shown }
        .onChange(of: calls.shown) { shown in
            if let shown { last = shown }
        }
        .onChange(of: calls.shown?.phase) { phase in
            // The end takes the page away soon, too soon to be found by VoiceOver.
            if case .over(let reason)? = phase {
                UIAccessibility.post(notification: .announcement, argument: CallTexts.end(reason))
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("call-page")
        .accessibilityAction(.escape, minimize)
    }

    private func minimize() { calls.pageOpen = false }

    private func page(_ call: CallShown) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Button(action: minimize) {
                Image(systemName: "chevron.down")
                    .font(.system(size: 20, weight: .semibold))
                    .foregroundStyle(ZG.Color.accent)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .padding(.leading, -10)
            .accessibilityLabel(CallTexts.minimize)
            .accessibilityIdentifier("call-minimize")
            // On its side the name and the buttons stand beside each other.
            let layout = onItsSide
                ? AnyLayout(HStackLayout(spacing: ZG.Space.s4)) : AnyLayout(VStackLayout(spacing: ZG.Space.s4))
            layout {
                // With large type the upper part scrolls; the buttons stay.
                ScrollView {
                    about(call)
                        .padding(.top, onItsSide ? 0 : 62)
                        .frame(maxWidth: .infinity)
                }
                .scrollBounceBehavior(.basedOnSize)
                keys(call)
                    .frame(maxWidth: 354)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .padding(.horizontal, 24)
        .padding(.top, ZG.Space.s1)
        .padding(.bottom, 20)
    }

    private func about(_ call: CallShown) -> some View {
        VStack(spacing: 0) {
            Text(verbatim: String(call.name.prefix(1)).uppercased())
                .font(.system(size: onItsSide ? 34 : 54, weight: .bold))
                .foregroundStyle(ZG.Color.accent)
                .frame(width: onItsSide ? 80 : 132, height: onItsSide ? 80 : 132)
                .background(ZG.Color.selected, in: Circle())
                .overlay(Circle().strokeBorder(ZG.Color.line, lineWidth: 1))
                .accessibilityHidden(true)
            Text(verbatim: call.name)
                .font(.title.weight(.bold))
                .foregroundStyle(ZG.Color.text)
                .padding(.top, onItsSide ? ZG.Space.s2 : 22)
                .accessibilityAddTraits(.isHeader)
            CallStateText(call: call)
                .font(.body)
                .foregroundStyle(ZG.Color.muted)
                .padding(.top, 6)
                .accessibilityAddTraits(.updatesFrequently)
                .accessibilityIdentifier("call-state")
            if call.phase == .reconnecting {
                CallWarning(symbol: "wifi.slash", text: CallTexts.reconnecting, identifier: "call-reconnecting") {}
            }
            if calls.microphoneMissing {
                CallWarning(
                    symbol: "mic.slash", text: CallTexts.noMicrophone(call.name), identifier: "call-no-microphone"
                ) {
                    Button(CallTexts.settings) { openAppSettings() }
                        .buttonStyle(ZGButtonStyle())
                        .accessibilityIdentifier("call-settings")
                }
            }
        }
        .multilineTextAlignment(.center)
        .fixedSize(horizontal: false, vertical: true)
    }

    /// Each takes an equal part of the width, as far apart as in the mockup where there is room.
    @ViewBuilder private func keys(_ call: CallShown) -> some View {
        HStack(alignment: .top, spacing: 0) {
            if call.phase == .incoming {
                CallKey(
                    symbol: "phone.down", title: CallTexts.decline, identifier: "call-decline",
                    fill: ZG.Color.danger
                ) { calls.decline() }
                CallKey(
                    symbol: "phone", title: CallTexts.answer, identifier: "call-answer", fill: ZG.Color.accent
                ) { calls.answer() }
            } else {
                CallKey(
                    symbol: "mic.slash", title: CallTexts.mute, identifier: "call-mute",
                    fill: calls.muted ? ZG.Color.accent : nil, on: calls.muted
                ) { calls.toggleMute() }
                CallKey(
                    symbol: "speaker.wave.2", title: CallTexts.speaker, identifier: "call-speaker",
                    fill: route.speaker ? ZG.Color.accent : nil, on: route.speaker
                ) { route.toggleSpeaker() }
                CallKey(
                    symbol: "phone.down", title: CallTexts.hangup, identifier: "call-hangup", fill: ZG.Color.danger
                ) { calls.hangup() }
            }
        }
    }
}

/// A round button with its name below.
private struct CallKey: View {
    let symbol: String
    let title: String
    let identifier: String
    /// nil: a tile.
    let fill: Color?
    /// Of one that stays pressed.
    var on = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: ZG.Space.s2) {
                Image(systemName: symbol)
                    .font(.system(size: 28))
                    .foregroundStyle(fill == nil ? ZG.Color.text : ZG.Color.onAccent)
                    .frame(width: 72, height: 72)
                    .tileBackground(in: Circle(), fill: fill)
                Text(title)
                    .font(.footnote)
                    .foregroundStyle(ZG.Color.text)
                    .lineLimit(1)
                    .minimumScaleFactor(0.6)
            }
            .frame(maxWidth: .infinity)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityAddTraits(on ? .isSelected : [])
        .accessibilityIdentifier(identifier)
    }
}

/// What is wrong with the call, in a red frame.
private struct CallWarning<Action: View>: View {
    let symbol: String
    let text: String
    let identifier: String
    @ViewBuilder let action: () -> Action

    var body: some View {
        VStack(spacing: ZG.Space.s2) {
            HStack(spacing: ZG.Space.s2) {
                Image(systemName: symbol)
                    .foregroundStyle(ZG.Color.danger)
                    .accessibilityHidden(true)
                Text(verbatim: text)
                    .foregroundStyle(ZG.Color.text)
                    .multilineTextAlignment(.leading)
                    .accessibilityIdentifier(identifier)
            }
            .font(.subheadline)
            action()
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .overlay(RoundedRectangle(cornerRadius: ZG.Radius.tile).stroke(ZG.Color.danger, lineWidth: 1))
        .padding(.top, 18)
    }
}
