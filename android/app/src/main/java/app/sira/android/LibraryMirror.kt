package app.sira.android

import android.content.Context
import androidx.core.content.edit
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.learning_bridge.BridgeException
import uniffi.learning_bridge.HistoryFilter
import uniffi.learning_bridge.MirrorCommit
import uniffi.learning_bridge.replaceMirror
import uniffi.learning_bridge.replacementInventory
import uniffi.learning_bridge.LibraryMirror as NativeMirror

object LibraryMirror {
    // ponytail: one refresh at a time keeps inventory and delta ordered; shard by pair if multiple pairs are supported.
    private val refreshLock = Mutex()

    internal fun history(
        context: Context, store: DraftStore, filter: HistoryFilter, before: Long?, captureId: String?,
    ): HistoryPage = synchronized(PairDevice) {
        val peer = PairDevice.load(context)
        if (peer == null || !File(pairDirectory(context, peer), "library").exists()) {
            return@synchronized store.history(peer?.libraryId, null, filter, before, captureId)
        }
        try {
            local(context, peer) { store.history(peer.libraryId, it, filter, before, captureId) }.copy(alias = peer.alias)
        } catch (_: BridgeException) {
            // A broken or incompatible snapshot must not hide the phone's own originals.
            store.history(peer.libraryId, null, filter, before, captureId).copy(reviewUnavailable = true)
        }
    }

    internal suspend fun shelf(context: Context, peer: Peer, text: String, kind: String?, cursor: String?, ids: List<String>, collectionId: String? = null) =
        withContext(Dispatchers.IO) {
            local(context, peer) {
                it.shelf(text, kind, cursor, collectionId) to if (ids.isEmpty()) emptyMap() else it.readingTitles(ids)
            }
        }

    internal suspend fun connections(context: Context, peer: Peer, id: String, cursor: String?) =
        withContext(Dispatchers.IO) { local(context, peer) { it.readingConnections(id, cursor) } }

    internal suspend fun read(context: Context, peer: Peer, id: String, revision: String?, offset: Int) =
        withContext(Dispatchers.IO) { local(context, peer) { it.readPage(id, revision, offset.toUInt()) } }

    internal suspend fun cached(context: Context, peer: Peer, digest: String) = withContext(Dispatchers.IO) {
        try {
            local(context, peer) { it.assetPath(digest) }
        } catch (_: BridgeException.NotFound) {
            null
        }
    }

    /** Runs a JSON query against the local mirror without contacting the Mac. */
    suspend fun query(context: Context, request: String): String = withContext(Dispatchers.IO) {
        val peer = paired(context)
        local(context, peer) { it.query(request) }
    }

    suspend fun refresh(context: Context): Refresh = withContext(Dispatchers.IO) {
        refresh(context, paired(context))
    }

    internal suspend fun refresh(context: Context, peer: Peer, target: Peer = peer): Refresh =
        withContext(Dispatchers.IO) {
            refreshLock.withLock {
                val checkpoint = try {
                    local(context, peer) { it.checkpoint() }
                } catch (_: BridgeException.Unsupported) {
                    null
                }
                val path = File(pairDirectory(context, peer), "library").path
                val inventory = checkpoint ?: synchronized(PairDevice) {
                    requireCurrent(context, peer)
                    replacementInventory(path, peer.libraryId)
                }
                val delta = request(context, peer, target) { receiver ->
                    try {
                        TransferClient.mirrorDelta(receiver, inventory)
                    } catch (e: InventoryRequired) {
                        if (checkpoint == null) throw e
                        TransferClient.mirrorDelta(receiver, local(context, peer) { it.inventory() })
                    }
                } ?: return@withLock if (checkpoint == null) Refresh.REBUILD_REQUIRED else Refresh.DENIED
                ensureActive()
                // No replacement is staged until the paired receiver authorizes this response.
                val commit = if (checkpoint == null) synchronized(PairDevice) {
                    ensureActive()
                    requireCurrent(context, peer)
                    replaceMirror(path, peer.libraryId, delta)
                } else {
                    local(context, peer) { it.applyDelta(delta) }
                }
                TransferWorker.invalidate()
                when (commit) {
                    MirrorCommit.UPDATED -> Refresh.UPDATED
                    MirrorCommit.CLEANUP_PENDING -> Refresh.CLEANUP_PENDING
                    MirrorCommit.PUBLICATION_UNCONFIRMED -> Refresh.PUBLICATION_UNCONFIRMED
                }
            }
        }

    /** Downloads and verifies an attachment on demand; null means mirror access is disabled. */
    suspend fun fetch(context: Context, digest: String): String? = withContext(Dispatchers.IO) {
        download(context, paired(context), digest)
    }

    internal suspend fun download(context: Context, peer: Peer, digest: String): String? = withContext(Dispatchers.IO) {
        require(transferDigest.matches(digest)) { "Invalid asset digest" }
        // Keep the opened descriptor, not a reopenable path, while outside the pairing lock.
        // Forget can unlink it immediately; an in-flight download cannot recreate the old stage.
        val (stage, output) = synchronized(PairDevice) {
            requireCurrent(context, peer)
            val directory = pairDirectory(context, peer)
            if (!directory.mkdirs() && !directory.isDirectory) throw IOException("Could not create mirror storage")
            val file = File.createTempFile("asset-", ".stage", directory)
            try {
                file to file.outputStream()
            } catch (error: IOException) {
                file.delete()
                throw error
            }
        }
        try {
            val downloaded = output.use { stream ->
                request(context, peer, peer) { target ->
                    stream.channel.truncate(0)
                    stream.channel.position(0)
                    TransferClient.mirrorAsset(target, digest, stream)
                }
            }
            if (!downloaded) return@withContext null
            ensureActive()
            local(context, peer) {
                it.cacheAsset(digest, stage.path)
                it.assetPath(digest)
            }
        } finally {
            stage.delete()
        }
    }

    private fun paired(context: Context): Peer = PairDevice.load(context) ?: throw IOException("Unpaired")

    private fun requireCurrent(context: Context, peer: Peer) {
        if (PairDevice.load(context)?.alias != peer.alias) throw IOException("Pairing changed")
    }

    private fun <T> local(context: Context, peer: Peer, action: (NativeMirror) -> T): T = synchronized(PairDevice) {
        requireCurrent(context, peer)
        NativeMirror.open(File(pairDirectory(context, peer), "library").path, peer.libraryId).use(action)
    }

    private fun <T> request(context: Context, peer: Peer, target: Peer, call: (Peer) -> T): T = try {
        call(target)
    } catch (error: IOException) {
        if (error is TransferRejected || error is javax.net.ssl.SSLHandshakeException ||
            error is javax.net.ssl.SSLPeerUnverifiedException || target != peer) throw error
        requireCurrent(context, peer)
        val discovered = ReceiverDiscovery.find(context, peer)
        if (discovered == peer) throw error
        requireCurrent(context, peer)
        call(discovered)
    }

    // Called while PairDevice's pairing monitor is held.
    internal fun wipe(context: Context) {
        context.getSharedPreferences("reading", Context.MODE_PRIVATE).edit { clear() }
        if (!root(context).deleteRecursively()) throw IOException("Could not remove the previous library mirror")
    }

    private fun root(context: Context) = File(context.noBackupFilesDir, "library-mirror")
    private fun pairDirectory(context: Context, peer: Peer) = File(root(context), peer.alias)
}

internal fun InputStream.copyMirrorAsset(output: OutputStream, limit: Long): Long {
    val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
    var copied = 0L
    while (true) {
        val count = read(buffer)
        if (count < 0) return copied
        copied += count
        if (copied > limit) throw IOException("Mirror asset is too large")
        output.write(buffer, 0, count)
    }
}
