import SwiftUI

/// A message with its number in the conversation, counted from 1 at the top.
struct NumberedMessage: Identifiable {
    let number: Int
    let message: MessageInfo

    var id: String { message.id }
}

/// The messages of one day, numbered on through the whole conversation.
struct NumberedDay: Identifiable {
    let label: String
    let entries: [NumberedMessage]

    /// The first message's id: a day label could come twice if the clocks disagree.
    var id: String { entries.first?.id ?? label }

    /// `MessageTexts.days` with the numbers the bubbles carry for the tests.
    static func of(_ days: [MessageDay]) -> [NumberedDay] {
        var number = 0
        return days.map { day -> NumberedDay in
            let entries = day.messages.map { message -> NumberedMessage in
                number += 1
                return NumberedMessage(number: number, message: message)
            }
            return NumberedDay(label: day.label, entries: entries)
        }
    }
}

/// One conversation: the messages by day, one's own at the right in the accent and
/// the other's at the left on a tile, and below the input. Every state comes from
/// the controller, asked for this page's own `peer`: while the page slides away
/// after the conversation closed, it still shows its name and messages. The input
/// is the conversation's draft, kept in the controller. What attachments need (the
/// camera, the pictures, the map, a choice) stands over it, one page at a time.
struct ChatPage: View {
    @ObservedObject var messages: MessagesController
    let peer: String
    let tools: MessageTools
    @ObservedObject var sync: SyncController
    @ObservedObject var calls: CallController
    /// Closes the message pages, then leads there.
    let leave: (MessagesExit) -> Void
    /// The draft as typed; the controller keeps it per conversation.
    @State private var text = ""
    /// The id of the message "Bei mir löschen" asks about.
    @State private var deleting: String?
    @State private var askingClear = false
    @State private var pages = ChatOverlay() {
        // At once, not at the next drawing: the camera may go before then.
        didSet { holdTap() }
    }
    /// Holds a tapped notice back while `pages.holdsTap`; goes with the page, also when
    /// the page goes for good while a cover hides it.
    @State private var tapHold = TapHold()
    @Environment(\.openPages) private var openPages
    /// Where to go once the page over the conversation is gone.
    @State private var wayOut: MessagesExit?
    /// The messages whose photos and notes were asked for with "Jetzt laden"; until a
    /// round of the synchronisation ends.
    @State private var asked: Set<String> = []
    /// The camera is refused.
    @State private var blocked: MediaPermission?
    /// Why something of "+" does not work: no camera, its picture was lost, no list of tours.
    @State private var notice: String?

    var body: some View {
        conversation
            .sheet(item: page(covering: false), onDismiss: overDismissed) { page in
                over(page).openPage(Self.kind(of: page))
            }
            .fullScreenCover(item: page(covering: true), onDismiss: overDismissed) { page in
                over(page).openPage(Self.kind(of: page))
            }
            .onChange(of: messages.showing?.id) { _ in showLook() }
            // Like a presented page: a cover over the whole screen hides the conversation too.
            .onAppear(perform: holdTap)
            .onDisappear {
                releaseTap()
                calls.leftConversation(with: peer)
            }
            .onChange(of: sync.status?.phase) { phase in
                // One that failed may be asked for again.
                if phase != "running" { asked = [] }
            }
    }

    private var conversation: some View {
        VStack(spacing: 0) {
            LivePageStrip()
            LivePersonArea(
                live: tools.live, peer: peer, messages: messages.messages(of: peer), show: { leave(.person(peer)) })
            MessagesNotice(messages: messages)
                .padding(.horizontal, ZG.Space.s4)
            hints
            ChatThread(
                messages: messages,
                peer: peer,
                asked: asked,
                waitsForWifi: sync.waitsForWifi,
                actions: actions,
                retry: { messages.retry($0) },
                remove: { messages.delete($0) },
                askDelete: { deleting = $0 })
            bottom
        }
        .navigationTitle(messages.name(of: peer))
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItemGroup(placement: .primaryAction) {
                if calls.supported, messages.canWrite(to: peer) {
                    CallButton(name: messages.name(of: peer)) {
                        calls.call(peer: peer, name: messages.name(of: peer))
                    }
                }
                menu
            }
        }
        .onAppear {
            text = messages.draft(for: peer)
            // The VPN often comes up only after the start; without the server there is no button.
            calls.refreshSupport()
        }
        .onChange(of: text) { typed in messages.setDraft(typed, for: peer) }
        // A send that failed puts its text back into the draft.
        .onChange(of: messages.restored) { _ in text = messages.draft(for: peer) }
        .confirmationDialog(
            MessageTexts.deleteConfirm,
            isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
            titleVisibility: .visible,
            presenting: deleting
        ) { id in
            Button(MessageTexts.delete, role: .destructive) { messages.delete(id) }
                .accessibilityIdentifier("message-delete-confirm")
            Button(MessageTexts.cancel, role: .cancel) {}
        }
        .confirmationDialog(MessageTexts.clearConfirm, isPresented: $askingClear, titleVisibility: .visible) {
            Button(MessageTexts.clear, role: .destructive) { messages.clear() }
                .accessibilityIdentifier("messages-clear-confirm")
            Button(MessageTexts.cancel, role: .cancel) {}
        }
    }

    /// "⋯" with "Unterhaltung leeren".
    private var menu: some View {
        Menu {
            Button(role: .destructive) {
                askingClear = true
            } label: {
                Label(MessageTexts.clear, systemImage: "trash")
            }
            .accessibilityIdentifier("messages-clear")
        } label: {
            Image(systemName: "ellipsis.circle")
        }
        .accessibilityLabel(MessageTexts.more)
        .accessibilityIdentifier("messages-menu")
    }

    /// The input, or why there is none.
    @ViewBuilder private var bottom: some View {
        if messages.canWrite(to: peer) {
            ChatComposer(
                text: $text, canSend: messages.canSend(text), attaching: messages.attaching, add: add, send: send)
        } else {
            Text(MessageTexts.gone)
                .font(.callout)
                .foregroundStyle(ZG.Color.muted)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(ZG.Space.s3)
                .overlay(alignment: .top) { ChatLine() }
                .accessibilityIdentifier("messages-gone")
        }
    }

    private func send() {
        messages.setDraft(text, for: peer)
        messages.send()
        // Empty once the send began; a text the controller refused stays.
        text = messages.draft(for: peer)
    }

    /// Sends attachments; the draft goes with the first and leaves the field at once.
    private func sendAttachments(_ list: [MessageAttachment], done: @escaping ([MessageAttachment]) -> Void) {
        messages.clearMessage()
        messages.setDraft(text, for: peer)
        messages.attach(list, done: done)
        text = messages.draft(for: peer)
    }

    // MARK: - Attachments in the conversation

    private var actions: AttachmentActions {
        AttachmentActions(
            file: { id in await messages.file(id) },
            fetchImage: { messages.fetchImage($0) },
            openImage: { pages.open(.image($0)) },
            perform: perform)
    }

    private func perform(_ action: AttachmentCard.Action, _ message: MessageInfo) {
        switch action {
        case .look:
            messages.look(message.id)
        case .take:
            messages.take(message.id)
        case .load:
            asked.insert(message.id)
            messages.loadNow(message.id)
        case .routeHere, .reveal:
            guard let exit = MessagesExit(action, of: message) else { return }
            if pages.idle {
                leave(exit)
            } else {
                wayOut = exit
                closeOver()
            }
        }
    }

    // MARK: - "+"

    private func add(_ kind: AttachmentMenu.Entry) {
        messages.clearMessage()
        notice = nil
        blocked = nil
        switch kind {
        case .camera: openCamera()
        case .images: pages.openPicker()
        case .here: pages.open(.point(.here))
        case .live: pages.open(.live)
        case .point: pages.open(.point(.map))
        case .tour:
            do {
                try tools.tracks.read()
                pages.open(.choice(.tour, tools.tracks.tracks.map { MessageChoice($0) }))
            } catch {
                notice = TracksController.unreadable(error)
            }
        case .route:
            let routes = tools.plan.routes.sorted { $0.updatedAtMs > $1.updatedAtMs }
            pages.open(.choice(.route, routes.map { MessageChoice($0) }))
        }
    }

    private func openCamera() {
        guard tools.media.camera.available else {
            notice = MessageTexts.noCamera
            return
        }
        switch tools.media.permissions.state(.camera) {
        case .allowed: pages.open(.camera)
        case .denied: blocked = .camera
        case .undetermined:
            Task {
                if await tools.media.permissions.request(.camera) {
                    pages.open(.camera)
                } else {
                    blocked = .camera
                }
            }
        }
    }

    /// The first picture of the camera closes it. It goes into this message only: not to
    /// "Fotos", not to a recording that runs, and without a place.
    private func took(_ jpeg: Data) {
        guard case .camera? = pages.current else { return }
        let file = LibraryImport.scratchFolder().appendingPathComponent("kamera.jpg")
        do {
            try jpeg.write(to: file)
            pages.open(.pictures(PictureBatch([file])))
        } catch {
            LibraryImport.discard([file])
            notice = MessageTexts.shotFailed
            closeOver()
        }
    }

    private func picked(_ files: [URL], picker: Int) {
        // Drawn down while the pictures were still copied: nobody wants them any more.
        guard pages.shows(picker: picker) else { return LibraryImport.discard(files) }
        guard !files.isEmpty else { return closeOver() }
        let batch = PictureBatch(files)
        LibraryImport.discard(batch.surplus)
        pages.open(.pictures(batch))
    }

    @ViewBuilder private var hints: some View {
        if let blocked {
            PermissionNotice(permission: blocked) { self.blocked = nil }
                .padding(.horizontal, ZG.Space.s3)
                .padding(.vertical, ZG.Space.s1)
        }
        if let notice {
            Notice(text: notice)
                .padding(.vertical, ZG.Space.s1)
                .onTapGesture { self.notice = nil }
        }
        callHints
    }

    /// Why no call began. Without the microphone a call that was answered goes on; then its own
    /// page says so.
    @ViewBuilder private var callHints: some View {
        if calls.microphoneMissing, calls.shown == nil {
            PermissionNotice(permission: .microphone) { calls.microphoneMissing = false }
                .padding(.horizontal, ZG.Space.s3)
                .padding(.vertical, ZG.Space.s1)
        }
        if let message = calls.message {
            Notice(text: message)
                .accessibilityIdentifier("call-message")
                .padding(.vertical, ZG.Space.s1)
                .onTapGesture { calls.message = nil }
        }
    }

    // MARK: - The page over the conversation

    /// The page as a sheet, or as a cover over the whole screen.
    private func page(covering: Bool) -> Binding<ChatOver?> {
        Binding(
            get: {
                guard let page = pages.current, page.coversScreen == covering else { return nil }
                return page
            },
            set: { page in
                if page == nil, pages.current?.coversScreen == covering { closeOver() }
            })
    }

    @ViewBuilder private func over(_ page: ChatOver) -> some View {
        let name = messages.name(of: peer)
        switch page {
        case .camera:
            tools.media.camera.view(capture: { jpeg, _ in took(jpeg) }, cancel: closeOver)
        case .picker(let number):
            tools.media.picker.view { files in picked(files, picker: number) }
                .liveBarAbove()
        case .pictures(let batch):
            PictureConfirm(
                messages: messages, name: name, text: text, batch: batch, send: sendAttachments, close: closeOver)
        case .point(let place):
            mapPage(.choose(place), name: name)
        case .look(let look):
            mapPage(.look(look), name: name)
        case .choice(let kind, let all):
            ChoicePage(
                messages: messages, kind: kind, all: all, name: name, text: text, send: sendAttachments,
                close: closeOver)
        case .live:
            LiveStartSheet(live: tools.live, messages: messages, peer: peer, close: closeOver)
        case .image(let message):
            MessageImagePage(
                title: message.attachment.map {
                    MessageTexts.previewTitle($0, name: name, fromMe: message.fromMe)
                } ?? "",
                file: { await messages.file(message.id) }, close: closeOver)
        }
    }

    private static func kind(of page: ChatOver) -> OpenPages.Kind {
        page.onlyShows ? .look : .input
    }

    /// The pages over the conversation hand over to each other: a tapped notice would
    /// replace the conversation, and pictures taken or picked with it, in between.
    private func holdTap() {
        if pages.holdsTap {
            tapHold.take(openPages)
        } else {
            releaseTap()
        }
    }

    private func releaseTap() {
        tapHold.release()
    }

    private func mapPage(_ mode: MessageMapMode, name: String) -> some View {
        MessageMapPage(
            messages: messages, main: tools.map, name: name, mode: mode, text: text, perform: perform,
            send: sendAttachments, close: closeOver)
    }

    /// What was asked for is here: it opens, or waits until the page in front is gone.
    private func showLook() {
        guard let look = messages.showing else {
            if case .look? = pages.current { pages.close() }
            return
        }
        guard deleting == nil, !askingClear else {
            // A question stands there, over which nothing can open: a tap asks again.
            messages.showing = nil
            return
        }
        if pages.idle { pages.open(.look(look)) }
    }

    private func closeOver() {
        if case .look? = pages.current { messages.showing = nil }
        pages.close()
    }

    private func overDismissed() {
        pages.dismissed()
        if let way = wayOut {
            wayOut = nil
            leave(way)
        } else {
            showLook()
        }
    }
}

/// The controllers of the app that attachments need. Not observed here: the pages
/// observe what they show.
struct MessageTools {
    let map: MapController
    let media: MediaController
    let tracks: TracksController
    let plan: PlanController
    let sync: SyncController
    let live: LiveController
    let calls: CallController
}

/// A thin line between the messages and what is below them.
struct ChatLine: View {
    var body: some View {
        Rectangle()
            .fill(ZG.Color.line)
            .frame(height: 1)
    }
}

/// The input of a conversation: one to five lines, the return key breaks the line;
/// "Senden" stays locked while the core would not take the text.
private struct ChatComposer: View {
    @Binding var text: String
    let canSend: Bool
    /// Attachments are being sent.
    let attaching: Bool
    let add: (AttachmentMenu.Entry) -> Void
    let send: () -> Void

    var body: some View {
        HStack(alignment: .bottom, spacing: ZG.Space.s2) {
            AttachmentMenu(locked: attaching, add: add)
            TextField(MessageTexts.placeholder, text: $text, axis: .vertical)
                .lineLimit(1...5)
                .padding(.horizontal, 14)
                .padding(.vertical, ZG.Space.s2)
                .frame(minHeight: 44)
                .tileBackground(in: RoundedRectangle(cornerRadius: 18))
                .overlay(RoundedRectangle(cornerRadius: 18).stroke(ZG.Color.line, lineWidth: 1))
                .accessibilityIdentifier("messages-input")
            Button(MessageTexts.send, action: send)
                .buttonStyle(ZGButtonStyle(.primary))
                .disabled(!canSend)
                .accessibilityIdentifier("messages-send")
        }
        .padding(.horizontal, ZG.Space.s3)
        .padding(.vertical, ZG.Space.s2)
        .background(ZG.Color.surface)
        .overlay(alignment: .top) { ChatLine() }
    }
}

/// "+" beside the field: what can go with a message.
struct AttachmentMenu: View {
    enum Entry: String, CaseIterable {
        case camera, images, here, live, point, tour, route

        var title: String {
            switch self {
            case .camera: return MessageTexts.plusCamera
            case .images: return MessageTexts.plusImages
            case .here: return MessageTexts.plusHere
            case .live: return LiveTexts.title
            case .point: return MessageTexts.plusPoint
            case .tour: return MessageTexts.plusTour
            case .route: return MessageTexts.plusRoute
            }
        }

        var symbol: String {
            switch self {
            case .camera: return "camera"
            case .images: return "photo"
            case .here: return "location"
            case .live: return LiveSymbol.name
            case .point: return "mappin.and.ellipse"
            case .tour: return "figure.walk"
            case .route: return "arrow.triangle.turn.up.right.diamond"
            }
        }
    }

    let locked: Bool
    let add: (Entry) -> Void

    var body: some View {
        Menu {
            ForEach(Entry.allCases, id: \.self) { entry in
                Button {
                    add(entry)
                } label: {
                    Label(entry.title, systemImage: entry.symbol)
                }
                .accessibilityIdentifier("messages-plus-\(entry.rawValue)")
            }
        } label: {
            Image(systemName: "plus")
                .font(.body.weight(.semibold))
                .foregroundStyle(ZG.Color.accent)
                .frame(width: 44, height: 44)
                .background(ZG.Color.tile, in: Circle())
                .overlay(Circle().stroke(ZG.Color.line, lineWidth: 1))
                .contentShape(Circle())
        }
        // It opens upwards; the camera still stands on top.
        .menuOrder(.fixed)
        .disabled(locked)
        .opacity(locked ? 0.4 : 1)
        .accessibilityLabel(MessageTexts.plus)
        .accessibilityIdentifier("messages-plus")
    }
}

/// The messages of the open conversation by day. It opens at the end and follows
/// new content as `MessageTexts.follows` says; dragging it lets the keyboard go.
private struct ChatThread: View {
    @ObservedObject var messages: MessagesController
    let peer: String
    /// Whose photos and notes were asked for also over mobile data.
    let asked: Set<String>
    let waitsForWifi: Bool
    let actions: AttachmentActions
    let retry: (String) -> Void
    let remove: (String) -> Void
    let askDelete: (String) -> Void
    /// The end of the conversation is on the screen.
    @State private var atEnd = true
    /// The id of the last message as last seen, to tell new content from other changes.
    @State private var lastId: String?
    /// It went to the end once: coming back from a page over it, the place stays.
    @State private var opened = false

    private static let end = "chat-end"

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(spacing: 3) {
                    ForEach(days) { day in
                        dayView(day)
                    }
                    Color.clear
                        .frame(height: 1)
                        .id(Self.end)
                        .onAppear { atEnd = true }
                        .onDisappear { atEnd = false }
                }
                .padding(.horizontal, ZG.Space.s3)
                .padding(.bottom, ZG.Space.s2)
            }
            .scrollDismissesKeyboard(.interactively)
            .onAppear {
                guard !opened else { return }
                opened = true
                lastId = messages.messages(of: peer).last?.id
                proxy.scrollTo(Self.end, anchor: .bottom)
            }
            .onChange(of: messages.messages(of: peer)) { list in
                let last = list.last
                let lastChanged = last?.id != lastId
                lastId = last?.id
                let lastFromMe = last?.fromMe ?? false
                guard MessageTexts.follows(atEnd: atEnd, lastFromMe: lastFromMe, lastChanged: lastChanged) else {
                    return
                }
                // After the new rows are laid out.
                DispatchQueue.main.async {
                    withAnimation(.easeOut(duration: 0.2)) { proxy.scrollTo(Self.end, anchor: .bottom) }
                }
            }
        }
    }

    private var days: [NumberedDay] {
        NumberedDay.of(MessageTexts.days(messages.messages(of: peer), now: Date(), calendar: .current))
    }

    @ViewBuilder private func dayView(_ day: NumberedDay) -> some View {
        ChatDayLabel(label: day.label)
        ForEach(day.entries) { entry in
            if let note = LiveTexts.note(entry.message, name: messages.name(of: peer), calendar: .current) {
                noteView(note, entry, identifier: "message-live")
            } else if let note = CallTexts.note(entry.message, calendar: .current) {
                noteView(note, entry, identifier: "message-call")
            } else {
                MessageBubble(
                    message: entry.message,
                    number: entry.number,
                    time: MessageTexts.time(entry.message.sentAtMs, calendar: .current),
                    name: messages.name(of: peer),
                    wished: messages.wishes[entry.message.id] != nil,
                    waitsForWifi: waitsForWifi && !asked.contains(entry.message.id),
                    actions: actions,
                    retry: { retry(entry.message.id) },
                    remove: { remove(entry.message.id) },
                    askDelete: { askDelete(entry.message.id) })
            }
        }
    }

    private func noteView(_ text: String, _ entry: NumberedMessage, identifier: String) -> ChatNote {
        ChatNote(
            text: text,
            message: entry.message,
            number: entry.number,
            identifier: identifier,
            retry: { retry(entry.message.id) },
            remove: { remove(entry.message.id) },
            askDelete: { askDelete(entry.message.id) })
    }
}

/// That a live position begins or ends, or how a call ended: a quiet line in the middle, no
/// bubble. Below one's own that it waits, or that it was not sent.
private struct ChatNote: View {
    let text: String
    let message: MessageInfo
    let number: Int
    /// The start of its identifier; the number follows.
    let identifier: String
    let retry: () -> Void
    let remove: () -> Void
    let askDelete: () -> Void

    var body: some View {
        VStack(spacing: ZG.Space.s1) {
            line
            if message.unsent {
                UnsentState(message: message, number: number, retry: retry, remove: remove)
                    .padding(.bottom, ZG.Space.s1)
            }
        }
    }

    private var line: some View {
        Text(verbatim: text)
            .font(.caption)
            .monospacedDigit()
            .foregroundStyle(ZG.Color.muted)
            .multilineTextAlignment(.center)
            .frame(maxWidth: .infinity)
            .padding(.vertical, ZG.Space.s1)
            .contentShape(Rectangle())
            .contextMenu {
                Button(role: .destructive, action: askDelete) {
                    Label(MessageTexts.delete, systemImage: "trash")
                }
            }
            .accessibilityIdentifier("\(identifier)-\(number)")
    }
}

/// "Heute", "Gestern" or the date between two thin lines.
private struct ChatDayLabel: View {
    let label: String

    var body: some View {
        HStack(spacing: 10) {
            ChatLine()
            Text(label)
                .font(.caption.weight(.semibold))
                .foregroundStyle(ZG.Color.muted)
                .fixedSize()
            ChatLine()
        }
        .padding(.top, ZG.Space.s2)
        .padding(.bottom, ZG.Space.s1)
    }
}

private extension MessageInfo {
    var failed: Bool { fromMe && state == "failed" }
    var pending: Bool { fromMe && state == "pending" }
    var unsent: Bool { failed || pending }
}

/// Below an own message: that it waits, or that it was not sent, with the ways out.
private struct UnsentState: View {
    let message: MessageInfo
    let number: Int
    let retry: () -> Void
    let remove: () -> Void

    @ViewBuilder var body: some View {
        if message.failed {
            VStack(alignment: .trailing, spacing: 6) {
                HStack(spacing: ZG.Space.s1) {
                    Image(systemName: "exclamationmark.circle")
                        .accessibilityHidden(true)
                    Text(MessageTexts.failed(message.reason))
                }
                .font(.caption.weight(.semibold))
                .foregroundStyle(ZG.Color.danger)
                HStack(spacing: 6) {
                    Button(MessageTexts.retry, action: retry)
                        .buttonStyle(ZGButtonStyle(compact: true))
                        .accessibilityIdentifier("message-retry-\(number)")
                    Button(MessageTexts.remove, action: remove)
                        .buttonStyle(ZGButtonStyle(.danger, compact: true))
                        .accessibilityIdentifier("message-remove-\(number)")
                }
            }
        } else if message.pending {
            HStack(spacing: ZG.Space.s1) {
                Image(systemName: "clock")
                    .accessibilityHidden(true)
                Text(MessageTexts.pending)
            }
            .font(.caption2)
            .foregroundStyle(ZG.Color.muted)
            .padding(.horizontal, ZG.Space.s1)
        }
    }
}

/// One message: the bubble, and below it the time, that it waits, or that it was not
/// sent with the ways out. An attachment stands over the text. The text is shown as it
/// is: no Markdown, no links.
private struct MessageBubble: View {
    let message: MessageInfo
    let number: Int
    let time: String
    /// The other's name.
    let name: String
    let wished: Bool
    let waitsForWifi: Bool
    let actions: AttachmentActions
    let retry: () -> Void
    let remove: () -> Void
    let askDelete: () -> Void

    private var failed: Bool { message.failed }

    var body: some View {
        VStack(alignment: message.fromMe ? .trailing : .leading, spacing: ZG.Space.s1) {
            HStack(spacing: 0) {
                if message.fromMe { Spacer(minLength: 56) }
                bubble
                    // Before the space beside it, or a card gets only half of the width.
                    .layoutPriority(1)
                if !message.fromMe { Spacer(minLength: 56) }
            }
            below
        }
        .frame(maxWidth: .infinity, alignment: message.fromMe ? .trailing : .leading)
        .padding(.bottom, ZG.Space.s1)
    }

    @ViewBuilder private var bubble: some View {
        if message.attachment == nil {
            framed(words.padding(.horizontal, 12).padding(.vertical, 7))
                .accessibilityValue(message.state)
                .accessibilityIdentifier("message-\(number)")
        } else {
            framed(carrying.padding(2))
                // What is in it stays apart: the buttons, the picture, the text.
                .accessibilityElement(children: .contain)
                .accessibilityValue(message.state)
                .accessibilityIdentifier("message-\(number)")
        }
    }

    private var words: some View {
        Text(verbatim: message.text)
            .font(.body)
            .foregroundStyle(message.fromMe && !failed && message.attachment == nil ? ZG.Color.onAccent : ZG.Color.text)
            .fixedSize(horizontal: false, vertical: true)
    }

    /// The attachment and, if there is one, the text below it.
    private var carrying: some View {
        VStack(alignment: .leading, spacing: 0) {
            AttachmentContent(
                message: message, number: number, name: name, wished: wished, waitsForWifi: waitsForWifi,
                actions: actions, askDelete: askDelete)
            if !message.text.isEmpty {
                words
                    .padding(.horizontal, ZG.Space.s2)
                    .padding(.vertical, 6)
                    .frame(maxWidth: textWidth, alignment: .leading)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    /// The text is as wide as a card, or as the picture over it where words fit there.
    private var textWidth: CGFloat {
        guard case .image(let width, let height, _)? = message.attachment else { return AttachmentContent.cardWidth }
        return max(200, MessageTexts.imageBox(width: width, height: height).width)
    }

    /// The bubble around its content; a long press offers to delete it.
    private func framed<Content: View>(_ content: Content) -> some View {
        content
            .modifier(BubbleBackground(fromMe: message.fromMe, failed: failed, carries: message.attachment != nil))
            .contentShape(RoundedRectangle(cornerRadius: 18))
            .contextMenu {
                Button(role: .destructive, action: askDelete) {
                    Label(MessageTexts.delete, systemImage: "trash")
                }
            }
    }

    @ViewBuilder private var below: some View {
        if message.unsent {
            UnsentState(message: message, number: number, retry: retry, remove: remove)
        } else {
            Text(time)
                .font(.caption2)
                .monospacedDigit()
                .foregroundStyle(ZG.Color.muted)
                .padding(.horizontal, ZG.Space.s1)
            if message.fromMe, let uploading = MessageTexts.uploading(message, waitsForWifi: waitsForWifi) {
                Text(uploading)
                    .font(.caption2)
                    .foregroundStyle(ZG.Color.muted)
                    .padding(.horizontal, ZG.Space.s1)
            }
        }
    }
}

/// The fill of a bubble: one's own in the accent, the other's on a tile, one not sent
/// light with a dashed red edge. One's own around an attachment is only a light tint with a
/// thin edge in the accent, so that the narrow ring around the card stays quiet.
private struct BubbleBackground: ViewModifier {
    let fromMe: Bool
    let failed: Bool
    let carries: Bool

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: 18)
        if failed {
            content
                .background(ZG.Color.selected, in: shape)
                .overlay(shape.stroke(ZG.Color.danger, style: StrokeStyle(lineWidth: 1, dash: [4, 3])))
        } else if fromMe && carries {
            content
                .background(ZG.Color.selected, in: shape)
                .overlay(shape.stroke(ZG.Color.accent.opacity(0.4), lineWidth: 1))
        } else if fromMe {
            content.background(ZG.Color.accent, in: shape)
        } else {
            content.tileBackground(in: shape)
        }
    }
}
