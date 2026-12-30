import SwiftUI
import AVKit
import Vision

// Command Line Tools ships the State property wrapper without the SwiftUI macro plugin.
typealias ViewState<Value> = SwiftUI.State<Value>

extension Notification.Name {
    static let refreshInbox = Notification.Name("Sira.refreshInbox")
}

private func recognize(_ url: URL) async throws -> String {
    try await Task.detached(priority: .userInitiated) {
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        try VNImageRequestHandler(url: url).perform([request])
        return (request.results ?? []).compactMap { $0.topCandidates(1).first?.string }.joined(separator: "\n")
    }.value
}

extension Library {
    func captures(root: String, archived: Bool, offset: UInt32) throws -> [InboxItem] {
        try inboxPage(root: root, archived: archived, offset: offset)
    }

    func archive(root: String, id: String, archived: Bool) throws {
        try inboxArchive(root: root, id: id, archived: archived)
    }

    func process(root: String, id: String, text: String, title: String, note: String?, source: String?) throws -> String {
        try inboxProcess(root: root, id: id, text: text, title: title, noteId: note, sourceId: source)
    }

    func attachments(root: String, id: String) throws -> [Attachment] {
        try inboxMedia(root: root, id: id).map { asset in
            Attachment(url: URL(fileURLWithPath: asset.path), audio: asset.mediaType.hasPrefix("audio/"))
        }
    }
}

struct Attachment: Sendable {
    let url: URL
    let audio: Bool
}

private struct AudioControls: NSViewRepresentable {
    let url: URL
    func makeNSView(context: Context) -> AVPlayerView {
        let view = AVPlayerView()
        view.controlsStyle = .inline
        view.player = AVPlayer(url: url)
        return view
    }
    func updateNSView(_ view: AVPlayerView, context: Context) {}
    static func dismantleNSView(_ view: AVPlayerView, coordinator: ()) { view.player?.pause() }
}

@MainActor struct InboxView: View {
    let root: String
    let sessions: Sessions
    let open: (String) -> Void
    @ViewState private var items: [InboxItem] = []
    @ViewState private var selection: String?
    @ViewState private var archived = false
    @ViewState private var more = false
    @ViewState private var loading = false
    @ViewState private var error: String?
    @ViewState private var refreshPending = false
    @ViewState private var sheet: Sheet?
    @ViewState private var showingSheet = false
    @ViewState private var reviewing = false

    private enum Sheet {
        case devices
        case compose(InboxItem)
    }

    var body: some View {
        GeometryReader { geometry in
            let narrow = geometry.size.width < 520
            HStack(spacing: 0) {
                if !narrow || !reviewing {
                    queue(narrow: narrow)
                }
                if !narrow { Divider() }
                if !narrow || reviewing {
                    review(narrow: narrow)
                }
            }
        }.disabled(loading || sheet != nil)
        .task {
            refreshPending = true
            await run()
        }
        .onReceive(NotificationCenter.default.publisher(for: .refreshInbox)) { _ in requestRefresh() }
        .sheet(isPresented: $showingSheet, onDismiss: {
            sheet = nil
            requestRefresh()
        }) {
            switch sheet {
            case .devices?: ReceivingView(root: root)
            case let .compose(item)?: CaptureNote(root: root, sessions: sessions, item: item, open: open)
            case nil: EmptyView()
            }
        }
    }

    private func present(_ content: Sheet) {
        guard !loading, sheet == nil else { return }
        sheet = content
        showingSheet = true
    }

    private func queue(narrow: Bool) -> some View {
            VStack(spacing: 0) {
                Picker("Captures", selection: Binding(get: { archived }, set: { mode in
                    guard mode != archived else { return }
                    Task { await run { await loadPage(archived: mode) } }
                })) {
                    Text("Inbox").tag(false)
                    Text("Archive").tag(true)
                }.labelsHidden().pickerStyle(.segmented).padding(12)
                if narrow { errorMessage }
                List(selection: $selection) {
                    ForEach(items, id: \.id) { item in
                        VStack(alignment: .leading, spacing: 4) {
                            Text(item.title).fontWeight(.medium).lineLimit(2)
                            Text("\(item.created.prefix(10))  ·  \(item.kind)").font(.caption).foregroundStyle(.secondary)
                        }.padding(.vertical, 4).frame(maxWidth: .infinity, alignment: .leading)
                            .contentShape(Rectangle()).tag(item.id)
                            .onTapGesture { selection = item.id; reviewing = narrow }
                    }
                    if more { Button("Load More") { Task { await run { await loadPage(archived: archived, append: true) } } } }
                }.listStyle(.sidebar)
                Divider()
                HStack {
                    Button { present(.devices) } label: { Label("Devices", systemImage: "iphone") }
                        .help("Pair a device or receive captures")
                    Spacer()
                    Button { requestRefresh() } label: { Image(systemName: "arrow.clockwise") }
                        .help("Refresh captures").accessibilityLabel("Refresh captures")
                }.buttonStyle(.borderless).padding(14)
            }.frame(maxWidth: narrow ? .infinity : 238).background(.bar)
    }

    private func review(narrow: Bool) -> some View {
            VStack(spacing: 0) {
                if narrow {
                    Button("Captures", systemImage: "chevron.left") { reviewing = false }
                        .buttonStyle(.borderless).padding(8).frame(maxWidth: .infinity, alignment: .leading)
                }
                errorMessage
                if let item = items.first(where: { $0.id == selection }) {
                    CaptureOriginal(root: root, library: sessions.library, item: item).id(item.id)
                    Divider()
                    HStack {
                        Button(archived ? "Restore" : "Archive", systemImage: archived ? "tray" : "archivebox") {
                            Task { await run { await archive(item) } }
                        }
                        Spacer()
                        Button("Write Note…") { present(.compose(item)) }.keyboardShortcut(.return, modifiers: .command)
                            .buttonStyle(.borderedProminent)
                    }.padding(16)
                } else if loading { ProgressView() }
                else { ContentUnavailableView(items.isEmpty ? (archived ? "No archived captures" : "Inbox empty") : "Select a capture", systemImage: "tray") }
            }.frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    @ViewBuilder private var errorMessage: some View {
        if let error { Text(error).foregroundStyle(.red).textSelection(.enabled).padding() }
    }

    private func requestRefresh() {
        refreshPending = true
        if !loading, sheet == nil { Task { await run() } }
    }

    private func run(_ operation: (() async -> Void)? = nil) async {
        guard !loading, sheet == nil, operation != nil || refreshPending else { return }
        loading = true
        defer { loading = false }
        await operation?()
        while refreshPending && !Task.isCancelled {
            refreshPending = false
            await loadPage(archived: archived)
        }
    }

    private func archive(_ item: InboxItem) async {
        do {
            try await sessions.library.archive(root: root, id: item.id, archived: !archived)
            await loadPage(archived: archived)
        } catch { self.error = String(describing: error) }
    }

    private func loadPage(archived mode: Bool, append: Bool = false) async {
        do {
            let page = try await sessions.library.captures(root: root, archived: mode, offset: append ? UInt32(items.count) : 0)
            guard !Task.isCancelled else { return }
            if append {
                let known = Set(items.map(\.id))
                items += page.filter { !known.contains($0.id) }
            } else {
                items = page
            }
            archived = mode
            more = page.count == 50
            if !items.contains(where: { $0.id == selection }) {
                if selection != nil { reviewing = false }
                selection = items.first?.id
            }
            error = nil
        } catch {
            if !Task.isCancelled { self.error = String(describing: error) }
        }
    }
}

private struct CaptureOriginal: View {
    let root: String
    let library: Library
    let item: InboxItem
    @ViewState private var media: [Attachment] = []
    @ViewState private var error: String?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                if let date = try? Date(item.created, strategy: .iso8601) {
                    Text(date.formatted(date: .abbreviated, time: .shortened)).font(.caption).foregroundStyle(.secondary)
                } else {
                    Text(item.created).font(.caption).foregroundStyle(.secondary)
                }
                Text(item.title).font(.title2.weight(.semibold))
                if let passage = item.passage {
                    Text(passage).font(.custom("Georgia", size: 17)).textSelection(.enabled)
                }
                ForEach(media.indices, id: \.self) { index in
                    let asset = media[index]
                    if asset.audio { AudioControls(url: asset.url).frame(height: 52) }
                    else if let image = NSImage(contentsOf: asset.url) {
                        Image(nsImage: image).resizable().scaledToFit().accessibilityLabel("Original image")
                    } else { Text("Cannot display this image.") }
                }
                if let error { Text(error).foregroundStyle(.red) }
                if !item.text.isEmpty && item.text != item.title { Text(item.text).font(.custom("Georgia", size: 17)) }
                if !item.extracted.isEmpty {
                    Divider()
                    Text("Extracted text").font(.headline)
                    Text(item.extracted).font(.custom("Georgia", size: 17))
                }
            }.textSelection(.enabled).frame(maxWidth: 660, alignment: .leading).padding(28)
                .frame(maxWidth: .infinity, alignment: .topLeading)
        }.task {
            do { media = try await library.attachments(root: root, id: item.id) }
            catch { self.error = String(describing: error) }
        }
    }
}

@MainActor private struct CaptureNote: View {
    let root: String
    let sessions: Sessions
    let item: InboxItem
    let open: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @ViewState private var title = ""
    @ViewState private var text = ""
    @ViewState private var note: String?
    @ViewState private var source: String?
    @ViewState private var sources: [Hit] = []
    @ViewState private var saving = false
    @ViewState private var saved: String?
    @ViewState private var error: String?

    var body: some View {
        HStack(spacing: 0) {
            CaptureOriginal(root: root, library: sessions.library, item: item)
                .frame(minWidth: 280, idealWidth: 360, maxWidth: 440)
            Divider()
            form
        }.frame(minWidth: 660, idealWidth: 850, minHeight: 440, idealHeight: 540)
            .interactiveDismissDisabled()
    }

    @ViewState private var extracting = false

    private var form: some View {
        VStack(alignment: .leading, spacing: 14) {
            Picker("Destination", selection: $note) {
                Text("New linked note").tag(nil as String?)
                Divider()
                ForEach(sessions.ids, id: \.self) { id in Text(sessions.title(id)).tag(Optional(id)) }
            }
            if note == nil { TextField("Note title", text: $title) }
            Picker("Source", selection: $source) {
                Text("None").tag(nil as String?)
                ForEach(sources, id: \.id) { hit in Text(hit.title).tag(Optional(hit.id)) }
            }
            if item.kind == "image" {
                Button(extracting ? "Reading Images…" : "Insert Text from Images") {
                    Task { await extract() }
                }.disabled(extracting)
            }
            TextEditor(text: $text).font(.custom("Georgia", size: 16)).accessibilityLabel("Reviewed text")
                .padding(8).background(.background, in: RoundedRectangle(cornerRadius: 8))
            if let error { Text(error).foregroundStyle(.red).textSelection(.enabled) }
            HStack {
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Spacer()
                Button(saved != nil ? "Reload Saved Note" : note == nil ? "Create Linked Note" : "Append to Note") {
                    Task { await save() }
                }.keyboardShortcut(.defaultAction).disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }.padding(22).frame(minWidth: 360, maxWidth: 540).disabled(saving || extracting)
        .task {
            title = item.title
            text = item.extracted.isEmpty ? item.text : item.extracted
            do {
                var cursor: String?
                repeat {
                    let page = try await sessions.library.search("", kind: "source", cursor: cursor)
                    sources += page.items
                    cursor = page.cursor
                } while cursor != nil && !Task.isCancelled
            } catch { self.error = String(describing: error) }
        }
    }

    private func extract() async {
        extracting = true
        defer { extracting = false }
        error = nil
        do {
            let media = try await sessions.library.attachments(root: root, id: item.id)
            var passages: [String] = []
            for image in media where !image.audio {
                let result = try await recognize(image.url)
                if !result.isEmpty { passages.append(result) }
            }
            if passages.isEmpty { error = "No text found in these images."; return }
            text = ([text] + passages).filter { !$0.isEmpty }.joined(separator: "\n\n")
        } catch { self.error = error.localizedDescription }
    }

    private func save() async {
        guard !saving else { return }
        saving = true
        defer { saving = false }
        do {
            if saved == nil {
                guard await sessions.flush() else { error = "Save pending note changes first."; return }
                saved = try await sessions.library.process(root: root, id: item.id, text: text, title: title, note: note, source: source)
            }
            guard let saved else { return }
            try sessions.acceptInboxNote(await sessions.library.read(saved))
            dismiss()
            open(saved)
        } catch { self.error = (saved == nil ? "" : "Note saved. Could not refresh: ") + String(describing: error) }
    }
}
