package app.sira.android

import android.net.Uri
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.ByteArrayInputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.nio.file.Files
import java.security.MessageDigest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ImportTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    @Test
    fun privatePhotoKeepsOriginalBytesAfterSourceRemoval() = withStaging { root, staging ->
        val source = File(root, "source")
        instrumentation.context.assets.open("media/photo.png").use { input ->
            source.outputStream().use { input.copyTo(it) }
        }
        val expected = digest(source)
        val size = source.length()
        val part = stageImport(staging, "photo", source::inputStream)
        assertTrue(source.delete())
        val saved = File(part.path)
        assertEquals(staging.canonicalFile, saved.parentFile?.canonicalFile)
        assertEquals(expected, digest(saved))
        assertEquals(expected, part.digest)
        assertEquals(size, part.size)
        assertEquals("image/png", part.mediaType)
    }

    @Test
    fun audioTypeComesFromBytes() = withStaging { _, staging ->
        val part = stageImport(staging, "audio") {
            instrumentation.context.assets.open("media/audio.wav")
        }
        assertEquals("audio/wav", part.mediaType)
        assertEquals("26e1cada3e2b7a85c5784e974f3e563ac7abd6dba50d6a13edb03f0b3fdc7e04", part.digest)
    }

    @Test
    fun revokedSourceLeavesNoPrivateCopy() = withStaging { _, staging ->
        assertThrows(SecurityException::class.java) {
            stageImport(staging, "photo") { throw SecurityException("URI permission revoked") }
        }
        assertStagingEmpty(staging)
    }

    @Test
    fun localFileUriCannotReadPrivateFiles() = withStaging { root, staging ->
        val privatePhoto = File(root, "private.png")
        instrumentation.context.assets.open("media/photo.png").use { input ->
            privatePhoto.outputStream().use { input.copyTo(it) }
        }
        assertThrows(IllegalArgumentException::class.java) {
            importFile(instrumentation.targetContext, Uri.fromFile(privatePhoto), staging, "photo")
        }
        assertStagingEmpty(staging)
        assertTrue(privatePhoto.isFile)
    }

    @Test
    fun contentUriWithoutGrantLeavesNoPrivateCopy() = withStaging { _, staging ->
        assertThrows(SecurityException::class.java) {
            importFile(instrumentation.targetContext, Uri.parse("content://app.sira.android.ungranted/photo"), staging, "photo")
        }
        assertStagingEmpty(staging)
    }

    @Test
    fun emptyInvalidAndTruncatedImagesAreRejected() = withStaging { _, staging ->
        val png = instrumentation.context.assets.open("media/photo.png").use { it.readBytes() }
        for (bytes in listOf(byteArrayOf(), byteArrayOf(1, 2, 3), png.copyOf(png.size - 12))) {
            assertThrows(IOException::class.java) {
                stageImport(staging, "photo") { ByteArrayInputStream(bytes) }
            }
            assertStagingEmpty(staging)
        }
    }

    @Test
    fun finalizedPartCannotFollowSymlink() = withStaging { root, staging ->
        val source = File(root, "photo.png")
        instrumentation.context.assets.open("media/photo.png").use { input ->
            source.outputStream().use { input.copyTo(it) }
        }
        val link = File(staging, "link")
        Files.createSymbolicLink(link.toPath(), source.toPath())
        assertThrows(IOException::class.java) { finalizePart(link, "photo") }
        assertTrue(source.isFile)
    }

    @Test
    fun oversizedStreamStopsAtLimitAndLeavesNoPrivateCopy() = withStaging { _, staging ->
        val limit = 256L * 1024 * 1024
        var bytesRead = 0L
        val input = object : InputStream() {
            override fun read(): Int = error("Expected buffered reads")
            override fun read(bytes: ByteArray, offset: Int, length: Int): Int {
                bytesRead += length
                return length
            }
        }
        val failure = assertThrows(IOException::class.java) { stageImport(staging, "photo") { input } }
        assertTrue(failure.message.orEmpty().contains("256 MiB"))
        assertEquals(limit + 1, bytesRead)
        assertStagingEmpty(staging)
    }

    @Test
    fun interruptedCopyClosesSourceAndOnlyRemovesPartialCopy() = withStaging { _, staging ->
        val prior = File(staging, "prior").apply { writeText("keep me") }
        var started = false
        var closed = false
        val input = object : InputStream() {
            override fun read(): Int = error("Expected buffered reads")
            override fun read(bytes: ByteArray, offset: Int, length: Int): Int {
                if (started) throw IOException("Provider disconnected")
                started = true
                return 4
            }
            override fun close() { closed = true }
        }
        val failure = assertThrows(IOException::class.java) { stageImport(staging, "photo") { input } }
        assertEquals("Provider disconnected", failure.message)
        assertTrue(closed)
        assertEquals(listOf(prior.name), staging.list()?.toList())
        assertEquals("keep me", prior.readText())
    }

    private fun assertStagingEmpty(staging: File) {
        assertFalse(staging.listFiles().orEmpty().any())
    }

    private fun digest(file: File): String = MessageDigest.getInstance("SHA-256")
        .digest(file.readBytes()).joinToString("") { "%02x".format(it) }

    private fun withStaging(run: (File, File) -> Unit) {
        val root = Files.createTempDirectory(instrumentation.targetContext.cacheDir.toPath(), "import-test-").toFile()
        try {
            val staging = File(root, "staging")
            assertTrue(staging.mkdir())
            run(root, staging)
        } finally {
            root.deleteRecursively()
        }
    }
}
