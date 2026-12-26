import Foundation

/// Opens something once per process, for whoever comes first. Blocking, from any thread;
/// a failure is not kept, so the next one tries again.
final class OpenedOnce<Value>: @unchecked Sendable {
    private let lock = NSLock()
    private let open: () throws -> Value
    private var value: Value?

    init(_ open: @escaping () throws -> Value) {
        self.open = open
    }

    func get() throws -> Value {
        // Held while opening: whoever comes meanwhile waits for this one.
        try lock.withLock {
            if let value { return value }
            let opened = try open()
            value = opened
            return opened
        }
    }
}
