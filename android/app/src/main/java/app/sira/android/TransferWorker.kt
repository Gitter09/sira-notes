package app.sira.android

import android.content.Context
import androidx.work.*
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit
import javax.net.ssl.SSLHandshakeException
import javax.net.ssl.SSLPeerUnverifiedException
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject
import uniffi.learning_bridge.BridgeException
import uniffi.learning_bridge.Store

internal enum class Delivery { COMPLETE, ATTENTION, RETRY, IDENTITY, CHANGED, UNPAIRED }
enum class Refresh { SKIPPED, UPDATED, CLEANUP_PENDING, PUBLICATION_UNCONFIRMED, REBUILD_REQUIRED, DENIED, UNREACHABLE, FAILED }
internal data class SyncOutcome(val delivery: Delivery, val delivered: Int = 0, val refresh: Refresh = Refresh.SKIPPED)

class TransferWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result = try {
        val destination = requireNotNull(inputData.getString("destination"))
        val result = sync(applicationContext, destination)
        if (result.delivery == Delivery.RETRY) Result.retry() else Result.success()
    } catch (e: CancellationException) {
        throw e
    } catch (_: IOException) {
        Result.retry()
    } catch (_: Exception) {
        Result.failure()
    }

    companion object {
        private val lock = Mutex()
        private val background = CoroutineScope(SupervisorJob() + Dispatchers.IO)
        private val active = MutableStateFlow<String?>(null)
        private val revision = MutableStateFlow(0L)
        internal val activeId = active.asStateFlow()
        internal val changes = revision.asStateFlow()
        internal fun invalidate() = revision.update { it + 1 }

        fun schedule(context: Context) {
            val app = context.applicationContext
            background.launch {
                val peer = runCatching { PairDevice.load(app) }.getOrNull() ?: return@launch
                val request = OneTimeWorkRequestBuilder<TransferWorker>()
                    .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                    .setInputData(workDataOf("destination" to peer.libraryId))
                    .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 30, TimeUnit.SECONDS).build()
                WorkManager.getInstance(app).enqueueUniqueWork("deliver-${peer.libraryId}", ExistingWorkPolicy.APPEND_OR_REPLACE, request)
            }
        }

        internal suspend fun syncNow(context: Context): SyncOutcome = sync(context.applicationContext, null)

        private suspend fun sync(context: Context, destination: String?) = withContext(Dispatchers.IO) {
            val peer = PairDevice.load(context) ?: return@withContext SyncOutcome(Delivery.UNPAIRED)
            if (destination != null && destination != peer.libraryId) return@withContext SyncOutcome(Delivery.CHANGED)
            if (peer.certificate == null) return@withContext SyncOutcome(Delivery.IDENTITY)
            val root = File(context.filesDir, "library")
            val assets = File(root, "assets")
            var target = peer
            Store.open(root.path).use { store ->
                runSync(store, peer, destination == null, { PairDevice.load(context) }, { manifest ->
                    val job = currentCoroutineContext()
                    fun checkCurrent() {
                        job.ensureActive()
                        if (PairDevice.load(context) != peer) throw IOException("Pairing changed")
                    }
                    try {
                        TransferClient.send(target, manifest, assets, ::checkCurrent)
                    } catch (e: IOException) {
                        if (e is TransferRejected || e is SSLHandshakeException || e is SSLPeerUnverifiedException) throw e
                        checkCurrent()
                        val discovered = ReceiverDiscovery.find(context, peer)
                        if (discovered == target) throw e
                        target = discovered
                        TransferClient.send(target, manifest, assets, ::checkCurrent)
                    }
                }, retry = { schedule(context) }, delivered = { notifyDelivery(context, it) }) {
                    LibraryMirror.refresh(context, peer, target)
                }.also { result ->
                    if (result.refresh != Refresh.SKIPPED) synchronized(PairDevice) {
                        if (PairDevice.load(context)?.alias == peer.alias) {
                            ReadingHistory(context, peer).refresh = result.refresh
                            invalidate()
                        }
                    }
                }
            }
        }

        internal suspend fun runSync(
            store: Store, peer: Peer, manual: Boolean, current: () -> Peer?,
            send: suspend (String) -> String, retry: () -> Unit = {},
            delivered: (String) -> Unit = {}, refresh: suspend () -> Refresh,
        ): SyncOutcome {
            val outcome = lock.withLock {
                invalidate()
                deliver(store, peer, manual, current, send, delivered)
            }
            currentCoroutineContext().ensureActive()
            if (current() != peer) return outcome.copy(delivery = Delivery.CHANGED)
            if (!manual || outcome.delivery == Delivery.IDENTITY || outcome.delivery == Delivery.CHANGED) return outcome
            if (outcome.delivery == Delivery.RETRY) retry()
            val result = try {
                refresh()
            } catch (e: CancellationException) {
                throw e
            } catch (_: java.net.ConnectException) {
                Refresh.UNREACHABLE
            } catch (_: java.net.SocketTimeoutException) {
                Refresh.UNREACHABLE
            } catch (_: Exception) {
                Refresh.FAILED
            }
            return outcome.copy(refresh = result)
        }

        private suspend fun deliver(
            store: Store, peer: Peer, manual: Boolean, current: () -> Peer?, send: suspend (String) -> String,
            delivered: (String) -> Unit,
        ): SyncOutcome {
            var count = 0
            var delivery = Delivery.COMPLETE
            val pages = generateSequence(store.pendingTransfers(0L, null)) { page ->
                page.next?.let { store.pendingTransfers(it, page.through) }
            }
            for (id in pages.flatMap { it.ids }) {
                currentCoroutineContext().ensureActive()
                if (current() != peer) return SyncOutcome(Delivery.CHANGED, count)
                // Only one drain can own a claim; a persisted sending flag is from an interrupted run.
                if (store.transferState(id) == "sending") store.finishAttempt(id, null)
                if (manual) {
                    try {
                        store.assignDestination(id, peer.libraryId)
                    } catch (_: BridgeException.Conflict) {
                        delivery = Delivery.ATTENTION
                        continue
                    }
                }
                if (!store.claimTransfer(id, peer.libraryId, manual)) {
                    delivery = Delivery.ATTENTION
                    continue
                }
                active.value = id
                var reason: String? = null
                try {
                    val receipt = send(store.readCapture(id))
                    if (JSONObject(receipt).optString("capture_id") != id) throw TransferRejected("Unexpected receipt")
                    store.recordReceipt(receipt)
                    count++
                } catch (e: CancellationException) {
                    throw e
                } catch (e: TransferRejected) {
                    reason = e.message
                    if (e.identity) return SyncOutcome(Delivery.IDENTITY, count)
                } catch (e: IOException) {
                    if (e is SSLHandshakeException || e is SSLPeerUnverifiedException) {
                        reason = "Check the Mac identity and pair again"
                        return SyncOutcome(Delivery.IDENTITY, count)
                    }
                    return SyncOutcome(Delivery.RETRY, count)
                } catch (_: Exception) {
                    reason = "Check the capture and receipt, then retry"
                } finally {
                    active.value = null
                    store.finishAttempt(id, reason)
                    invalidate()
                }
                if (reason == null) delivered(id) else delivery = Delivery.ATTENTION
            }
            return SyncOutcome(delivery, count)
        }
    }
}
