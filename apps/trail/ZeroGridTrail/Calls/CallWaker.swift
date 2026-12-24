import Foundation
import os

/// Leads a push to the `CallController`, also before there is one: Apple wants a call shown before
/// the push is handled, but Trail may have just been started for it and the core not be open yet.
/// Until then this is the delegate of the system and keeps what the user does for the controller.
/// Without PushKit, for the tests.
@MainActor
final class CallWaker<Host>: CallSystemDelegate {
    /// A call shown for a push before there is a controller.
    @MainActor
    private final class Woken {
        /// A new one once the system has refused it.
        var id = UUID()
        /// Whether the system shows it; nil as long as it has not said so.
        var shows: Bool?
        var answered = false
        /// The user has ended it.
        var declined = false
        /// What the system told of it, in its order.
        var told: [(CallSystemDelegate) -> Void] = []
        var time: CallController.HeldTime?
        /// It ends without a controller.
        var over: CallSystemEnd?
    }

    private let system: CallSystem
    private let background: BackgroundTime
    private let openHost: @Sendable () throws -> Host
    private let make: @MainActor (Host, CallSystem) -> CallController
    /// Only times and states.
    private let log = Logger(subsystem: "de.zeibig.zerogrid.trail", category: "call")

    private var made: CallController?
    private var waiting: Woken?
    private var opening = false
    /// When the last push came, for the log.
    private var arrived = Date()

    /// `open` runs off the main thread, `make` on it, once.
    init(
        system: CallSystem, background: BackgroundTime, open: @escaping @Sendable () throws -> Host,
        make: @escaping @MainActor (Host, CallSystem) -> CallController
    ) {
        self.system = system
        self.background = background
        openHost = open
        self.make = make
        system.delegate = self
    }

    /// Apple woke Trail: a call is shown before this returns.
    func pushed() {
        arrived = Date()
        log.notice("push arrived")
        if let made { made.woken() } else { show() }
        log.notice("reported after \(self.milliseconds, privacy: .public) ms")
        if made == nil { open() }
    }

    /// The controller of this process, whoever comes first. A call that waits for it goes along.
    func controller(host: Host) -> CallController {
        if let made { return made }
        // It becomes the delegate of the system.
        let controller = make(host, system)
        made = controller
        controller.onCallerKnown = { [weak self] in
            guard let self else { return }
            log.notice("caller known after \(self.milliseconds, privacy: .public) ms")
        }
        if let woken = waiting {
            waiting = nil
            log.notice("core open after \(self.milliseconds, privacy: .public) ms")
            controller.woken(shown: woken.id, shows: woken.shows)
            woken.told.forEach { $0(controller) }
            // The controller holds its own.
            woken.time?.giveBack()
        }
        return controller
    }

    private var milliseconds: Int { Int(Date().timeIntervalSince(arrived) * 1000) }

    // MARK: - Without a controller

    /// A second push is taken for the same call.
    private func show() {
        let woken = waiting ?? Woken()
        waiting = woken
        if woken.declined {
            // The push has to show a call, but this one rings no more.
            let id = UUID()
            let system = system
            system.ringNow(id, name: CallTexts.unknown) { if $0 { system.ended(id, .failed) } }
        } else {
            if woken.shows == false {
                woken.id = UUID()
                woken.shows = nil
            }
            let id = woken.id
            system.ringNow(id, name: CallTexts.unknown) { [weak self] in self?.said(woken, id, $0) }
        }
        if woken.time == nil {
            woken.time = CallController.HeldTime(background) { [weak self] in self?.timeIsOver($0) }
        }
    }

    /// The system shows the call, or does not let it ring.
    private func said(_ woken: Woken, _ id: UUID, _ shows: Bool) {
        if let end = woken.over {
            if shows { system.ended(id, end) }
            woken.time?.giveBack()
        } else if woken !== waiting {
            made?.wokenShows(id, shows)
        } else if woken.id == id, woken.shows == nil {
            // After a second push the system answers twice.
            woken.shows = shows
        }
    }

    private func open() {
        guard !opening else { return }
        opening = true
        let openHost = openHost
        DispatchQueue.global(qos: .userInitiated).async {
            let result = Result { try openHost() }
            DispatchQueue.main.async { self.opened(result) }
        }
    }

    private func opened(_ result: Result<Host, Error>) {
        opening = false
        switch result {
        case .success(let host):
            _ = controller(host: host)
        case .failure:
            // As before the first unlocking after a restart of the iPhone. The next push tries again.
            log.notice("core not open after \(self.milliseconds, privacy: .public) ms")
            giveUp(.failed)
        }
    }

    /// Nothing is kept of the call.
    private func giveUp(_ end: CallSystemEnd) {
        guard let woken = waiting else { return }
        waiting = nil
        woken.over = end
        // The system cannot hear yet of the end of a call that it has not shown.
        if woken.shows == nil, !woken.declined { return }
        if woken.shows == true, !woken.declined { system.ended(woken.id, end) }
        woken.time?.giveBack()
    }

    /// iOS halts Trail once the time is given back, and ends it if that takes long.
    private func timeIsOver(_ held: CallController.HeldTime) {
        if let woken = waiting, woken.declined {
            // The core may yet open and hear of it.
            woken.time = nil
            return held.giveBack()
        }
        giveUp(waiting?.answered == true ? .failed : .unanswered)
        held.giveBack(after: 0.5)
    }

    // MARK: - The system

    private func keep(_ id: UUID, _ what: @escaping (CallSystemDelegate) -> Void) -> Woken? {
        guard let woken = waiting, woken.id == id else { return nil }
        woken.told.append(what)
        return woken
    }

    /// Nobody calls from here before there is a controller.
    func systemStarted(_ id: UUID) {}

    func systemAnswered(_ id: UUID) {
        guard let woken = keep(id, { $0.systemAnswered(id) }) else { return }
        woken.answered = true
        woken.shows = true
    }

    func systemEnded(_ id: UUID) {
        keep(id) { $0.systemEnded(id) }?.declined = true
    }

    func systemMuted(_ id: UUID, _ on: Bool) {
        _ = keep(id) { $0.systemMuted(id, on) }
    }

    func systemAudio(active: Bool) {
        waiting?.told.append { $0.systemAudio(active: active) }
    }

    func systemReset() {
        waiting?.declined = true
        waiting?.told.append { $0.systemReset() }
    }
}
