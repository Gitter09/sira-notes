package app.sira.android

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.security.MessageDigest
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.learning_bridge.BridgeException
import uniffi.learning_bridge.Store

@RunWith(AndroidJUnit4::class)
class BridgeTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val media = listOf("media/photo.png", "media/audio.wav")

    @Test
    fun committedMirrorRemainsReadableUntilCleanupCanRetry() {
        val root = File(instrumentation.targetContext.cacheDir, "mirror-${UUID.randomUUID()}")
        val library = "01944160-0000-7000-8000-000000000009"
        val stale = File(root, "assets/${"a".repeat(64)}")
        try {
            uniffi.learning_bridge.LibraryMirror.open(root.path, library).use { mirror ->
                val key = MessageDigest.getInstance("SHA-256").digest(mirror.inventory())
                    .joinToString("") { "%02x".format(it) }
                val delta = """{"format":1,"library":"$library","sequence":0,"base":"$key","target":"$key","remove":[],"add":[]}"""
                check(stale.mkdir())
                assertEquals(uniffi.learning_bridge.MirrorCommit.CLEANUP_PENDING, mirror.applyDelta(delta.toByteArray()))
            }
            uniffi.learning_bridge.LibraryMirror.open(root.path, library).use { mirror ->
                assertEquals(library, JSONObject(mirror.query("""{"operation":"status"}""")).getString("library_id"))
            }
            check(stale.delete())
            stale.writeText("obsolete")
            uniffi.learning_bridge.LibraryMirror.open(root.path, library).use {
                assertTrue(!stale.exists())
            }
        } finally {
            root.deleteRecursively()
        }
    }

    @Test
    fun captureAndMediaSurviveReopening() = withLibrary { root, manifest ->
        val expected = JSONObject(manifest)
        val id = expected.getString("id")
        val expectedAssets = expected.getJSONArray("assets")
        val store = Store.init(root.absolutePath)
        try {
            val staged = stageMedia(File(root, "staging"))
            val result = JSONObject(store.saveCapture(manifest, staged, UUID.randomUUID().toString()))
            assertEquals(id, result.getString("id"))
            assertTrue(result.getLong("version") > 0)
        } finally {
            store.destroy()
        }

        val reopened = Store.open(root.absolutePath)
        try {
            val inbox = JSONArray(reopened.listInbox())
            assertEquals(1, inbox.length())
            assertEquals(id, inbox.getJSONObject(0).getString("id"))
            assertEquals(listOf(id), reopened.pendingTransfers(0L, null).ids)

            val saved = JSONObject(reopened.readCapture(id))
            assertEquals(id, saved.getString("id"))
            val savedAssets = saved.getJSONArray("assets")
            assertEquals(media.size, expectedAssets.length())
            assertEquals(expectedAssets.length(), savedAssets.length())
            for (index in media.indices) {
                val digest = expectedAssets.getJSONObject(index).getString("digest")
                assertEquals(digest, savedAssets.getJSONObject(index).getString("digest"))
                val bytes = File(root, "assets/$digest").readBytes()
                val hash = MessageDigest.getInstance("SHA-256").digest(bytes)
                assertEquals(digest, hash.joinToString("") { "%02x".format(it) })
            }
        } finally {
            reopened.destroy()
        }
    }

    @Test
    fun captureRejectsMediaOutsideStaging() = withLibrary { root, manifest ->
        val store = Store.init(root.absolutePath)
        try {
            val staged = stageMedia(File(root, "staging")).toMutableList()
            val outside = File(root, "outside.png")
            File(staged[0]).copyTo(outside)
            staged[0] = outside.absolutePath
            try {
                store.saveCapture(manifest, staged, UUID.randomUUID().toString())
                fail("Expected the bridge to reject media outside staging")
            } catch (error: Exception) {
                if (error !is BridgeException.Invalid) throw error
            }
            assertEquals(0, JSONArray(store.listInbox()).length())
            assertTrue(store.pendingTransfers(0L, null).ids.isEmpty())
        } finally {
            store.destroy()
        }
    }

    private fun stageMedia(staging: File): List<String> = media.map { asset ->
        val file = File(staging, asset.substringAfterLast('/'))
        instrumentation.context.assets.open(asset).use { input ->
            file.outputStream().use { output -> input.copyTo(output) }
        }
        file.absolutePath
    }

    private fun withLibrary(test: (File, String) -> Unit) {
        val workspace = File(instrumentation.targetContext.cacheDir, "bridge-${UUID.randomUUID()}")
        check(workspace.mkdir())
        try {
            val manifest = instrumentation.context.assets.open("capture-media-v1.json")
                .bufferedReader().use { it.readText() }
            test(File(workspace, "library"), manifest)
        } finally {
            workspace.deleteRecursively()
        }
    }
}
