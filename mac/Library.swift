import Foundation

struct Record: Sendable {
    let id: String
    let title: String
    let text: String
    let version: Int
}

struct LibraryCollection: Sendable {
    let id: String
    let title: String
    let version: Int
    let members: [String]
    let pinned: Bool
}

enum CollectionChange: Sendable {
    case rename(String)
    case pin(Bool)
    case membership(String, Bool)
}

actor Library {
    private let root: URL
    private var store: Store?
    private let decoder = JSONDecoder()

    init(root: URL) { self.root = root }

    func bootstrap() async throws -> [Record] {
        let samples = try seed()
        var ids: [String] = []
        var arguments: [String: Any] = ["kind": "note", "limit": 100]
        while true {
            let page: SearchPage = try query("search", arguments)
            ids.append(contentsOf: page.items.map(\.id))
            guard let cursor = page.next_cursor else { break }
            arguments["cursor"] = cursor
        }

        // Rust returns newest first; keep the study pair first, then creation order.
        let ordered = samples.filter(ids.contains) + ids.reversed().filter { !samples.contains($0) }
        if ordered.isEmpty { return [try await create(title: "Untitled", text: "")] }
        return try ordered.map { try readNote($0) }
    }

    func create(title: String, text: String) async throws -> Record {
        let created = try createNote(title: title, text: text, request: UUID().uuidString)
        return Record(id: created.id, title: title, text: text, version: created.version)
    }

    func save(_ record: Record, text: String) async throws -> Record {
        let note = try noteRevision(record.id)
        guard note.version == record.version else {
            throw BridgeError.Conflict(detail: "Note version is \(note.version); expected \(record.version).")
        }
        guard let blocks = note.blocks, blocks.count == 1, let block = blocks.first,
              note.next_offset == nil, block.parent_id == record.id else {
            throw BridgeError.Unsupported(detail: "This editor can save only single-block notes.")
        }
        let base: Revision = try query("read", ["id": block.id, "revision_id": block.revision_id])
        _ = try mutate(.update, request: UUID().uuidString, fields: [
            "action": "edit", "id": block.id, "text": text,
            "expected_version": base.version, "note_version": record.version,
        ])
        // The same Rust transaction advances both versions. A separate read here
        // could instead see an external writer's newer, unrelated revision.
        return Record(id: record.id, title: note.title ?? "Untitled", text: text, version: note.version + 1)
    }

    func rename(_ record: Record, to title: String) throws -> Record {
        let renamed = try mutate(.update, request: UUID().uuidString, fields: [
            "action": "edit", "id": record.id, "title": title, "expected_version": record.version,
        ])
        return Record(id: record.id, title: title, text: record.text, version: renamed.version)
    }

    func trash(_ record: Record) throws {
        _ = try mutate(.update, request: UUID().uuidString, fields: [
            "action": "trash", "id": record.id, "expected_version": record.version,
        ])
    }

    func read(_ id: String) async throws -> Record { try readNote(id) }

    func collections() throws -> [LibraryCollection] {
        var values: [LibraryCollection] = []
        var cursor: String?
        repeat {
            let page = try search("", kind: "collection", cursor: cursor)
            for item in page.items { values.append(try collection(item.id)) }
            cursor = page.cursor
        } while cursor != nil
        return values.sorted {
            if $0.pinned != $1.pinned { return $0.pinned }
            return $0.title.localizedStandardCompare($1.title) == .orderedAscending
        }
    }

    func createCollection(_ title: String) throws -> LibraryCollection {
        let result = try mutate(.create, request: UUID().uuidString, fields: ["kind": "collection", "title": title])
        return try collection(result.id)
    }

    func updateCollection(_ collection: LibraryCollection, _ change: CollectionChange) throws -> LibraryCollection {
        var fields: [String: Any] = ["action": "collection", "id": collection.id, "expected_version": collection.version]
        switch change {
        case .rename(let title):
            fields["op"] = "rename"
            fields["title"] = title
        case .pin(let enabled):
            fields["op"] = "pin"
            fields["enabled"] = enabled
        case .membership(let id, let enabled):
            fields["op"] = "membership"
            fields["object_id"] = id
            fields["enabled"] = enabled
        }
        _ = try mutate(.update, request: UUID().uuidString, fields: fields)
        return try self.collection(collection.id)
    }

    func trashCollection(_ collection: LibraryCollection) throws {
        _ = try mutate(.update, request: UUID().uuidString, fields: [
            "action": "trash", "id": collection.id, "expected_version": collection.version,
        ])
    }

    private func collection(_ id: String) throws -> LibraryCollection {
        struct State: Decodable {
            struct Metadata: Decodable {
                let members: [String]
                let pinned: Bool
            }
            let title: String
            let version: Int
            let metadata: Metadata
        }
        let state: State = try query("read", ["id": id])
        return LibraryCollection(id: id, title: state.title, version: state.version,
                                 members: state.metadata.members, pinned: state.metadata.pinned)
    }

    private struct Envelope<Result: Decodable>: Decodable { let result: Result }
    private struct Mutation: Decodable {
        let id: String
        let version: Int
        let source_revision: String?
    }
    private struct SearchPage: Decodable {
        struct Item: Decodable { let id: String }
        let items: [Item]
        let next_cursor: String?
    }
    private struct Revision: Decodable {
        struct Block: Decodable {
            let id: String
            let parent_id: String
            let revision_id: String
            let content: String
        }
        let kind: String
        let title: String?
        let version: Int
        let revision_id: String
        let blocks: [Block]?
        let next_offset: Int?
    }

    private func open() throws -> Store {
        if let store { return store }
        let files = FileManager.default
        try files.createDirectory(at: root, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let path = root.appendingPathComponent("library", isDirectory: true)
        let handle = try files.fileExists(atPath: path.appendingPathComponent("library.sqlite3").path)
            ? Store.open(path: path.path)
            : Store.`init`(path: path.path)
        store = handle
        return handle
    }

    private func json(_ fields: [String: Any]) throws -> String {
        String(decoding: try JSONSerialization.data(withJSONObject: fields), as: UTF8.self)
    }

    func query<Result: Decodable>(_ operation: String, _ arguments: [String: Any]) throws -> Result {
        let reply = try open().query(request: json(["operation": operation, "arguments": arguments]))
        return try decoder.decode(Envelope<Result>.self, from: Data(reply.utf8)).result
    }

    private func mutate(_ command: DesktopCommand, request: String, fields: [String: Any]) throws -> Mutation {
        var payload = fields
        payload["client_id"] = "sira-native-mac"
        payload["request_id"] = request
        let reply = try open().mutate(command: command, request: json(payload))
        return try decoder.decode(Mutation.self, from: Data(reply.utf8))
    }

    private func createNote(title: String, text: String, request: String) throws -> Mutation {
        try mutate(.create, request: request, fields: ["kind": "note", "title": title, "text": text])
    }

    private func noteRevision(_ id: String) throws -> Revision {
        let revision: Revision = try query("read", ["id": id, "limit": 100])
        guard revision.kind == "note" else { throw BridgeError.NotFound(detail: "Note not found.") }
        return revision
    }

    private func readNote(_ id: String) throws -> Record {
        let note = try noteRevision(id)
        var blocks = note.blocks ?? []
        var offset = note.next_offset
        while let next = offset {
            let page: Revision = try query("read", [
                "id": id, "revision_id": note.revision_id, "offset": next, "limit": 100,
            ])
            blocks.append(contentsOf: page.blocks ?? [])
            offset = page.next_offset
        }
        let text = blocks.lazy.map(\.content).joined(separator: "\n\n")
        return Record(id: id, title: note.title ?? "Untitled", text: text, version: note.version)
    }

    private func seed() throws -> [String] {
        // Fixed request IDs let Rust replay the original IDs, even after a partial seed.
        // Keep these payloads fixed for this seed version; replay rejects changed payloads.
        let note = try createNote(title: "Why does the old DNS address still work?", text: Self.dnsNote, request: "dns-v1-note")
        let quote = Self.dnsExcerpt
        let excerpt = try mutate(.create, request: "dns-v1-anchor", fields: [
            "kind": "source", "title": "DNS migration field guide", "text": quote,
            "selector": ["v": 1, "kind": "text", "start_byte": 0, "end_byte": quote.utf8.count, "quote": quote],
        ])
        guard let sourceRevision = excerpt.source_revision else {
            throw BridgeError.Corrupt(detail: "DNS example is missing its source revision.")
        }
        // Open an editable study copy beside the note; the anchored original stays intact.
        let studyCopy = try createNote(title: "Source excerpt · DNS migration field guide", text: quote, request: "dns-v1-study-copy")
        let predicate = "sira.phase0.consults"
        _ = try mutate(.create, request: "dns-v1-predicate", fields: [
            "kind": "predicate", "key": predicate, "label": "consults", "inverse_label": "consulted by",
            "subject_kind": "note", "target_kind": "note",
        ])
        _ = try mutate(.relate, request: "dns-v1-relation", fields: [
            "subject": note.id, "predicate": predicate, "target": studyCopy.id,
            "evidence": [["revision_id": sourceRevision, "excerpt_id": excerpt.id, "stance": "contextualizes"]],
        ])
        return [note.id, studyCopy.id]
    }

    private static let dnsExcerpt = """
    DNS migration field guide · demonstration source

    An authoritative server publishes the current record and its time to live (TTL). A recursive resolver that copied the previous answer can keep using that copy until its remaining TTL expires. Lowering the published TTL does not reach into caches and shorten copies that have already been stored.

    When moving a service, lower the TTL before the cutover and leave enough time for earlier copies to expire. Observe the authoritative answer and representative recursive resolvers separately. Keep the previous endpoint available through the expected cache tail where feasible, and monitor it directly: a successful lookup is not proof that a connection reached the new endpoint.
    """

    private static let dnsNote = """
    The short answer

    A DNS edit changes what an authoritative server says now. It does not recall answers that were handed out earlier, and it does not close connections already in use. So “the old address still works” is really two questions: who is still handing out that address, and why is a connection to it still succeeding?

    Start from an actual observation

    At 10:00 we changed the A record for www.example.test from 192.0.2.20 to 192.0.2.42. The new server responded when we reached it directly. At 10:05 a colleague's browser still loaded the site from the earlier endpoint. The visible page looked the same, so a screenshot alone could not tell us which server handled the request.

    I want four pieces of evidence: the query name and type, the machine or resolver asking, the remaining TTL reported with the answer, and an identifier from the actual HTTP response or server log. Write down times in one time zone. Do not compare measurements from different names or different networks as if they were the same experiment.

    1. Ask what was published

    Query the authoritative nameserver directly, without recursion, to establish what it serves for the exact name. If there are multiple authoritative servers, check more than one. Different answers there can point to an incomplete rollout or inconsistent zone state. That is not the same thing as a recursive cache remembering an earlier answer.

    dig @ns1.example.test www.example.test A +norecurse
    dig @ns2.example.test www.example.test A +norecurse

    These addresses and names are illustrative. When using real endpoints, record which authoritative server and resolver you queried so the experiment can be repeated.

    2. Ask what the recursive resolver remembers

    Suppose the old A record had a TTL of 3,600 seconds. A resolver queried it at 09:50 and saved the answer. That particular copy could remain usable until 10:50, even if the authoritative record changed at 10:00. A resolver that first queried at 10:01 would see the new record instead. Both answers can be ordinary DNS behavior at 10:05.

    A countdown is a clue, not a guarantee. A different server behind the same resolver address might have a different cached copy. Some resolvers can serve stale answers when a refresh fails. Note the returned TTL on repeated queries and check whether it is generally falling; then inspect the published value and the resolver's policy before drawing conclusions.

    3. Check how the client connected

    The browser may reuse a connection to the old endpoint without resolving the name again. It may use a different resolver from the shell. A proxy or VPN may do the lookup remotely. An IPv6 answer may lead elsewhere even when the IPv4 answer is correct. Check A and AAAA independently, and follow each alias in a CNAME chain: each record set has its own TTL.

    A controlled request with a chosen address, while retaining the expected hostname and TLS verification, separates name resolution from endpoint behavior. Once both endpoints can answer, check which one actually handled the request. The old IP continuing to respond is not a DNS error; it may be the migration plan working as intended.

    4. Interpret the measurements

    If the authoritative servers agree and the old answer is isolated to one recursive resolver, wait for that cached copy to expire and repeat the measurement. If authoritative answers differ, investigate the publishing path. If the resolver and a fresh process both see the new IP but an already-open browser still hits the old one, investigate client-side caching, connection reuse, or a different route to the service.

    The key diagnostic distinction is between a cached name-to-address answer and traffic arriving at an address. Track each independently. A change can be fully published while live requests still arrive at the former server, and stale answers can be observed even when the former server is already unavailable.

    5. Plan the next cutover

    Lower the TTL well before the change, then wait out the earlier TTL. Lowering it at the same time as the move leaves already-cached copies untouched. Bring the new endpoint up before publishing its address. Keep the old endpoint able to serve requests for a monitored overlap window. Plan for stateful traffic, certificates and writes, not just lookups. After the cutover, return to a TTL that fits the normal update rate and cache load.

    What I would record next time

    • Before: current authoritative answers, TTLs, expected endpoints and rollback owner.
    • During: timestamps, answers from representative resolvers, and traffic to each endpoint.
    • After: when the old answer stopped appearing, when traffic dropped, and what was still unexplained.

    Open the DNS migration field guide excerpt beside this note. It describes the cache lifetime rule; the timeline above is my worked example of how that rule can explain, but does not by itself prove, what happened.
    """
}
