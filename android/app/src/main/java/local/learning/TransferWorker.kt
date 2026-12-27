package local.learning

import android.content.Context
import androidx.work.*
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit
import javax.net.ssl.SSLHandshakeException
import kotlinx.coroutines.*
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject
import uniffi.learning_bridge.Store

class TransferWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result = try {
        drain(applicationContext, false, inputData.getString("destination"))
        Result.success()
    } catch (e: CancellationException) {
        throw e
    } catch (_: IOException) {
        Result.retry()
    } catch (_: Exception) {
        Result.failure()
    }

    companion object {
        // Foreground and WorkManager share one process. Inside this lock a persisted
        // sending flag can only belong to an interrupted run.
        private val lock = Mutex()
        private val background = CoroutineScope(SupervisorJob() + Dispatchers.IO)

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

        suspend fun status(context: Context, id: String): String = withContext(Dispatchers.IO) {
            val state = Store.open(File(context.filesDir, "library").path).use { it.transferState(id) }
            when {
                state == "delivered" -> "Delivered to Mac"
                PairDevice.load(context) == null -> "Unpaired"
                state == "sending" && lock.isLocked -> "Sending"
                state == "pending" || state == "sending" -> "Pending"
                else -> "Needs attention: $state"
            }
        }

        suspend fun syncNow(context: Context): String = try {
            drain(context.applicationContext, true, null)
        } catch (_: IOException) {
            schedule(context)
            "Pending — check the Mac receiver and your local network."
        }

        private suspend fun drain(context: Context, manual: Boolean, destination: String?): String = withContext(Dispatchers.IO) {
            lock.withLock {
                val peer = PairDevice.load(context) ?: return@withLock "Unpaired"
                if (destination != null && destination != peer.libraryId) return@withLock "Pairing changed"
                val root = File(context.filesDir, "library")
                Store.open(root.path).use { store ->
                    var delivered = 0
                    var attention = false
                    var target = peer
                    for (id in store.pendingTransfers()) {
                        ensureActive()
                        if (PairDevice.load(context) != peer) return@withLock "Pairing changed"
                        if (store.transferState(id) == "sending") store.finishAttempt(id, null)
                        if (manual) store.assignDestination(id, peer.libraryId)
                        if (!store.claimTransfer(id, peer.libraryId, manual)) {
                            attention = true
                            continue
                        }
                        var reason: String? = null
                        try {
                            val manifest = store.readCapture(id)
                            val assets = File(root, "assets")
                            val receipt = try {
                                TransferClient.send(target, manifest, assets)
                            } catch (e: IOException) {
                                if (e is TransferRejected) throw e
                                target = ReceiverDiscovery.find(context, peer)
                                if (target == peer) throw e
                                TransferClient.send(target, manifest, assets)
                            }
                            if (JSONObject(receipt).optString("capture_id") != id) throw TransferRejected("Unexpected receipt")
                            store.recordReceipt(receipt)
                            delivered++
                        } catch (e: TransferRejected) {
                            reason = e.message
                        } catch (_: SSLHandshakeException) {
                            reason = "Check the Mac identity and pair again"
                        } catch (e: IOException) {
                            throw e
                        } catch (e: CancellationException) {
                            throw e
                        } catch (_: Exception) {
                            reason = "Check the capture and receipt, then retry"
                        } finally {
                            store.finishAttempt(id, reason)
                        }
                        if (reason != null) attention = true
                    }
                    val deliveryStatus = when {
                        attention -> "Needs attention — check Inbox"
                        delivered == 0 -> "No pending captures"
                        else -> "Delivered to Mac: $delivered"
                    }
                    if (!manual) return@withLock deliveryStatus
                    try {
                        if (!LibraryMirror.refresh(context, peer, target)) deliveryStatus
                        else if (delivered == 0 && !attention) "Library mirror refreshed"
                        else "$deliveryStatus · Library mirror refreshed"
                    } catch (cancelled: CancellationException) {
                        throw cancelled
                    } catch (_: Exception) {
                        "$deliveryStatus · Library mirror refresh failed"
                    }
                }
            }
        }
    }
}
