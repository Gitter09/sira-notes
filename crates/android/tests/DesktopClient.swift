import Foundation

// Run with scripts/build-mac.sh. No app, network service or live library needed.
@main struct DesktopClientTest {
    static func main() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let library = try Store.`init`(path: root.path)
        let note = try library.mutate(command: .create, request: #"{"client_id":"swift","request_id":"note","kind":"note","title":"Library","text":"Local first"}"#)
        let board = try library.mutate(command: .create, request: #"{"client_id":"swift","request_id":"board","kind":"board","title":"Study"}"#)
        struct Saved: Decodable { let id: String }
        let decoder = JSONDecoder()
        let id = try decoder.decode(Saved.self, from: Data(note.utf8)).id
        let boardId = try decoder.decode(Saved.self, from: Data(board.utf8)).id
        let edit = #"{"client_id":"swift","request_id":"place","action":"board","op":"place","id":"\#(boardId)","expected_version":1,"object_id":"\#(id)","x":25,"y":10}"#
        _ = try library.mutate(command: .update, request: edit)
        let reopened = try Store.open(path: root.path)
        let snapshot = try reopened.query(request: #"{"operation":"read","arguments":{"id":"\#(boardId)"}}"#)
        struct Placement: Decodable { let resolved_id: String; let title: String }
        struct Board: Decodable { let placements: [Placement] }
        struct Reply: Decodable { let sequence: Int; let result: Board }
        let reply = try decoder.decode(Reply.self, from: Data(snapshot.utf8))
        precondition(reply.sequence == 3 && reply.result.placements.count == 1)
        precondition(reply.result.placements[0].resolved_id == id && reply.result.placements[0].title == "Library")
        print("Swift: saved note and board, reopened placement at sequence 3")

        let manifest = try String(contentsOfFile: "fixtures/capture-v1.json", encoding: .utf8)
        _ = try library.saveCapture(manifestJson: manifest, stagedFiles: [], requestId: "swift-inbox")
        let corrected = try library.correctCapture(expectedJson: manifest,
            metadataJson: #"{"comment":"Reviewed on phone"}"#, requestId: "swift-correction")
        let captures = try inboxPage(root: root.path, archived: false, offset: 0)
        guard let capture = captures.first else { fatalError("Missing capture") }
        precondition(capture.id == corrected && capture.text == "Reviewed on phone")
        let history = try library.historyPage(destination: nil, mirror: nil, filter: .pending,
                                              before: nil, captureId: corrected)
        precondition(history.rows.count == 1 && history.rows[0].archived == nil && !history.rows[0].processed)
        let linked = try inboxProcess(root: root.path, id: capture.id, text: "Reviewed",
                                      title: "From Inbox", noteId: nil, sourceId: nil)
        let appended = try inboxProcess(root: root.path, id: capture.id, text: "More context",
                                        title: "", noteId: id, sourceId: nil)
        precondition(appended == id && linked != id)
        let updated = try library.query(request: #"{"operation":"read","arguments":{"id":"\#(id)"}}"#)
        precondition(updated.contains("Local first") && updated.contains("More context"))
        for archived in [true, false] {
            try inboxArchive(root: root.path, id: capture.id, archived: archived)
            let items = try inboxPage(root: root.path, archived: archived, offset: 0)
            precondition(items.first?.id == capture.id)
        }
        print("Swift: linked, appended, archived and restored a capture")

        let mirror = try LibraryMirror.open(
            path: root.appendingPathComponent("offline").path,
            libraryId: "01950000-0000-7000-8000-000000000001")
        let shelf: ShelfPage = try mirror.shelf(text: "", kind: nil, cursor: "expired", collectionId: nil)
        precondition(shelf.rows.isEmpty && shelf.next == nil && shelf.refreshedAt == nil && shelf.restarted)
        do {
            let _: ReadingPage = try mirror.readPage(id: id, revision: nil, offset: 0)
            fatalError("An empty mirror must not read the desktop library")
        } catch BridgeError.NotFound {
            print("Swift: typed offline shelf restarts and missing reads use the bridge error")
        }
    }
}
