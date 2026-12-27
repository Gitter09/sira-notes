package local.learning

import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import uniffi.learning_bridge.Store

class TransferTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test fun pairedTransfer() {
        org.junit.Assume.assumeTrue(InstrumentationRegistry.getArguments().getString("hardware") == "true")
        check(context.packageName == "local.learning.verification")
        val enrollment = File(context.dataDir, "enrollment")
        val details = enrollment.readText()
        enrollment.delete()
        val root = File(context.filesDir, "library")
        check(!root.exists() && PairDevice.load(context) == null)
        try {
            val id = DraftStore(context).use { drafts ->
                val parts = listOf("photo" to "photo.png", "audio" to "audio.wav").map { (role, name) ->
                    val file = File(drafts.staging, name)
                    InstrumentationRegistry.getInstrumentation().context.assets.open("media/$name").use { source ->
                        file.outputStream().use { source.copyTo(it) }
                    }
                    finalizePart(file, role)
                }
                val draft = drafts.load().copy(parts = parts, comment = "Offline synthetic capture")
                drafts.save(draft)
                draft.id
            }
            val origin = installationId(context)
            val wrong = JSONObject(details).put("pin", "0".repeat(64)).toString()
            assertTrue(runCatching { PairDevice.pair(context, wrong, origin) }.isFailure)
            val peer = PairDevice.pair(context, details, origin)
            Store.open(root.path).use { store ->
                store.assignDestination(id, peer.libraryId)
                assertTrue(store.claimTransfer(id, peer.libraryId, false))
                // Close without recording the response: the Mac already committed.
                TransferClient.send(peer, store.readCapture(id), File(root, "assets"))
            }
            kotlinx.coroutines.runBlocking {
                assertEquals("Delivered to Mac: 1 · Library mirror refreshed", TransferWorker.syncNow(context))
                val reply = JSONObject(LibraryMirror.query(context, """{"operation":"read","arguments":{"id":"$id"}}"""))
                assertEquals(peer.libraryId, reply.getString("library_id"))
                val capture = reply.getJSONObject("result")
                assertEquals("Offline synthetic capture", capture.getJSONObject("metadata").getString("comment"))
                val digest = capture.getJSONArray("assets").getJSONObject(0).getString("digest")
                val cached = File(requireNotNull(LibraryMirror.fetch(context, digest)))
                assertArrayEquals(File(root, "assets/$digest").readBytes(), cached.readBytes())
                assertTrue(LibraryMirror.refresh(context))
                assertEquals("Delivered to Mac", TransferWorker.status(context, id))
            }
            Store.open(root.path).use {
                assertTrue(it.pendingTransfers().isEmpty())
                assertEquals(1, org.json.JSONArray(it.listInbox()).length())
            }
        } finally {
            PairDevice.forget(context)
            assertFalse(File(context.noBackupFilesDir, "library-mirror").exists())
            root.deleteRecursively()
        }
    }

    @Test fun interruptedClaimAndBadReceiptKeepTheOriginal() {
        val root = File(context.cacheDir, "queue-${java.util.UUID.randomUUID()}")
        val destination = "01944160-0000-7000-8000-000000000009"
        try {
            val id = DraftStore(context, root).use {
                val draft = it.load().copy(comment = "Keep this note")
                it.save(draft)
                draft.id
            }
            Store.open(root.path).use {
                assertTrue(it.claimTransfer(id, destination, false))
                assertFalse(it.claimTransfer(id, destination, false))
            }
            Store.open(root.path).use { store ->
                assertTrue(store.claimTransfer(id, destination, true))
                val wrong = JSONObject().put("origin_device", installationId(context)).put("capture_id", id)
                    .put("manifest_digest", "0".repeat(64)).put("destination_library", destination)
                    .put("committed_sequence", 1)
                assertTrue(runCatching { store.recordReceipt(wrong.toString()) }.isFailure)
                store.finishAttempt(id, "Rejected")
                assertFalse(store.claimTransfer(id, destination, false))
                assertEquals(listOf(id), store.pendingTransfers())
                assertTrue(store.readCapture(id).contains("Keep this note"))
            }
        } finally { root.deleteRecursively() }
    }
}
