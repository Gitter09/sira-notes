package app.sira.android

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
            compose.onNodeWithText("Retry all pending").assertDoesNotExist()
            compose.onNodeWithText(comment).performClick()
            val status = compose.onNodeWithText("Unpaired · ", substring = true)
            compose.waitUntil(10_000) { status.isDisplayed() }
            compose.onNodeWithText("Review: Unknown").assertIsDisplayed()
            compose.onNodeWithText("Back").performClick()

            selectFilter("Pending")
            awaitText(comment)
            selectFilter("Delivered")
            awaitText("No delivered captures.")
            compose.onNodeWithText(comment).assertDoesNotExist()
            for ((menu, filter) in listOf("More" to "Processed", "Processed" to "Archived")) {
                selectFilter(menu)
                compose.onNodeWithText(filter).performClick()
                compose.onNodeWithText(filter).assertIsDisplayed()
                awaitText("Mac review unknown. Refresh an authorized library to see results.")
                compose.onNodeWithText(comment).assertDoesNotExist()
            }
            selectFilter("All")
            awaitText(comment)
        }
    }

    private fun selectFilter(label: String) {
        compose.onNodeWithText(label).performScrollTo().performClick()
        if (label in listOf("All", "Pending", "Delivered")) compose.onNodeWithText(label).assertIsSelected()
    }

    private fun awaitText(text: String) {
        compose.waitUntil(10_000) { compose.onNodeWithText(text).isDisplayed() }
    }
}
