import Foundation
import Network

/// What `CallController` needs to know of the network.
@MainActor
protocol CallNetworkWatching: AnyObject {
    var connected: Bool { get }
    /// The phone has another network, or one again.
    var onChange: (() -> Void)? { get set }
}

/// What tells one network from another. Never logged: it holds addresses.
struct NetworkPrint: Equatable {
    let connected: Bool
    /// By name, the one iOS prefers first; a VPN is one of its own.
    let interfaces: [String]
    let gateways: [String]
}

/// Tells of a change once the network has come to rest: iOS reports several in a row while it
/// moves from the WiFi to the mobile network, and each one told lets a call connect anew.
@MainActor
final class CallNetwork: CallNetworkWatching {
    /// True until iOS has said something else: nobody is kept from calling for that.
    private(set) var connected = true
    var onChange: (() -> Void)?

    private let restSeconds: Double
    /// The network at the last rest, also none.
    private var rested: NetworkPrint?
    /// There was none since the last change told, however short: the connections of before may be
    /// gone, so the next one counts as another, also if it is the same.
    private var lost = false
    /// The newest one.
    private var newest: NetworkPrint?
    private var rest: Task<Void, Never>?
    private var monitor: NWPathMonitor?

    init(restSeconds: Double = 0.3) {
        self.restSeconds = restSeconds
    }

    /// Follows the network of the phone from now on, as long as the app runs.
    func watch() {
        guard monitor == nil else { return }
        let monitor = NWPathMonitor()
        monitor.pathUpdateHandler = { [weak self] path in
            let print = NetworkPrint(
                connected: path.status == .satisfied, interfaces: path.availableInterfaces.map(\.name),
                gateways: path.gateways.map { "\($0)" })
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated { self?.saw(print) }
            }
        }
        monitor.start(queue: DispatchQueue(label: "de.zeibig.zerogrid.trail.call-network"))
        self.monitor = monitor
    }

    func saw(_ print: NetworkPrint) {
        connected = print.connected
        guard print != newest else { return }
        newest = print
        if !print.connected { lost = true }
        // The first one is where it begins, not a change.
        guard rested != nil else {
            rested = print
            return
        }
        rest?.cancel()
        let nanoseconds = UInt64(restSeconds * 1_000_000_000)
        rest = Task { [weak self] in
            try? await Task.sleep(nanoseconds: nanoseconds)
            guard !Task.isCancelled else { return }
            self?.settled(print)
        }
    }

    private func settled(_ print: NetworkPrint) {
        let changed = lost || print != rested
        rested = print
        guard print.connected, changed else { return }
        lost = false
        onChange?()
    }
}
