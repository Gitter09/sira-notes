package app.sira.android

import java.io.ByteArrayOutputStream
import java.io.IOException
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.fail
import org.junit.Test

class LibraryMirrorTest {
    @Test fun assetAtLimitCanBeDownloaded() {
        val bytes = byteArrayOf(0, 1, -1)
        val stage = ByteArrayOutputStream()
        bytes.inputStream().copyMirrorAsset(stage, 3)
        assertArrayEquals(bytes, stage.toByteArray())
    }

    @Test fun oversizedAssetIsRejected() {
        val stage = ByteArrayOutputStream()
        try {
            ByteArray(4).inputStream().copyMirrorAsset(stage, 3)
            fail("Accepted an oversized asset")
        } catch (_: IOException) {
            assertArrayEquals(byteArrayOf(), stage.toByteArray())
        }
    }
}
