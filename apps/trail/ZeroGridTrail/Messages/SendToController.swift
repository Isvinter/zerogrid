import Combine
import Foundation

/// What "Senden an …" sends, with the two lines that say what it is.
struct SendWhat: Identifiable {
    let id: UUID
    let attachment: MessageAttachment
    let title: String
    let facts: String

    init(id: UUID = UUID(), attachment: MessageAttachment, title: String, facts: String) {
        self.id = id
        self.attachment = attachment
        self.title = title
        self.facts = facts
    }
}

/// The state of one sheet "Senden an …": to whom, with which words, and what
/// became of it. Made by `MessagesController.sendTo`. The core's calls run on a
/// queue of their own, never on the main thread.
@MainActor
final class SendToController: ObservableObject {
    enum Phase: Equatable {
        case editing
        case sending
        /// `leftOut`: photos and notes that could not go along.
        case sent(name: String, leftOut: UInt32)
        case failed(String)
    }

    let what: SendWhat
    /// The contacts one can write to.
    @Published private(set) var contacts: [MessageContact] = []
    @Published private(set) var signedIn = false
    /// The account and the contacts were read; before, `signedIn` says nothing.
    @Published private(set) var loaded = false
    @Published var peer: String?
    @Published var text = ""
    /// Only for a tour: with its photos and notes.
    @Published var withMedia = true
    @Published private(set) var phase = Phase.editing

    /// It is on its way: the conversations changed.
    var onSent: (() -> Void)?
    /// A sending began, or ended either way.
    var onSending: ((Bool) -> Void)?

    /// The phase is the failure of a reading, not of a sending.
    private var loadFailed = false
    private let calls: MessageCalls
    private let queue = DispatchQueue(label: "de.zeibig.zerogrid.trail.send-to", qos: .userInitiated)

    init(what: SendWhat, calls: MessageCalls) {
        self.what = what
        self.calls = calls
    }

    /// Reads whom one can send to; the only one is chosen already.
    func load() {
        let calls = calls
        queue.async {
            let signedIn = calls.signedIn()
            let contacts = Result { signedIn ? try calls.contacts() : [] }
            DispatchQueue.main.async {
                self.signedIn = signedIn
                self.loaded = true
                switch contacts {
                case .success(let value):
                    self.contacts = value.filter(\.listed)
                    if self.contacts.count == 1 { self.peer = self.contacts[0].id }
                    if self.loadFailed { self.phase = .editing }
                    self.loadFailed = false
                case .failure(let error):
                    guard self.phase == .editing else { return }
                    self.phase = .failed(MessageTexts.error(error))
                    self.loadFailed = true
                }
            }
        }
    }

    var canSend: Bool {
        switch phase {
        case .sending, .sent: return false
        case .editing, .failed: break
        }
        return contacts.contains { $0.id == peer } && calls.textOk(text, true)
    }

    /// Why there is nobody to choose: nobody is signed in, or the server has no other
    /// account. Nil before it is known, and while an error says it.
    var nobody: String? {
        guard loaded, contacts.isEmpty, !loadFailed else { return nil }
        return signedIn ? MessageTexts.noContacts : MessageTexts.signedOut
    }

    /// It was sent as it is: the sheet closes by itself. What was left out is to be read first.
    var closesItself: Bool {
        if case .sent(_, 0) = phase { return true }
        return false
    }

    /// Sends it to `peer`; after a failure the person and the text are still there.
    func send() {
        guard canSend, let contact = contacts.first(where: { $0.id == peer }) else { return }
        phase = .sending
        loadFailed = false
        onSending?(true)
        let text = text
        let calls = calls
        var attachment = what.attachment
        if case .tour(let id, _) = attachment { attachment = .tour(id, withMedia: withMedia) }
        queue.async { [attachment] in
            let result = Result { try calls.attach(contact.id, attachment, text) }
            DispatchQueue.main.async {
                switch result {
                case .success(let leftOut):
                    self.phase = .sent(name: MessageTexts.name(contact.name), leftOut: leftOut)
                    self.onSent?()
                case .failure(let error):
                    self.phase = .failed(MessageTexts.error(error))
                }
                self.onSending?(false)
            }
        }
    }
}
