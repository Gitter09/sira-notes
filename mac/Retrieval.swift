import Foundation

struct Hit: Codable, Equatable, Sendable {
    var id: String
    var title: String
    var kind: String
    var detail: String
    var revision: String? = nil
}

struct HitPage: Sendable {
    let items: [Hit]
    let cursor: String?
}

struct Reading: Sendable {
    let title: String
    let text: String
    let kind: String
    let revision: String
    let version: Int
}

extension Library {
    func search(_ text: String, kind: String? = nil, cursor: String? = nil) throws -> HitPage {
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || kind != nil || cursor != nil else {
            return HitPage(items: [], cursor: nil)
        }
        var arguments: [String: Any] = ["text": text]
        arguments["kind"] = kind
        arguments["cursor"] = cursor
        let page: RetrievalPage<RetrievalObject> = try query("search", arguments)
        return HitPage(items: page.items.map { $0.hit() }, cursor: page.next_cursor)
    }

    func collectionMembers(_ collection: LibraryCollection) throws -> [Hit] {
        try collection.members.compactMap { id in
            do {
                let item: RetrievalObject = try query("read", ["id": id, "limit": 1])
                return item.hit()
            } catch BridgeError.NotFound {
                return nil
            }
        }
    }

    func reading(_ id: String, revision: String? = nil) throws -> Reading {
        let record = try retrievalRead(id, revision: revision)
        var parts = record.parts
        var offset = record.next_offset
        while let next = offset {
            let page = try retrievalRead(record.id, revision: record.revision_id, offset: next)
            parts.append(contentsOf: page.parts)
            offset = page.next_offset
        }
        return Reading(title: record.displayTitle, text: parts.joined(separator: "\n\n"), kind: record.kind,
                       revision: record.revision_id, version: record.version)
    }

    func history(_ id: String, cursor: String? = nil) throws -> HitPage {
        // The kernel exposes the latest 100 revisions, not a pageable operation.
        guard cursor == nil else { throw BridgeError.Unsupported(detail: "History does not support a cursor.") }
        let page: RetrievalPage<RetrievalHistory> = try query("history", ["id": id])
        guard let current = page.items.first else { return HitPage(items: [], cursor: nil) }
        let object = try retrievalRead(current.id, revision: current.revision_id)
        let fallback = object.kind == "note" ? "Untitled" : object.kind.capitalized
        let hits = page.items.map { item in
            Hit(id: item.id, title: item.title ?? fallback, kind: object.kind,
                detail: retrievalDetail("Version \(item.version)", item.attribution.label, item.recorded_at),
                revision: item.revision_id)
        }
        return HitPage(items: hits, cursor: nil)
    }

    func connections(_ id: String, cursor: String? = nil) throws -> HitPage {
        let page = try retrievalConnections(id, cursor: cursor)
        let objects = Dictionary(page.objects.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        let hits = try page.items.map { edge in
            try retrievalNeighbor(edge, objects: objects)
        }
        return HitPage(items: hits, cursor: page.next_cursor)
    }

    func sources(_ id: String, cursor: String? = nil) throws -> HitPage {
        var next = cursor
        repeat {
            let page = try retrievalConnections(id, cursor: next)
            let objects = Dictionary(page.objects.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
            var hits: [Hit] = []
            var seen = Set<[String]>()
            for edge in page.items {
                if let neighbor = objects[edge.other_id], ["source", "excerpt", "capture"].contains(neighbor.kind) {
                    let hit = try retrievalNeighbor(edge, objects: objects)
                    if seen.insert([hit.id, hit.revision ?? "", hit.detail]).inserted { hits.append(hit) }
                }
                for item in edge.evidence ?? [] {
                    let key = [item.object_id, item.revision_id, item.excerpt?.id ?? "", item.stance]
                    guard seen.insert(key).inserted else { continue }
                    let record = try retrievalRead(item.object_id, revision: item.revision_id)
                    let locator = item.excerpt?.locator ?? record.locator
                    let sample = item.excerpt?.selector?.quote ?? record.parts.first
                    hits.append(Hit(id: item.object_id, title: record.displayTitle, kind: record.kind,
                                    detail: retrievalDetail(item.stance.capitalized, locator, sample.map(retrievalSnippet)),
                                    revision: item.revision_id))
                }
            }
            next = page.next_cursor
            if !hits.isEmpty { return HitPage(items: hits, cursor: next) }
        } while next != nil
        return HitPage(items: [], cursor: nil)
    }

    private func retrievalRead(_ id: String, revision: String?, offset: Int? = nil) throws -> RetrievalObject {
        var arguments: [String: Any] = ["id": id]
        arguments["revision_id"] = revision
        arguments["offset"] = offset
        return try query("read", arguments)
    }

    private func retrievalConnections(_ id: String, cursor: String?) throws -> RetrievalConnections {
        var arguments: [String: Any] = ["id": id]
        arguments["cursor"] = cursor
        return try query("connections", arguments)
    }

    private func retrievalNeighbor(_ edge: RetrievalEdge, objects: [String: RetrievalObject]) throws -> Hit {
        guard let neighbor = objects[edge.other_id] else {
            throw BridgeError.Corrupt(detail: "Connection is missing its related object.")
        }
        // Outgoing anchors point to the anchored revision, while outgoing inline
        // references pin the original target ID (which can differ from the live ID).
        let label = edge.label.capitalized
        if !edge.inverse, let revision = edge.pinned_revision ?? (edge.predicate == "anchor" ? edge.revision_id : nil) {
            return try retrievalRead(edge.target, revision: revision).hit(label: label, revision: revision)
        }
        return neighbor.hit(label: label)
    }
}

private struct RetrievalPage<Item: Decodable>: Decodable {
    let items: [Item]
    let next_cursor: String?
}

private struct RetrievalHistory: Decodable {
    struct Attribution: Decodable { let label: String }
    let id: String
    let revision_id: String
    let title: String?
    let version: Int
    let recorded_at: String
    let attribution: Attribution
}

private struct RetrievalConnections: Decodable {
    let items: [RetrievalEdge]
    let objects: [RetrievalObject]
    let next_cursor: String?
}

private struct RetrievalEdge: Decodable {
    struct Evidence: Decodable {
        let object_id: String
        let revision_id: String
        let stance: String
        let excerpt: RetrievalObject?
    }
    let predicate: String
    let label: String
    let other_id: String
    let target: String
    let inverse: Bool
    let revision_id: String?
    let pinned_revision: String?
    let evidence: [Evidence]?
}

private struct RetrievalObject: Decodable {
    struct Block: Decodable { let content: String? }
    struct Message: Decodable {
        let role: String
        let content: String?
        let gap: Bool
    }
    struct Context: Decodable {
        let title: String?
        let chapter: String?
        let location: String?
    }
    struct Metadata: Decodable {
        let comment: String?
        let reading_context: Context?
        let selector: Selector?
        let url: String?
    }
    struct Selector: Decodable {
        let kind: String
        let quote: String?
        let page: Int?
        let start_byte: Int?
        let end_byte: Int?
        let start_ms: Int?
        let end_ms: Int?

        var location: String? {
            switch kind {
            case "time":
                guard let start_ms else { return nil }
                let start = timestamp(start_ms)
                return end_ms.map { "\(start)–\(timestamp($0))" } ?? start
            case "pdf": return page.map { "Page \($0)" }
            case "text":
                guard let start_byte, let end_byte else { return nil }
                return "Bytes \(start_byte)–\(end_byte)"
            case "image": return "Image region"
            default: return nil
            }
        }

        private func timestamp(_ milliseconds: Int) -> String {
            let seconds = milliseconds / 1_000
            return String(format: "%ld:%02ld", seconds / 60, seconds % 60)
        }
    }

    let id: String
    let kind: String
    let title: String?
    let revision_id: String
    let version: Int
    let snippet: String?
    let content: String?
    let blocks: [Block]?
    let messages: [Message]?
    let next_offset: Int?
    let selector: Selector?
    let url: String?
    let host: String?
    let role: String?
    let metadata: Metadata?

    private var selection: Selector? { selector ?? metadata?.selector }

    var locator: String? {
        let context = metadata?.reading_context
        let detail = retrievalDetail(context?.chapter, context?.location, selection?.location, url ?? metadata?.url)
        return detail.isEmpty ? nil : detail
    }

    var displayTitle: String {
        if let title, !title.isEmpty { return title }
        if let title = metadata?.reading_context?.title, !title.isEmpty { return title }
        if kind == "note" { return "Untitled" }
        if kind == "conversation", let host { return "\(host) conversation" }
        if kind == "message", let role { return "\(role.capitalized) message" }
        if let sample = snippet ?? content ?? selection?.quote, !sample.isEmpty {
            return retrievalSnippet(sample, limit: 72)
        }
        return kind.capitalized
    }

    var parts: [String] {
        if let blocks { return blocks.compactMap(\.content) }
        if let messages {
            return messages.map { "\($0.role.capitalized)\n\($0.gap ? "Message not captured" : ($0.content ?? ""))" }
        }
        return [content, selection?.quote, metadata?.comment, locator].compactMap { $0 }.reduce(into: []) { parts, part in
            if !part.isEmpty, !parts.contains(part) { parts.append(part) }
        }
    }

    func hit(label: String? = nil, revision: String? = nil) -> Hit {
        let sample = snippet ?? selection?.quote ?? content
        return Hit(id: id, title: displayTitle, kind: kind,
                   detail: retrievalDetail(label, locator, sample.map(retrievalSnippet)),
                   revision: revision ?? (kind == "note" ? nil : revision_id))
    }
}

private func retrievalDetail(_ parts: String?...) -> String {
    parts.compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
}

private func retrievalSnippet(_ text: String) -> String {
    retrievalSnippet(text, limit: 200)
}

private func retrievalSnippet(_ text: String, limit: Int) -> String {
    let prefix = text.prefix(limit + 1)
    let sample = prefix.prefix(limit).split(whereSeparator: \.isWhitespace).joined(separator: " ")
    return prefix.count > limit ? sample + "…" : sample
}
