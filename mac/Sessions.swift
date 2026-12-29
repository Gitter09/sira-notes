import AppKit

@MainActor
final class Sessions {
    private struct Base: Codable {
        let id: String
        let title: String
        let text: String
        let version: Int

        init(_ record: Record) {
            id = record.id
            title = record.title
            text = record.text
            version = record.version
        }

        var record: Record { Record(id: id, title: title, text: text, version: version) }
    }

    private struct Body: Codable {
        let text: String
        let rtf: Data?
        let labelRanges: [NSRange]
    }

    private struct Draft: Codable {
        let source: String
        let base: Base
        let body: Body
        let attempting: String?
    }

    private struct RichText: Codable {
        let version: Int
        let body: Body
    }

    private enum RecoveryError: LocalizedError {
        case incompatibleRichText

        var errorDescription: String? { "Rich text does not match the note's plain text." }
    }

    @MainActor
    private final class Note {
        var key: String
        let storage: NSTextStorage
        let undo = UndoManager()
        var source: Record?
        var base: Record
        var generation = 0
        var dirty = false
        // Kept in the journal while Rust may have committed but Swift has not acknowledged it.
        var attempting: String?

        init(_ record: Record, content: NSAttributedString) {
            key = record.id
            source = record
            base = record
            storage = NSTextStorage(attributedString: content)
        }
    }

    let library: Library
    private let directory: URL
    private var notes: [String: Note] = [:]
    private(set) var ids: [String] = []
    private var debounce: Task<Void, Never>?
    private var running: Task<Bool, Never>?
    private var errors: [String: String] = [:]
    private var notice = ""
    var status: (String) -> Void = { _ in } { didSet { report() } }

    init(root: URL, library: Library) {
        self.library = library
        directory = root.appendingPathComponent("editor-state", isDirectory: true)
    }

    func load(_ records: [Record]) {
        for record in records { install(record) }
        do {
            try prepareDirectory()
            for url in try FileManager.default.contentsOfDirectory(at: directory, includingPropertiesForKeys: nil)
                where url.pathExtension == "draft" {
                do { try restoreDraft(at: url) }
                catch { errors[url.lastPathComponent] = "Could not restore a recovery draft: \(error.localizedDescription)" }
            }
        } catch {
            errors["editor-state"] = "Could not open editor recovery storage: \(error.localizedDescription)"
        }
        report()
        if notes.values.contains(where: \.dirty) { schedule() }
    }

    func title(_ id: String) -> String { notes[id]?.source?.title ?? notes[id]?.base.title ?? "Missing Note" }
    func storage(_ id: String) -> NSTextStorage { notes[id]!.storage }
    func undo(_ id: String) -> UndoManager { notes[id]!.undo }

    func changed(_ id: String) {
        let note = notes[id]!
        note.generation += 1
        note.dirty = true
        do { try journal(note.key, note, body: capture(note.storage)) }
        catch { fail(note.key, note, error) }
        schedule()
    }

    func flush() async -> Bool {
        while true {
            debounce?.cancel()
            debounce = nil
            guard await start().value else { return false }
            if !notes.values.contains(where: \.dirty) { return true }
        }
    }

    func create() async throws -> String {
        let record = try await library.create(title: "Untitled", text: "")
        install(record)
        return record.id
    }

    func acceptInboxNote(_ record: Record) throws {
        guard let note = notes[record.id] else {
            install(record)
            return
        }
        // Never replace a draft made in a different window during the Rust write.
        guard !note.dirty, note.base.version < record.version else { return }
        let old = note.storage.string
        if record.text.utf8.starts(with: old.utf8) {
            note.storage.append(plain((record.text as NSString).substring(from: note.storage.length)))
        } else {
            note.storage.setAttributedString(plain(record.text))
        }
        note.undo.removeAllActions()
        note.base = record
        note.source = record
        try write(RichText(version: record.version, body: capture(note.storage)), to: file(record.id, "rich"))
    }

    func trash(_ id: String) async throws {
        guard await flush(), let note = notes[id], !note.dirty, let source = note.source else {
            throw BridgeError.Conflict(detail: "Save pending edits before deleting this note.")
        }
        if ids.count == 1 { _ = try await create() }
        try await library.trash(source)
        // An edit from another window must go through normal deleted-note recovery.
        guard !note.dirty else {
            throw BridgeError.Conflict(detail: "Note moved to Trash. New edits are being recovered separately.")
        }
        notes[id] = nil
        ids.removeAll { $0 == id }
        errors[id] = nil
    }

    func rename(_ id: String, to title: String) async throws {
        guard let note = notes[id], let original = note.source else {
            throw BridgeError.NotFound(detail: "Note not found.")
        }
        repeat {
            guard await flush() else {
                throw BridgeError.Conflict(detail: "Save pending changes before renaming this note.")
            }
        } while running != nil || notes.values.contains(where: \.dirty)
        guard let base = note.source, sameText(original.title, base.title) else {
            throw BridgeError.Conflict(detail: "The note title changed before it could be renamed.")
        }
        guard !sameText(base.title, title) else { return }

        let url = file(id, "rich")
        let rich: RichText?
        do { rich = try read(RichText.self, from: url) }
        catch let error as CocoaError where error.code == .fileReadNoSuchFile { rich = nil }

        let task = Task {
            let renamed = try await library.rename(base, to: title)
            note.source = renamed
            note.base = renamed

            if note.dirty { try journal(id, note, body: capture(note.storage)) }
            // Carry forward the committed formatting, not edits made while awaiting Rust.
            if let rich, rich.version == base.version, sameText(rich.body.text, base.text) {
                try write(RichText(version: renamed.version, body: rich.body), to: url)
            }
        }
        // Keep the autosave worker out until both the Rust and local revisions are updated.
        running = Task {
            _ = await task.result
            running = nil
            if notes.values.contains(where: \.dirty) { schedule() }
            return true
        }
        try await task.value
    }

    private func schedule() {
        debounce?.cancel()
        debounce = Task { [weak self] in
            do { try await Task.sleep(for: .milliseconds(400)) }
            catch { return }
            guard let self else { return }
            self.debounce = nil
            _ = await self.start().value
        }
    }

    private func start() -> Task<Bool, Never> {
        if let running { return running }
        let task = Task {
            var failed: Set<String> = []
            while let id = ids.first(where: { notes[$0]!.dirty && !failed.contains($0) }) {
                let note = notes[id]!
                do { try await save(id, note) }
                catch {
                    failed.insert(id)
                    fail(id, note, error)
                }
            }
            running = nil
            return failed.isEmpty
        }
        running = task
        return task
    }

    private func save(_ id: String, _ note: Note) async throws {
        let generation = note.generation
        let body = try capture(note.storage)
        try journal(id, note, body: body)

        do {
            if let attempting = note.attempting {
                let current = try await library.read(note.base.id)
                if isCommit(current, of: note.base, text: attempting) {
                    note.base = current
                } else if current.version != note.base.version {
                    throw BridgeError.Conflict(detail: "The note changed outside this editor.")
                }
                note.attempting = nil
            }
            if sameText(body.text, note.base.text) {
                // Formatting alone must not bind a sidecar to an obsolete revision.
                let current = try await library.read(note.base.id)
                guard current.version == note.base.version else {
                    throw BridgeError.Conflict(detail: "The note changed outside this editor.")
                }
            } else {
                note.attempting = body.text
                let latest = generation == note.generation ? body : try capture(note.storage)
                try journal(id, note, body: latest)
                note.base = try await library.save(note.base, text: body.text)
                note.attempting = nil
            }
        } catch BridgeError.Conflict {
            try await recover(id, note)
            return
        } catch BridgeError.NotFound {
            try await recover(id, note)
            return
        }

        if note.generation != generation {
            try journal(id, note, body: capture(note.storage))
            return
        }
        try write(RichText(version: note.base.version, body: body), to: file(note.base.id, "rich"))
        try FileManager.default.removeItem(at: file(id, "draft"))
        note.dirty = false
        errors[id] = nil

        if note.base.id != id {
            let recovered = note.base
            if let source = note.source {
                install(recovered, content: note.storage)
                // The old views stay attached to the old storage, now showing Rust's version.
                let content = savedContent(source)
                note.storage.setAttributedString(content)
                note.undo.removeAllActions()
                note.base = source
            } else {
                ids.removeAll { $0 == id }
                if !ids.contains(recovered.id) { ids.append(recovered.id) }
                notes[recovered.id] = note
                note.key = recovered.id
                note.source = recovered
            }
            notice = "External edit preserved. Your changes are in “\(recovered.title)”."
        } else {
            note.source = note.base
        }
        report()
    }

    private func recover(_ id: String, _ note: Note) async throws {
        do { note.source = try await library.read(id) }
        catch BridgeError.NotFound { note.source = nil }
        let generation = note.generation
        let body = try capture(note.storage)
        try journal(id, note, body: body)
        let title = note.source?.title ?? note.base.title
        let recovered = try await library.create(title: "Recovered — \(title)", text: body.text)
        note.base = recovered
        note.attempting = nil
        let latest = generation == note.generation ? body : try capture(note.storage)
        try journal(id, note, body: latest)
    }

    private func restoreDraft(at url: URL) throws {
        let draft = try read(Draft.self, from: url)
        let base = draft.base.record
        let note: Note
        if let existing = notes[draft.source] {
            note = existing
        } else {
            note = Note(base, content: plain(base.text))
            note.source = nil
            notes[draft.source] = note
            ids.append(draft.source)
        }
        let current = notes[base.id]?.source
        if base.id != draft.source {
            // The recovery copy is not independently editable until the journal is finished.
            ids.removeAll { $0 == base.id }
            notes[base.id] = nil
        }
        note.key = draft.source
        note.base = base
        note.attempting = draft.attempting
        if let current, let attempting = draft.attempting, isCommit(current, of: base, text: attempting) {
            note.base = current
            note.attempting = nil
        }
        do { note.storage.setAttributedString(try unpack(draft.body)) }
        catch {
            note.storage.setAttributedString(plain(draft.body.text))
            notice = "Recovered plain text for “\(title(draft.source))”; its rich formatting could not be read."
        }
        note.dirty = true
    }

    private func install(_ record: Record, content: NSAttributedString? = nil) {
        if notes[record.id] == nil { ids.append(record.id) }
        notes[record.id] = Note(record, content: content ?? savedContent(record))
    }

    private func savedContent(_ record: Record) -> NSAttributedString {
        let url = file(record.id, "rich")
        do {
            let rich = try read(RichText.self, from: url)
            if rich.version == record.version && sameText(rich.body.text, record.text) {
                return try unpack(rich.body)
            }
        } catch let error as CocoaError where error.code == .fileReadNoSuchFile {
            // Plain notes have no rich-text sidecar.
        } catch {
            notice = "Could not read formatting for “\(record.title)”: \(error.localizedDescription)"
        }
        return plain(record.text)
    }

    private func sameText(_ lhs: String, _ rhs: String) -> Bool { lhs.utf8.elementsEqual(rhs.utf8) }

    private func isCommit(_ current: Record, of base: Record, text: String) -> Bool {
        current.version > base.version && current.version - 1 == base.version && sameText(current.text, text)
    }

    private func plain(_ text: String) -> NSAttributedString {
        NSAttributedString(string: text, attributes: [
            .font: NSFont(name: "Georgia", size: 18) ?? NSFont.systemFont(ofSize: 18),
            .foregroundColor: NSColor.labelColor,
        ])
    }

    private func capture(_ storage: NSTextStorage) throws -> Body {
        let range = NSRange(location: 0, length: storage.length)
        guard range.length > 0 else { return Body(text: "", rtf: nil, labelRanges: []) }
        var labels: [NSRange] = []
        storage.enumerateAttribute(.foregroundColor, in: range) { color, range, _ in
            if color == nil || (color as? NSColor) == .labelColor { labels.append(range) }
        }
        let rtf = try storage.data(from: range, documentAttributes: [.documentType: NSAttributedString.DocumentType.rtf])
        return Body(text: storage.string, rtf: rtf, labelRanges: labels)
    }

    private func unpack(_ body: Body) throws -> NSAttributedString {
        guard let rtf = body.rtf else { return plain(body.text) }
        let document = try NSMutableAttributedString(
            data: rtf, options: [.documentType: NSAttributedString.DocumentType.rtf], documentAttributes: nil
        )
        guard sameText(document.string, body.text) else { throw RecoveryError.incompatibleRichText }
        for range in body.labelRanges {
            guard range.location >= 0, range.location <= document.length,
                  range.length >= 0, range.length <= document.length - range.location else { continue }
            document.addAttribute(.foregroundColor, value: NSColor.labelColor, range: range)
        }
        return document
    }

    private func journal(_ id: String, _ note: Note, body: Body) throws {
        try write(Draft(source: id, base: Base(note.base), body: body, attempting: note.attempting), to: file(id, "draft"))
        errors["editor-state"] = nil
    }

    private func file(_ id: String, _ kind: String) -> URL {
        let key = id.utf8.map { String(format: "%02x", $0) }.joined()
        return directory.appendingPathComponent(key).appendingPathExtension(kind)
    }

    private func prepareDirectory() throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    }

    private func read<T: Decodable>(_ type: T.Type, from url: URL) throws -> T {
        try PropertyListDecoder().decode(type, from: Data(contentsOf: url))
    }

    private func write<T: Encodable>(_ value: T, to url: URL) throws {
        try prepareDirectory()
        try PropertyListEncoder().encode(value).write(to: url, options: .atomic)
    }

    private func fail(_ id: String, _ note: Note, _ error: Error) {
        errors[id] = "Could not save “\(note.source?.title ?? note.base.title)”: \(error.localizedDescription) Choose Save to retry."
        report()
    }

    private func report() { status(errors.sorted { $0.key < $1.key }.first?.value ?? notice) }
}
