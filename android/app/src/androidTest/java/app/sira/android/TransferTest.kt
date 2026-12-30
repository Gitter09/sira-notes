package app.sira.android

import android.content.Context
import android.util.AtomicFile
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.io.IOException
import java.security.MessageDigest
import java.security.PrivateKey
import java.security.Signature
import javax.net.ssl.SSLHandshakeException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import uniffi.learning_bridge.TransferStatus
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import uniffi.learning_bridge.Store

class TransferTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test fun pairingFramesRequireOneCompleteMatchingEnrollment() {
        val frames = PairingFrames()
        val text = """{"token":"synthetic"}"""
        val encoder = java.util.Base64.getEncoder()
        val hash = encoder.encodeToString(MessageDigest.getInstance("SHA-256").digest(text.toByteArray()))
        val encoded = encoder.encodeToString(text.toByteArray())
        val first = "sira1:$hash:0:2:${encoded.take(8)}"
        val last = "sira1:$hash:1:2:${encoded.drop(8)}"
        assertNull(frames.accept("sira1:$hash:0:999:x"))
        assertNull(frames.accept(first))
        assertNull(frames.accept(last.replace(hash, hash.reversed())))
        assertNull(frames.accept(last))
        assertNull(frames.accept(last))
        assertEquals(1, frames.received)
        assertNull(frames.accept("sira1:$hash:0:2:AAAAAAAA"))
        assertNull(frames.accept(last))
        assertEquals(text, frames.accept(first))
        assertEquals(text, frames.accept(text))
    }

    @Test fun enrollmentPreviewRejectsLinksAndIncompleteCodes() {
        val code = JSONObject().put("endpoint", "https://192.0.2.1:443")
            .put("library_id", "01944160-0000-7000-8000-000000000009")
            .put("pin", "0".repeat(64)).put("token", "private")
        assertNull(enrollmentAddress(code.toString()))
        code.put("certificate", "not a certificate")
        assertNull(enrollmentAddress(code.toString()))
        assertNull(enrollmentAddress("https://example.org"))
        assertNull(enrollmentAddress(JSONObject(code.toString()).put("endpoint", "https://example.org").toString()))
        code.remove("token")
        assertNull(enrollmentAddress(code.toString()))
    }

    @Test fun foreignQuoteDoesNotBlockLaterCapturesOrRefresh() = runBlocking {
        val peer = Peer("https://localhost:443", "01944160-0000-7000-8000-000000000009", "0".repeat(64), "test")
        val root = File(context.cacheDir, "sync-${java.util.UUID.randomUUID()}")
        try {
            DraftStore(context, root).use {
                it.thought(peer.copy(libraryId = "01944160-0000-7000-8000-000000000001"),
                    "01944160-0000-7000-8000-000000000002", "01944160-0000-7000-8000-000000000003",
                    "block", "Page 1", "Quote", "Private")
                it.save(it.load().copy(comment = "Local"))
            }
            Store.open(root.path).use { store ->
                val sent = mutableListOf<String>()
                val result = TransferWorker.runSync(store, peer, true, { peer }, {
                    sent.add(JSONObject(it).getJSONObject("metadata").getString("comment"))
                    throw IOException()
                }) { Refresh.UPDATED }
                assertEquals(listOf("Local"), sent)
                assertEquals(SyncOutcome(Delivery.RETRY, 0, Refresh.UPDATED), result)
            }
        } finally {
            root.deleteRecursively()
        }
    }

    @Test fun independentSyncOutcomes() = runBlocking {
        val peer = Peer("https://localhost:443", "01944160-0000-7000-8000-000000000009", "0".repeat(64), "test")
        val root = File(context.cacheDir, "sync-${java.util.UUID.randomUUID()}")
        try {
            DraftStore(context, root).close()
            Store.open(root.path).use { store ->
                val empty = TransferWorker.runSync(store, peer, true, { peer }, { error("no upload") }) { Refresh.DENIED }
                assertEquals(SyncOutcome(Delivery.COMPLETE, 0, Refresh.DENIED), empty)
                val failed = TransferWorker.runSync(store, peer, true, { peer }, { error("no upload") }) {
                    throw IOException()
                }
                assertEquals(SyncOutcome(Delivery.COMPLETE, 0, Refresh.FAILED), failed)
                val unreachable = TransferWorker.runSync(store, peer, true, { peer }, { error("no upload") }) {
                    throw java.net.ConnectException()
                }
                assertEquals(Refresh.UNREACHABLE, unreachable.refresh)
                val committed = TransferWorker.runSync(store, peer, true, { peer }, { error("no upload") }) {
                    Refresh.CLEANUP_PENDING
                }
                assertTrue(committed.message().contains("Library refreshed"))
                assertTrue(committed.message().contains("cleanup"))
                assertFalse(committed.message().contains("failed"))
            }
            val id = DraftStore(context, root).use {
                val draft = it.load().copy(comment = "Pending while reading")
                it.save(draft)
                draft.id
            }
            Store.open(root.path).use { store ->
                var retries = 0
                val result = TransferWorker.runSync(store, peer, true, { peer }, { throw IOException() },
                    { retries++ }, delivered = { fail("Retry is not a delivery") }) { Refresh.UPDATED }
                assertEquals(1, retries)
                assertTrue(result.message().contains("Pending"))
                assertTrue(result.message().contains("Library mirror refreshed"))
                assertEquals(SyncOutcome(Delivery.RETRY, 0, Refresh.UPDATED), result)
                assertEquals(TransferStatus.PENDING, store.transferStatuses(listOf(id), peer.libraryId)[id])
                val reset = TransferWorker.runSync(store, peer, true, { peer }, {
                    throw javax.net.ssl.SSLException("Connection reset")
                }) { Refresh.UPDATED }
                assertEquals(SyncOutcome(Delivery.RETRY, 0, Refresh.UPDATED), reset)
                val background = TransferWorker.runSync(store, peer, false, { peer }, { throw IOException() }) {
                    throw AssertionError("background read")
                }
                assertEquals(Refresh.SKIPPED, background.refresh)
                var current = peer
                val replaced = TransferWorker.runSync(store, peer, true, { current }, {
                    current = peer.copy(alias = "replacement")
                    throw IOException()
                }) { throw AssertionError("read after replacement") }
                assertEquals(Delivery.CHANGED, replaced.delivery)
                val mismatch = TransferWorker.runSync(store, peer, true, { peer }, {
                    throw SSLHandshakeException("wrong identity")
                }) { throw AssertionError("read after identity failure") }
                assertEquals(Delivery.IDENTITY, mismatch.delivery)
                try {
                    TransferWorker.runSync(store, peer, true, { peer }, { throw CancellationException() }) {
                        throw AssertionError("read after cancellation")
                    }
                    fail("Cancellation swallowed")
                } catch (_: CancellationException) {
                    assertEquals(listOf(id), store.pendingTransfers(0L, null).ids)
                    assertNull(TransferWorker.activeId.value)
                }
            }
        } finally {
            root.deleteRecursively()
        }
    }

    @Test fun nativeReadConsent() {
        val args = InstrumentationRegistry.getArguments()
        val mode = args.getString("nativeConsent")
        org.junit.Assume.assumeTrue(mode == "allowed" || mode == "withdrawn")
        check(context.packageName == "app.sira.android.verification")
        val capture = requireNotNull(args.getString("capture"))
        val peer = requireNotNull(PairDevice.load(context))
        val query = JSONObject().put("operation", "read")
            .put("arguments", JSONObject().put("id", capture)).toString()
        runBlocking {
            val snapshot = LibraryMirror.query(context, query)
            val before = JSONObject(snapshot)
            assertEquals(peer.libraryId, before.getString("library_id"))
            assertEquals(capture, before.getJSONObject("result").getString("id"))
            assertTrue(before.getJSONObject("result").getJSONObject("metadata").getString("comment").isNotBlank())
            val outcome = TransferWorker.syncNow(context)
            assertEquals(Delivery.COMPLETE, outcome.delivery)
            assertEquals(if (mode == "allowed") Refresh.UPDATED else Refresh.DENIED, outcome.refresh)
            assertEquals(snapshot, LibraryMirror.query(context, query))
        }
    }

    private val upgradeState get() = AtomicFile(File(context.noBackupFilesDir, "verification-upgrade.json"))

    private fun requireUpgradeVerification() {
        val args = InstrumentationRegistry.getArguments()
        org.junit.Assume.assumeTrue(args.getString("hardware") == "true" && args.getString("upgrade") == "true")
        check(context.packageName == "app.sira.android.verification")
    }

    private fun AtomicFile.writeFixture(bytes: ByteArray) {
        val output = startWrite()
        try {
            output.write(bytes)
            finishWrite(output)
        } catch (error: IOException) {
            failWrite(output)
            throw error
        }
        check(readFully().contentEquals(bytes)) { "Fixture write did not commit" }
    }

    private fun apkDigest(): String {
        val digest = MessageDigest.getInstance("SHA-256")
        File(context.applicationInfo.sourceDir).inputStream().use { input ->
            val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
            while (true) {
                val count = input.read(buffer)
                if (count == -1) break
                digest.update(buffer, 0, count)
            }
        }
        return android.util.Base64.encodeToString(digest.digest(), android.util.Base64.NO_WRAP)
    }

    private fun usableKeyFingerprint(peer: Peer): String {
        val store = transferKeyStore()
        val certificate = requireNotNull(store.getCertificate(peer.alias)) { "Pairing certificate is missing" }
        val key = requireNotNull(store.getKey(peer.alias, null) as? PrivateKey) { "Pairing key is missing" }
        val challenge = "Sira verification pairing continuity".toByteArray()
        val signature = Signature.getInstance("SHA256withECDSA").apply {
            initSign(key)
            update(challenge)
        }.sign()
        assertTrue("Pairing key must still sign for its certificate", Signature.getInstance("SHA256withECDSA").apply {
            initVerify(certificate.publicKey)
            update(challenge)
        }.verify(signature))
        return android.util.Base64.encodeToString(
            MessageDigest.getInstance("SHA-256").digest(certificate.publicKey.encoded), android.util.Base64.NO_WRAP,
        )
    }

    @Test fun prepareVerificationUpgrade() {
        requireUpgradeVerification()
        check(!upgradeState.baseFile.exists()) { "Use a fresh disposable verification install" }
        val note = requireNotNull(InstrumentationRegistry.getArguments().getString("upgradeNote"))
        val peer = requireNotNull(PairDevice.load(context)) { "Pair and refresh the verification app first" }
        check(peer.certificate != null) { "Use a certificate-backed verification pairing" }
        val page = runBlocking { LibraryMirror.read(context, peer, note, null, 0) }
        val anchor = page.passages.first().anchor
        val fingerprint = usableKeyFingerprint(peer)
        val draftId = DraftStore(context).use { drafts ->
            val draft = drafts.load()
            assertEquals(newer, draft.comment)
            draft.id
        }
        ReadingHistory(context, peer).apply {
            remember(note, page.revision, 0, anchor, 7)
        }
        // Flush ReadingHistory's asynchronous preference writes before the package is replaced.
        check(context.getSharedPreferences("reading", Context.MODE_PRIVATE).edit().commit())
        upgradeState.writeFixture(JSONObject()
            .put("apk", apkDigest()).put("library", peer.libraryId).put("key", fingerprint)
            .put("draft", draftId).put("note", note).put("revision", page.revision).put("anchor", anchor)
            .toString().toByteArray())
    }

    private fun assertUpgradeStores(expected: JSONObject, peer: Peer) {
        assertTrue("Paired library changed", expected.getString("library") == peer.libraryId)
        assertTrue("Pairing key changed", expected.getString("key") == usableKeyFingerprint(peer))
        val note = expected.getString("note")
        val revision = expected.getString("revision")
        val anchor = expected.getString("anchor")
        val page = runBlocking { LibraryMirror.read(context, peer, note, revision, 0) }
        assertEquals(revision, page.revision)
        assertEquals(anchor, page.passages.first().anchor)
        ReadingHistory(context, peer).apply {
            assertEquals(revision to 0, resume(note))
            assertEquals(anchor to 7, position(note, revision, 0))
        }
        DraftStore(context).use { drafts ->
            val draft = drafts.load()
            assertTrue("Synthetic draft was lost or changed",
                expected.getString("draft") == draft.id && newer == draft.comment)
        }
    }

    @Test fun verifyVerificationUpgrade() {
        requireUpgradeVerification()
        val expected = JSONObject(upgradeState.readFully().toString(Charsets.UTF_8))
        assertTrue("Install a different verification APK with adb install -r first",
            expected.getString("apk") != apkDigest())
        val peer = requireNotNull(PairDevice.load(context))
        assertTrue("Receiver certificate is missing", peer.certificate != null)
        assertUpgradeStores(expected, peer)
    }

    @Test fun interruptedVerificationPairingMigration() {
        requireUpgradeVerification()
        val expected = JSONObject(upgradeState.readFully().toString(Charsets.UTF_8))
        val current = requireNotNull(PairDevice.load(context))
        check(current.certificate != null) { "A current verification pairing is required" }
        assertUpgradeStores(expected, current)
        val file = AtomicFile(File(context.noBackupFilesDir, "transfer-peer.json"))
        val currentBytes = file.readFully()
        val legacy = JSONObject(currentBytes.toString(Charsets.UTF_8)).apply { remove("certificate") }
        try {
            file.writeFixture(legacy.toString().toByteArray())
            // Stage the replacement but close it without either publishing it or rolling it back.
            file.startWrite().use {
                it.write(currentBytes)
                it.fd.sync()
            }
            val recovered = requireNotNull(PairDevice.load(context))
            assertTrue("The committed legacy peer must survive an unpublished replacement",
                recovered == current.copy(certificate = null))
            assertUpgradeStores(expected, recovered)
        } finally {
            file.writeFixture(currentBytes)
        }
        assertTrue("Current verification peer was not restored", PairDevice.load(context) == current)
    }

    private val media = listOf("photo" to "photo.png", "audio" to "audio.wav")
    private val reviewed = "Reviewed offline passage"
    private val newer = "Keep this newer draft"

    private fun prepareCapture() {
        check(!File(context.filesDir, "library").exists() && PairDevice.load(context) == null)
        DraftStore(context).use { drafts ->
            val parts = media.map { (role, name) ->
                val file = File(context.cacheDir, name)
                InstrumentationRegistry.getInstrumentation().context.assets.open("media/$name").use { source ->
                    file.outputStream().use { source.copyTo(it) }
                }
                stageImport(drafts.staging, role, file::inputStream)
            }
            val draft = drafts.load().copy(parts = parts, comment = "Uncorrected passage")
            drafts.persist(drafts.save(draft).copy(comment = newer))
            val original = drafts.inbox().single()
            assertEquals(draft.id, drafts.correct(original, draft.copy(comment = reviewed), "offline-review"))
        }
    }

    private fun verifyCapture(): String = DraftStore(context).use { drafts ->
        assertEquals(newer, drafts.load().comment)
        val capture = drafts.inbox().single()
        assertEquals(reviewed, capture.comment)
        for ((role, name) in media) {
            assertFalse(File(context.cacheDir, name).exists())
            val part = capture.parts.single { it.role == role }
            val file = File(part.path)
            assertEquals(part, finalizePart(file, role))
            InstrumentationRegistry.getInstrumentation().context.assets.open("media/$name").use {
                assertArrayEquals(it.readBytes(), file.readBytes())
            }
        }
        capture.id
    }

    private fun requireOfflineVerification() {
        org.junit.Assume.assumeTrue(InstrumentationRegistry.getArguments().getString("hardware") == "true")
        check(context.packageName == "app.sira.android.verification")
        check(android.provider.Settings.Global.getInt(context.contentResolver,
            android.provider.Settings.Global.AIRPLANE_MODE_ON) == 1)
        check(PairDevice.load(context) == null)
    }

    @Test fun prepareOfflineCapture() {
        requireOfflineVerification()
        prepareCapture()
    }

    @Test fun reopenOfflineCapture() {
        requireOfflineVerification()
        verifyCapture()
    }

    @Test fun pairedTransfer() {
        org.junit.Assume.assumeTrue(InstrumentationRegistry.getArguments().getString("hardware") == "true")
        check(context.packageName == "app.sira.android.verification")
        val enrollment = File(context.dataDir, "enrollment")
        val (details, otherMac) = enrollment.readLines()
        enrollment.delete()
        val root = File(context.filesDir, "library")
        check(PairDevice.load(context) == null)
        val prepared = InstrumentationRegistry.getArguments().getString("prepared") == "true"
        if (!prepared) {
            prepareCapture()
            media.forEach { (_, name) -> check(File(context.cacheDir, name).delete()) }
        }
        val id = verifyCapture()
        var keepForOfflineCheck = false
        try {
            val origin = installationId(context)
            val wrong = JSONObject(details).put("pin", "0".repeat(64)).toString()
            assertTrue(runCatching { PairDevice.pair(context, wrong, origin) }.isFailure)
            assertEquals(JSONObject(details).getString("endpoint"), enrollmentAddress(details))
            assertThrows(SSLHandshakeException::class.java) { PairDevice.pair(context, otherMac, origin) }
            assertNull(PairDevice.load(context))
            val peer = PairDevice.pair(context, details, origin)
            val file = File(context.noBackupFilesDir, "transfer-peer.json")
            val legacy = JSONObject(file.readText()).apply { remove("certificate") }.toString()
            file.writeText(legacy)
            val previous = requireNotNull(PairDevice.load(context))
            assertEquals(peer.copy(certificate = null), previous)
            val other = JSONObject(details).put("library_id", java.util.UUID.randomUUID()).toString()
            for (invalid in listOf(otherMac, other, wrong, JSONObject(details).put("certificate", "bad").toString())) {
                assertThrows(IllegalArgumentException::class.java) { PairDevice.upgrade(context, previous, invalid) }
                assertEquals(legacy, file.readText())
            }
            assertEquals(peer, PairDevice.upgrade(context, previous, details))
            assertEquals(peer, PairDevice.load(context))
            assertThrows(IllegalArgumentException::class.java) { PairDevice.upgrade(context, previous, details) }
            runBlocking { assertEquals(Refresh.DENIED, LibraryMirror.refresh(context, peer)) }
            Store.open(root.path).use { store ->
                store.assignDestination(id, peer.libraryId)
                assertTrue(store.claimTransfer(id, peer.libraryId, false))
                // Close without recording the response: the Mac already committed.
                TransferClient.send(peer, store.readCapture(id), File(root, "assets"))
            }
            kotlinx.coroutines.runBlocking {
                Store.open(root.path).use { store ->
                    val interrupted = TransferWorker.runSync(store, peer, true, { PairDevice.load(context) },
                        { throw IOException("Upload unavailable") }) { LibraryMirror.refresh(context, peer) }
                    assertEquals(SyncOutcome(Delivery.RETRY, 0, Refresh.UPDATED), interrupted)
                    assertEquals(listOf(id), store.pendingTransfers(0L, null).ids)
                }
                val reply = JSONObject(LibraryMirror.query(context, """{"operation":"read","arguments":{"id":"$id"}}"""))
                assertEquals(peer.libraryId, reply.getString("library_id"))
                val capture = reply.getJSONObject("result")
                assertEquals(reviewed, capture.getJSONObject("metadata").getString("comment"))
                val digest = capture.getJSONArray("assets").getJSONObject(0).getString("digest")
                val cached = File(requireNotNull(LibraryMirror.fetch(context, digest)))
                assertArrayEquals(File(root, "assets/$digest").readBytes(), cached.readBytes())
                assertEquals(SyncOutcome(Delivery.COMPLETE, 1, Refresh.UPDATED), TransferWorker.syncNow(context))
                Store.open(root.path).use {
                    assertEquals(TransferStatus.DELIVERED, it.transferStatuses(listOf(id), peer.libraryId)[id])
                }
            }
            Store.open(root.path).use {
                assertTrue(it.pendingTransfers(0L, null).ids.isEmpty())
                assertEquals(1, org.json.JSONArray(it.listInbox()).length())
            }
            assertEquals(id, verifyCapture())
            keepForOfflineCheck = InstrumentationRegistry.getArguments().getString("offlineCheck") == "true"
        } finally {
            if (!keepForOfflineCheck) {
                PairDevice.forget(context)
                assertFalse(File(context.noBackupFilesDir, "library-mirror").exists())
                root.deleteRecursively()
            }
        }
    }

    @Test fun resumeAfterNetworkSwitch() {
        val endpoint = InstrumentationRegistry.getArguments().getString("resumeEndpoint")
        org.junit.Assume.assumeNotNull(endpoint)
        check(context.packageName == "app.sira.android.verification")
        val peer = requireNotNull(PairDevice.load(context))
        val manager = androidx.work.WorkManager.getInstance(context)
        val queued = manager.getWorkInfosForUniqueWork("deliver-${peer.libraryId}").get()
        assertTrue(queued.any { !it.state.isFinished && it.runAttemptCount > 0 })
        PairDevice.changeEndpoint(context, requireNotNull(endpoint))
        val deadline = android.os.SystemClock.elapsedRealtime() + 300_000
        Store.open(File(context.filesDir, "library").path).use { store ->
            val thought = store.pendingTransfers(0L, null).ids.single()
            while (store.transferState(thought) != "delivered") {
                check(android.os.SystemClock.elapsedRealtime() < deadline) { "Background retry timed out" }
                Thread.sleep(500)
            }
            assertEquals(TransferStatus.DELIVERED, store.transferStatuses(listOf(thought), peer.libraryId)[thought])
        }
    }

    @Test fun replaceVerificationPairing() {
        org.junit.Assume.assumeTrue(InstrumentationRegistry.getArguments().getString("replace") == "true")
        check(context.packageName == "app.sira.android.verification")
        val previous = requireNotNull(PairDevice.load(context))
        val file = File(context.dataDir, "enrollment")
        val enrollment = file.readText()
        check(file.delete())
        val root = File(context.filesDir, "library")
        try {
            val replacement = PairDevice.pair(context, enrollment, installationId(context))
            assertNotEquals(previous.libraryId, replacement.libraryId)
            assertFalse(transferKeyStore().containsAlias(previous.alias))
            assertFalse(File(context.noBackupFilesDir, "library-mirror").exists())
            DraftStore(context).use { store ->
                assertEquals(newer, store.load().comment)
                assertEquals(setOf(reviewed, "Compare this with the resolver log."), store.inbox().map { it.comment }.toSet())
            }
            assertEquals(0, runBlocking { TransferWorker.syncNow(context) }.delivered)
        } finally {
            PairDevice.forget(context)
            check(root.deleteRecursively())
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
                val peer = Peer("https://localhost:443", destination, "0".repeat(64), "test")
                val result = runBlocking {
                    TransferWorker.runSync(store, peer, true, { peer }, { wrong.toString() },
                        delivered = { fail("Invalid receipt must not notify") }) { Refresh.SKIPPED }
                }
                assertEquals(Delivery.ATTENTION, result.delivery)
                assertFalse(store.claimTransfer(id, destination, false))
                assertEquals(listOf(id), store.pendingTransfers(0L, null).ids)
                assertTrue(store.readCapture(id).contains("Keep this note"))
            }
        } finally { root.deleteRecursively() }
    }
}
