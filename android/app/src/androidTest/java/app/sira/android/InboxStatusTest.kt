package app.sira.android

import org.junit.Assert.assertEquals
import org.junit.Test
import uniffi.learning_bridge.TransferStatus

class InboxStatusTest {
    @Test fun receiptSurvivesUnpairingAndOnlyActiveTransfersShowSending() {
        assertEquals("Delivered to Mac", inboxSyncStatus(TransferStatus.DELIVERED, false, false))
        assertEquals("Unpaired", inboxSyncStatus(TransferStatus.PENDING, false, false))
        assertEquals("Pending", inboxSyncStatus(TransferStatus.PENDING, true, false))
        assertEquals("Sending", inboxSyncStatus(TransferStatus.PENDING, true, true))
        assertEquals("Needs attention", inboxSyncStatus(TransferStatus.ATTENTION, true, false))
    }
}
