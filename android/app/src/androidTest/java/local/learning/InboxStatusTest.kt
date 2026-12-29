package local.learning

import androidx.test.ext.junit.runners.AndroidJUnit4
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.learning_bridge.TransferStatus

@RunWith(AndroidJUnit4::class)
class InboxStatusTest {
    @Test fun visibleRowUpdatesWhenStatusRecoversAndDeliveryRetries() = runBlocking {
        withTimeout(5_000) {
            val id = "visible-capture"
            val visible = MutableStateFlow(listOf(id))
            val changes = MutableStateFlow(0L)
            val active = MutableStateFlow<String?>(null)
            val stored = MutableStateFlow<TransferStatus?>(null)
            val paired = MutableStateFlow(false)
            val updates = Channel<String>()
            val observer = launch {
                inboxStatusUpdates(visible, changes, active) { ids ->
                    val statuses = stored.value?.let { status -> ids.associateWith { status } }.orEmpty()
                    InboxTransferSnapshot(statuses, paired.value)
                }.collect { updates.send(it.getValue(id)) }
            }
            try {
                assertEquals("Status unavailable", updates.receive())
                stored.value = TransferStatus.ATTENTION
                changes.value++
                assertEquals("Unpaired", updates.receive())
                paired.value = true
                changes.value++
                assertEquals("Needs attention", updates.receive())
                stored.value = TransferStatus.PENDING
                changes.value++
                assertEquals("Pending", updates.receive())
                active.value = id
                assertEquals("Sending", updates.receive())
                stored.value = TransferStatus.DELIVERED
                paired.value = false
                changes.value++
                assertEquals("Delivered to Mac", updates.receive())
            } finally {
                observer.cancel()
            }
        }
    }
}
