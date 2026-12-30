package local.learning

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.isDisplayed
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class InboxTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Test fun unpairedCaptureRemainsInLocalHistoryWhenFiltersChange() = withFreshLibrary { root ->
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val comment = "Offline capture kept on this phone"
        DraftStore(context, root).use { store -> store.save(store.load().copy(comment = comment)) }

        ActivityScenario.launch(MainActivity::class.java).use {
            awaitText("Inbox")
            compose.onNodeWithText("Inbox").performClick()
            awaitText(comment)
            compose.onNodeWithText("Sync: Unpaired").assertIsDisplayed()
            compose.onNodeWithText("Review: Unknown").assertIsDisplayed()
            compose.onNodeWithText("Retry all pending").assertDoesNotExist()

            selectFilter("Pending")
            awaitText(comment)
            for (filter in listOf("Delivered", "Processed", "Archived")) {
                selectFilter(filter)
                awaitText(if (filter == "Delivered") "No delivered captures."
                    else "Mac review unknown. Refresh an authorized library to see results.")
                compose.onNodeWithText(comment).assertDoesNotExist()
            }
            selectFilter("All")
            awaitText(comment)
        }
    }

    private fun selectFilter(label: String) {
        compose.onNodeWithText(label).performScrollTo().performClick().assertIsSelected()
    }

    private fun awaitText(text: String) {
        compose.waitUntil(10_000) { compose.onNodeWithText(text).isDisplayed() }
    }
}
