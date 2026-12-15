import Foundation

/// Asks the server for its public status until it answers, and tells how that went.
final class Probe: @unchecked Sendable {
    private let lock = NSLock()
    private let start = Date()
    private let before = Probe.networks()
    private var attempts = 0
    private var errors: [String] = []

    /// Returns the report once the server answered or `limit` seconds are over.
    func run(limit: TimeInterval) async -> String {
        let stored = AddressStore.load()
        guard let address = stored.address else {
            return "Adresse nicht lesbar (Schlüsselbund \(stored.status))"
        }
        guard let url = URL(string: "http://\(address)/api/v1/status") else {
            return "Adresse ungültig"
        }
        let setup = URLSessionConfiguration.ephemeral
        setup.timeoutIntervalForRequest = 5
        setup.waitsForConnectivity = false
        let session = URLSession(configuration: setup)
        defer { session.invalidateAndCancel() }
        while Date().timeIntervalSince(start) < limit {
            lock.withLock { attempts += 1 }
            do {
                let (_, response) = try await session.data(from: url)
                let code = (response as? HTTPURLResponse)?.statusCode ?? 0
                if code == 200 { return report("ERREICHT") }
                note("HTTP \(code)")
            } catch {
                note("\((error as NSError).code)")
            }
            try? await Task.sleep(nanoseconds: 500_000_000)
        }
        return report("NICHT erreicht")
    }

    /// Also for the moment iOS ends the extension.
    func report(_ result: String) -> String {
        let seconds = String(format: "%.1f", Date().timeIntervalSince(start))
        let (tries, failed) = lock.withLock { (attempts, errors) }
        return "\(result) nach \(seconds) s, Versuch \(tries)\n"
            + "Netz vorher: \(before), jetzt: \(Probe.networks())"
            + (failed.isEmpty ? "" : "\nFehler: \(failed.joined(separator: ", "))")
    }

    private func note(_ error: String) {
        lock.withLock {
            // Each kind of error once, in the order they came.
            if !errors.contains(error) { errors.append(error) }
        }
    }

    /// Which networks have an IPv4 address; a utun with one is a VPN tunnel.
    static func networks() -> String {
        var list: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&list) == 0 else { return "?" }
        defer { freeifaddrs(list) }
        var found = Set<String>()
        var next = list
        while let entry = next {
            next = entry.pointee.ifa_next
            guard entry.pointee.ifa_addr?.pointee.sa_family == UInt8(AF_INET) else { continue }
            let name = String(cString: entry.pointee.ifa_name)
            if name == "en0" { found.insert("WLAN") }
            if name.hasPrefix("pdp_ip") { found.insert("Mobilfunk") }
            if name.hasPrefix("utun") { found.insert("Tunnel") }
        }
        return found.isEmpty ? "keins" : found.sorted().joined(separator: "+")
    }
}
