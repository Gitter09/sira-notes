package app.sira.android

import android.app.Notification
import android.app.NotificationManager
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.isDisplayed
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class DeliveryNotificationTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Test fun warmDeliveryIntentsOpenTheirOwnCapturesAndRestoreLibraryOnBack() = withFreshLibrary { root ->
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val firstComment = "First synthetic delivery comment"
        val secondComment = "Second synthetic delivery comment"
        val (firstId, secondId) = DraftStore(context, root).use { store ->
            val first = store.load().copy(comment = firstComment)
            val second = store.save(first).copy(comment = secondComment)
            store.save(second)
            first.id to second.id
        }

        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            awaitText("Library")
            val first = deliveryIntent(context, firstId)
            val second = deliveryIntent(context, secondId)

            second.send()
            assertCapture(secondComment, firstComment)
            first.send()
            assertCapture(firstComment, secondComment)

            scenario.recreate()
            assertCapture(firstComment, secondComment)
            compose.onNodeWithText("Back").performClick()
            awaitText("Library")
            compose.onNodeWithText("Inbox capture").assertDoesNotExist()
        }
    }

    @Test fun warmDeliveryIntentForMissingCaptureShowsUnavailable() = withFreshLibrary {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        ActivityScenario.launch(MainActivity::class.java).use {
            awaitText("Library")
            deliveryIntent(context, "01944160-0000-7000-8000-000000000009").send()
            awaitText("Capture unavailable")
        }
    }

    @Test fun optInPostsPrivateNotificationAndOpensCapture() = withFreshLibrary { root ->
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val manager = requireNotNull(context.getSystemService(NotificationManager::class.java))
        assumeTrue("Requires Android notification permission", manager.areNotificationsEnabled())
        val comment = "Private synthetic comment"
        val id = DraftStore(context, root).use { store ->
            val draft = store.load().copy(comment = comment)
            store.save(draft)
            draft.id
        }
        ActivityScenario.launch(MainActivity::class.java).use {
            awaitText("Library")
            compose.onNodeWithText("Settings").performClick()
            val toggle = compose.onNodeWithText("Delivery notifications")
            assertFalse(deliveryEnabled(context))
            notifyDelivery(context, id)
            assertFalse(manager.activeNotifications.any { it.tag == id })
            toggle.performClick()
            try {
                notifyDelivery(context, id)
                compose.waitUntil(5_000L) { manager.activeNotifications.any { it.tag == id } }
                val posted = manager.activeNotifications.single { it.tag == id }.notification
                assertEquals("Capture delivered to Mac", posted.extras.getString(Notification.EXTRA_TITLE))
                assertEquals("View in Inbox", posted.extras.getString(Notification.EXTRA_TEXT))
                posted.contentIntent.send()
                awaitText(comment)
                compose.onNodeWithText("Back").performClick()
                awaitText("Settings")
            } finally {
                manager.cancel(id, 1)
                if (toggle.isDisplayed()) toggle.performClick()
            }
        }
    }

    private fun assertCapture(comment: String, otherComment: String) {
        awaitText(comment)
        compose.onNodeWithText("Inbox capture").assertIsDisplayed()
        compose.onNodeWithText(otherComment).assertDoesNotExist()
    }

    private fun awaitText(text: String) {
        // A pending intent can briefly pause the host before onNewIntent resumes it.
        val nodes = compose.onAllNodesWithText(text)
        compose.waitUntil(10_000L) {
            nodes.fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
        }
        compose.onNodeWithText(text).assertIsDisplayed()
    }
}
