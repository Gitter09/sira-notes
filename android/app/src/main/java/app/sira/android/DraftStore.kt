package app.sira.android

import android.content.Context
import android.util.AtomicFile
import java.io.Closeable
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.time.Instant
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject
import uniffi.learning_bridge.BridgeException
import uniffi.learning_bridge.Store
import uniffi.learning_bridge.HistoryFilter
import uniffi.learning_bridge.TransferStatus
import uniffi.learning_bridge.LibraryMirror as NativeMirror

data class Part(val path: String, val role: String, val mediaType: String, val digest: String, val size: Long)
data class Reading(val title: String = "", val chapter: String = "", val location: String = "")
data class Draft(
    val id: String,
    val created: String,
    val comment: String = "",
    val parts: List<Part> = emptyList(),
    val reading: Reading = Reading(),
    val url: String = "",
)
data class Item(
    val id: String,
    val created: String,
    val comment: String,
    val parts: List<Part>,
    val reading: Reading,
    val url: String,
    val derivedFrom: String?,
    val sourceCreated: String? = null,
    val hasComparison: Boolean = false,
    val delivery: TransferStatus = TransferStatus.PENDING,
    val archived: Boolean? = null,
    val processed: Boolean = false,
    val noteId: String? = null,
    val quotation: String? = null,
    val locator: String? = null,
) {
    fun asDraft() = Draft(id, created, comment, parts, reading, url)
}

internal data class HistoryPage(
    val rows: List<Item>,
    val next: Long?,
    val paired: Boolean,
    val refreshedAt: Long?,
    val reviewUnavailable: Boolean = false,
    val alias: String? = null,
)

data class OcrReview(
    val source: String,
    val photo: Part,
    val machine: String,
    val reviewed: String = machine,
    val saved: Boolean = false,
)

class DraftStore(context: Context, root: File = File(context.filesDir, "library")) : Closeable {
    private val directory = root.absoluteFile
    private val draftKey = directory.canonicalFile
    val staging = File(directory, "staging")
    private val draftFile = AtomicFile(File(directory, "draft.json"))
    private val origin = installationId(context)
    private val store = synchronized(draftLock) {
        if (!directory.exists() || directory.list()?.isEmpty() == true) {
            Store.init(directory.path)
        } else {
            Store.open(directory.path)
        }
    }
    private var observed: Draft? = null

    @Synchronized
    fun load(): Draft = synchronized(draftLock) {
        (readActiveDraft() ?: blankDraft()).also { observed = it }
    }

    @Synchronized
    fun persist(draft: Draft) = synchronized(draftLock) {
        persist(draft, readActiveDraft())
    }

    private fun persist(draft: Draft, current: Draft?) {
        val blank = blankDrafts[draftKey]
        check(
            if (current != null) current.id == draft.id && (current == observed || current == draft)
            else if (blank != null) blank.id == draft.id
            else observed == null && !committed(draft.id),
        ) { "This draft is no longer active." }
        if (current == draft) {
            observed = current
            return
        }
        val assets = JSONArray()
        draft.parts.forEachIndexed { index, part ->
            assets.put(part.asset(index).put("path", part.path))
        }
        val metadata = JSONObject()
            .put("comment", draft.comment)
            .put("url", draft.url)
            .put("reading_context", JSONObject()
                .put("title", draft.reading.title)
                .put("chapter", draft.reading.chapter)
                .put("location", draft.reading.location))
        draftFile.replace(draft.manifest(origin, assets, metadata).toString())
        blankDrafts.remove(draftKey)
        observed = draft
        if (current != null) releaseRemoved(current.parts, draft.parts)
    }

    @Synchronized
    fun save(draft: Draft): Draft = synchronized(draftLock) {
        val next = if (committed(draft.id)) {
            // Replays validate the receipt without reopening deleted staged files.
            commit(draft, draft.metadata())
            readActiveDraft() ?: blankDraft()
        } else {
            persist(draft, readActiveDraft())
            commit(draft, draft.metadata())
            retire(draft.parts)
            blankDraft()
        }
        next.also { observed = it }
    }

    @Synchronized
    internal fun history(
        destination: String?,
        mirror: NativeMirror?,
        filter: HistoryFilter,
        before: Long?,
        captureId: String?,
    ): HistoryPage {
        val page = store.historyPage(destination, mirror, filter, before, captureId)
        val rows = page.rows.map { row ->
            JSONObject(row.manifestJson).item(::assetPath).copy(
                sourceCreated = row.sourceCreated, hasComparison = row.sourcePhoto,
                delivery = row.delivery, archived = row.archived,
                processed = row.processed, noteId = row.noteId,
            )
        }
        return HistoryPage(rows, page.next, destination != null, page.refreshedAt)
    }

    @Synchronized
    fun correct(original: Item, edited: Draft, request: String): String {
        val before = original.asDraft()
        val assets = JSONArray()
        before.parts.forEachIndexed { index, part -> assets.put(part.asset(index)) }
        val metadata = before.metadata()
        original.derivedFrom?.let { metadata.put("derived_from", it) }
        val expected = before.manifest(origin, assets, metadata)
        return store.correctCapture(expected.toString(), edited.metadata().toString(), request)
    }

    @Synchronized
    fun recent(): Reading? = store.recentReading(origin)?.let {
        val reading = JSONObject(it)
        Reading(reading.optString("title"), reading.optString("chapter"))
    }

    @Synchronized
    fun saveOcr(review: OcrReview) {
        require(!review.saved && review.reviewed.isNotBlank())
        val source = originalPhoto(review.source, review.photo.digest)
        val addition = emptyDraft().copy(comment = review.reviewed)
        // Keep unreviewed text off the wire. Only a committed addition can open its comparison.
        val snapshot = extraction(addition.id)
        snapshot.replace(JSONObject().put("digest", source.digest).put("machine", review.machine).toString())
        try {
            commit(addition, addition.metadata().put("derived_from", review.source))
        } catch (failure: Exception) {
            if (!committed(addition.id)) snapshot.delete()
            throw failure
        }
    }

    private fun extraction(id: String) = AtomicFile(File(directory, "ocr/$id.json"))

    private fun assetPath(asset: JSONObject): String {
        val digest = asset.getString("digest")
        check(digest.length == 64 && digest.all { it in '0'..'9' || it in 'a'..'f' })
        return File(directory, "assets/$digest").path
    }

    private fun originalPhoto(id: String, digest: String?): Part {
        val original = JSONObject(store.readCapture(id)).item(::assetPath)
        return original.parts.first { it.role == "photo" && (digest == null || it.digest == digest) }
    }

    @Synchronized
    fun comparison(item: Item): OcrReview {
        val source = requireNotNull(item.derivedFrom)
        // Older releases recognized only the first photo and retained no machine text.
        val raw = extraction(item.id).readOrNull()?.let { JSONObject(it) }
        return OcrReview(source, originalPhoto(source, raw?.getString("digest")),
            raw?.getString("machine").orEmpty(), item.comment, saved = true)
    }

    @Synchronized
    override fun close() = store.destroy()

    private fun blankDraft(): Draft = blankDrafts.getOrPut(draftKey, ::emptyDraft)

    private fun readActiveDraft(): Draft? {
        val json = draftFile.readOrNull() ?: return null
        val item = JSONObject(json).item { it.getString("path") }
        if (committed(item.id)) {
            // Reconcile if the process was interrupted after the native commit.
            retire(item.parts)
            return null
        }
        return Draft(item.id, item.created, item.comment, item.parts, item.reading, item.url)
    }

    private fun committed(id: String): Boolean = try {
        JSONObject(store.readCapture(id)).getString("origin_device") == origin
    } catch (_: BridgeException.NotFound) {
        false
    }

    internal fun thought(peer: Peer, objectId: String, revision: String, anchor: String,
                         locator: String, quote: String, observation: String) {
        val draft = emptyDraft().copy(comment = observation)
        val passage = JSONObject().put("library_id", peer.libraryId).put("object_id", objectId)
            .put("revision_id", revision).put("anchor", anchor).put("locator", locator).put("quote", quote)
        commit(draft, draft.metadata().put("passage", passage))
    }

    private fun commit(draft: Draft, metadata: JSONObject) {
        val assets = JSONArray()
        draft.parts.forEachIndexed { index, part -> assets.put(part.asset(index)) }
        val manifest = draft.manifest(origin, assets, metadata)
        val receipt = JSONObject(store.saveCapture(manifest.toString(), draft.parts.map(Part::path), draft.id))
        check(receipt.getString("id") == draft.id && receipt.getLong("version") > 0) {
            "The saved capture receipt did not match this draft."
        }
    }

    private fun retire(parts: List<Part>) {
        // AtomicFile.delete can leave the marker. Don't repeat cleanup after offering the blank.
        if (draftKey !in blankDrafts) releaseRemoved(parts, emptyList())
        draftFile.delete()
    }

    private fun releaseRemoved(previous: List<Part>, retained: List<Part>) {
        if (previous.isEmpty()) return
        try {
            val stagingPath = staging.canonicalFile
            val keptPaths = retained.mapTo(HashSet()) { File(it.path).canonicalFile }
            for (part in previous) {
                val file = File(part.path).absoluteFile
                if (file.name != "." && file.name != ".." && file.parentFile?.canonicalFile == stagingPath &&
                    file.isFile && file.canonicalFile !in keptPaths
                ) {
                    file.delete()
                }
            }
        } catch (_: IOException) {
            // Cleanup cannot invalidate the committed capture or the replacement draft.
        }
    }
}

// ponytail: one process-wide lock for Android's local library; shard by root if needed.
private val draftLock = Any()
// Keep the unsaved blank's identity across handles without writing a new journal.
private val blankDrafts = mutableMapOf<File, Draft>()

internal suspend fun saveThought(context: Context, peer: Peer, objectId: String, revision: String,
    anchor: String, locator: String, quote: String, observation: String) =
    kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
        synchronized(PairDevice) {
            check(PairDevice.load(context)?.alias == peer.alias) { "Pairing changed. Reopen the passage." }
            DraftStore(context).use { it.thought(peer, objectId, revision, anchor, locator, quote, observation) }
        }
        TransferWorker.invalidate()
        TransferWorker.schedule(context)
        Unit
    }

private fun emptyDraft(): Draft {
    val now = Instant.now()
    return Draft(uuidV7(now), now.toString())
}

private fun uuidV7(now: Instant): String {
    val random = UUID.randomUUID()
    val timestamp = (now.toEpochMilli() and 0xFFFFFFFFFFFFL) shl 16
    val versionAndRandom = 0x7000L or (random.mostSignificantBits and 0x0FFFL)
    return UUID(timestamp or versionAndRandom, random.leastSignificantBits).toString()
}

private val installationLock = Any()

internal fun installationId(context: Context): String = synchronized(installationLock) {
    val file = AtomicFile(File(context.filesDir, "installation-id"))
    file.readOrNull() ?: uuidV7(Instant.now()).also(file::replace)
}

private fun AtomicFile.readOrNull(): String? = try {
    readFully().decodeToString()
} catch (error: FileNotFoundException) {
    if (baseFile.exists()) throw error
    null
}

private fun AtomicFile.replace(value: String) {
    val stream = startWrite()
    try {
        stream.write(value.encodeToByteArray())
        stream.fd.sync()
        finishWrite(stream)
    } catch (error: Exception) {
        failWrite(stream)
        throw error
    }
    // AtomicFile logs rename failures rather than propagating them.
    check(readOrNull() == value) { "Could not persist capture state." }
}

private fun Part.asset(index: Int) = JSONObject()
    .put("position", index)
    .put("role", role)
    .put("media_type", mediaType)
    .put("size_bytes", size)
    .put("digest", digest)

private fun Draft.metadata() = JSONObject().apply {
    if (comment.isNotEmpty()) put("comment", comment)
    if (url.isNotBlank()) put("url", url)
    val context = JSONObject().apply {
        if (reading.title.isNotBlank()) put("title", reading.title)
        if (reading.chapter.isNotBlank()) put("chapter", reading.chapter)
        if (reading.location.isNotBlank()) put("location", reading.location)
    }
    if (context.length() > 0) put("reading_context", context)
}

private fun Draft.manifest(origin: String, assets: JSONArray, metadata: JSONObject) = JSONObject()
    .put("payload_version", 1)
    .put("id", id)
    .put("origin_device", origin)
    .put("captured_at", created)
    .put("metadata", metadata)
    .put("assets", assets)

private fun JSONObject.reading(): Reading = optJSONObject("reading_context")?.let {
    Reading(it.optString("title"), it.optString("chapter"), it.optString("location"))
} ?: Reading()

private fun JSONObject.item(path: (JSONObject) -> String): Item {
    val metadata = getJSONObject("metadata")
    val assets = getJSONArray("assets")
    return Item(
        getString("id"),
        getString("captured_at"),
        metadata.optString("comment"),
        List(assets.length()) { index ->
            val asset = assets.getJSONObject(index)
            Part(
                path(asset), asset.getString("role"), asset.getString("media_type"),
                asset.getString("digest"), asset.getLong("size_bytes"),
            )
        },
        metadata.reading(),
        metadata.optString("url"),
        metadata.optString("derived_from").ifBlank { null },
        quotation = metadata.optJSONObject("passage")?.getString("quote"),
        locator = metadata.optJSONObject("passage")?.optString("locator")?.ifBlank { null },
    )
}
