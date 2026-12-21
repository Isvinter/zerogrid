// Throwaway: WebSocket to anruf-signal on the home server, reconnects on its own.
import Foundation

final class Signal: NSObject {
    private let url: URL
    private var task: URLSessionWebSocketTask?
    private var wanted = true
    private var keepAlive: Timer?
    private lazy var session = URLSession(configuration: .ephemeral)

    var onMessage: ([String: Any]) -> Void = { _ in }
    var onState: (String) -> Void = { _ in }
    var onOpen: () -> Void = {}

    init(url: URL) { self.url = url }

    func open() {
        wanted = true
        task?.cancel(with: .goingAway, reason: nil)
        let t = session.webSocketTask(with: url)
        task = t
        onState("verbinde …")
        t.resume()
        receive(t)
        let started = Date()
        t.sendPing { [weak self] error in
            DispatchQueue.main.async {
                guard let self, t === self.task else { return }
                if let error {
                    self.failed(t, error)
                } else {
                    self.onState(String(format: "verbunden (%.0f ms)", Date().timeIntervalSince(started) * 1000))
                    self.onOpen()
                }
            }
        }
        keepAlive?.invalidate()
        keepAlive = Timer.scheduledTimer(withTimeInterval: 10, repeats: true) { [weak self] _ in
            guard let self, let t = self.task else { return }
            t.sendPing { error in
                if let error { DispatchQueue.main.async { self.failed(t, error) } }
            }
        }
    }

    /// Drops the current connection and opens a new one (after a network change).
    func reconnect() {
        guard wanted else { return }
        open()
    }

    func close() {
        wanted = false
        keepAlive?.invalidate()
        task?.cancel(with: .goingAway, reason: nil)
        task = nil
        onState("getrennt")
    }

    var isOpen: Bool { task?.state == .running }

    func send(_ message: [String: Any]) {
        guard let data = try? JSONSerialization.data(withJSONObject: message),
              let text = String(data: data, encoding: .utf8), let t = task else { return }
        t.send(.string(text)) { [weak self] error in
            if let error { DispatchQueue.main.async { self?.failed(t, error) } }
        }
    }

    private func receive(_ t: URLSessionWebSocketTask) {
        t.receive { [weak self] result in
            DispatchQueue.main.async {
                guard let self, t === self.task else { return }
                switch result {
                case .success(.string(let text)):
                    if let data = text.data(using: .utf8),
                       let message = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                        self.onMessage(message)
                    }
                    self.receive(t)
                case .success:
                    self.receive(t)
                case .failure(let error):
                    self.failed(t, error)
                }
            }
        }
    }

    private func failed(_ t: URLSessionWebSocketTask, _ error: Error) {
        guard t === task else { return }
        task = nil
        onState("getrennt: \(error.localizedDescription)")
        guard wanted else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + 2) { [weak self] in
            guard let self, self.wanted, self.task == nil else { return }
            self.open()
        }
    }
}
