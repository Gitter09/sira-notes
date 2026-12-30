package app.sira.android

import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Test

class LibraryTest {
    @Test fun positionsFollowRevisionsAndNeverCrossPairings() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        check(context.packageName == "app.sira.android.verification" && PairDevice.load(context) == null)
        val peer = Peer("https://localhost:443", "library", "0".repeat(64), "old")
        val history = ReadingHistory(context, peer)
        try {
            history.remember("dns", "rev1", 20, "block5", 37)
            history.toggle("dns")
            history.refresh = Refresh.DENIED
            val reopened = ReadingHistory(context, peer)
            assertEquals("block5" to 37, reopened.position("dns", "rev1", 20))
            assertNull(reopened.position("dns", "rev2", 20))
            assertNull(reopened.position("dns", "rev1", 0))
            assertEquals(Refresh.DENIED, reopened.refresh)
            val replacement = ReadingHistory(context, peer.copy(alias = "new"))
            assertNull(replacement.resume("dns"))
            assertTrue(replacement.pins.isEmpty())
            repeat(16) { history.remember("note$it", "v1", 0, "first", 0) }
            assertNull(history.resume("dns"))
            assertEquals(listOf("dns"), history.pins)
            history.toggle("dns")
            assertTrue(history.pins.isEmpty())
            assertEquals("note15", history.recent.first())
        } finally {
            LibraryMirror.wipe(context)
        }
        assertTrue(history.pins.isEmpty() && history.recent.isEmpty())
    }
}
