package app.sira.android

import android.content.Intent
import android.content.pm.ShortcutManager
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDisplayed
import androidx.compose.ui.test.isFocused
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.hasScrollToIndexAction
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.io.File
import org.junit.Assert.assertFalse
import org.junit.Assume.assumeTrue
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class NavigationTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Test fun offlineLibraryAfterTransfer() {
        assumeTrue(InstrumentationRegistry.getArguments().getString("offlineCheck") == "true")
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        check(context.packageName == "app.sira.android.verification")
        try {
            ActivityScenario.launch(MainActivity::class.java).use { scenario ->
                // After an upgrade the note appears in both Continue reading and Browse.
                val title = compose.onAllNodesWithText("DNS cache lifetime").onFirst()
                compose.waitUntil(10_000L) { title.isDisplayed() }
                compose.onNodeWithText("Collections").performClick()
                val collection = compose.onNodeWithText("Networking")
                compose.waitUntil(10_000L) { collection.isDisplayed() }
                collection.performClick()
                compose.onNodeWithText("Search this collection").performTextInput("old address")
                compose.waitUntil(10_000L) { title.isDisplayed() }
                compose.onNodeWithText("All collections").performClick()
                compose.onNodeWithText("All").performClick()
                val search = compose.onNodeWithText("Search offline library")
                search.performTextInput("old address")
                val passage = hasText("The old address remains cached until the TTL expires.")
                val hit = compose.onNode(passage and hasClickAction())
                compose.waitUntil(10_000L) { hit.isDisplayed() }
                hit.performClick()
                val preview = compose.onNode(passage)
                compose.waitUntil(10_000L) { preview.isDisplayed() }
                compose.onNodeWithText("Reader options").performClick()
                compose.onNodeWithText("Increase line spacing").performClick()
                androidx.test.espresso.Espresso.pressBack()
                val marker = "Resolver step 10: compare the expiry time with the response."
                compose.onNode(hasScrollToIndexAction()).performScrollToNode(hasText(marker))
                compose.onNodeWithText(marker).assertIsDisplayed()
                compose.onNodeWithText("Reader options").performClick()
                compose.onNodeWithText("Search library").performClick()
                compose.onNodeWithText("Search offline library").performTextInput("old address")
                compose.waitUntil(10_000L) { hit.isDisplayed() }
                compose.onNodeWithText("Pin").performClick()
                compose.onNodeWithText("Return to reading").performClick()
                compose.waitUntil(10_000L) { compose.onNodeWithText(marker).isDisplayed() }
                compose.onNodeWithText("Capture a thought").performClick()
                compose.onNodeWithText("My observation").assertIsDisplayed()
                compose.onNodeWithText("Back to reading").performClick()
                scenario.recreate()
                compose.waitUntil(10_000L) { compose.onNodeWithText(marker).isDisplayed() }
                compose.onNodeWithText("Back").performClick()
                compose.waitUntil(10_000L) { hit.isDisplayed() }
                compose.onNodeWithText("old address").assertIsDisplayed()
                compose.onNodeWithText("Unpin").assertIsDisplayed()
                search.performTextInput(" unmatched")
                val empty = compose.onNodeWithText("No matches in the offline library.")
                compose.waitUntil(10_000L) { empty.isDisplayed() }
                search.performTextReplacement("Reviewed offline passage")
                val original = compose.onNode(hasText("Reviewed offline passage", substring = true) and hasClickAction() and !hasSetTextAction())
                compose.waitUntil(10_000L) { original.isDisplayed() }
                original.performClick()
                compose.waitUntil(10_000L) { compose.onNodeWithText("Reader options").isDisplayed() }
                compose.waitUntil(10_000L) { compose.onNode(hasScrollToIndexAction()).isDisplayed() }
                compose.onNode(hasScrollToIndexAction()).performScrollToNode(hasText("audio"))
                val missing = compose.onNodeWithText("Download original")
                compose.waitUntil(10_000L) { missing.isDisplayed() }
                compose.onNodeWithText("Back").performClick()
                compose.onNodeWithText("Inbox").performClick()
                val row = compose.onNode(hasText("Reviewed offline passage") and hasClickAction())
                compose.waitUntil(10_000L) { row.isDisplayed() }
                row.performClick()
                val linked = compose.onNodeWithText("Open resulting note")
                compose.waitUntil(10_000L) { linked.isDisplayed() }
                linked.performClick()
                val explanation = compose.onNodeWithText("An offline explanation")
                compose.waitUntil(10_000L) { explanation.isDisplayed() }
                compose.onNodeWithText("Reader options").performClick()
                compose.onNodeWithText("Connections").performClick()
                compose.waitUntil(10_000L) { compose.onNodeWithText("Reading revision", substring = true).isDisplayed() }
                androidx.test.espresso.Espresso.pressBack()
                compose.onNodeWithText("Capture a thought").performClick()
                val observation = "Compare this with the resolver log."
                compose.onNodeWithText("My observation").performTextInput(observation)
                androidx.test.espresso.Espresso.closeSoftKeyboard()
                compose.onNodeWithText("Save to Inbox").performClick()
                compose.waitUntil(10_000L) {
                    compose.onNodeWithText("Thought saved to Inbox on this phone.").isDisplayed()
                }
                DraftStore(context).use { store ->
                    val thought = store.inbox().single { it.comment == observation }
                    assertTrue(thought.quotation == "An offline explanation")
                    assertTrue(store.load().comment == "Keep this newer draft")
                }
            }
        } finally {
            if (InstrumentationRegistry.getArguments().getString("roam") != "true") {
                PairDevice.forget(context)
                assertFalse(File(context.noBackupFilesDir, "library-mirror").exists())
                check(File(context.filesDir, "library").deleteRecursively())
            }
        }
    }

    @Test fun libraryOpensCaptureInboxAndDeviceSettings() = withFreshLibrary {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            compose.onNodeWithText("Library").assertIsDisplayed()
            compose.onNodeWithText("Inbox").assertIsDisplayed()
            compose.onNodeWithText("Settings").assertIsDisplayed()
            compose.onNodeWithText("Capture").assertIsDisplayed().performClick()
            scenario.recreate()
            compose.onNodeWithText("Capture").assertIsDisplayed()
            compose.onNodeWithText("Save to Inbox").assertIsDisplayed()
            compose.onNodeWithText("Library").assertIsDisplayed()
            compose.onNodeWithText("Inbox").assertIsDisplayed()
            compose.onNodeWithText("Sync").assertDoesNotExist()
            compose.onNodeWithText("Back").assertIsDisplayed().performClick()
            compose.onNodeWithText("Library").assertIsDisplayed()

            compose.onNodeWithText("Inbox").assertIsDisplayed().performClick()
            compose.waitUntil(10_000L) { compose.onNodeWithText("Nothing saved on this phone yet.").isDisplayed() }
            compose.onNodeWithText("Back").assertIsDisplayed().performClick()
            compose.onNodeWithText("Library").assertIsDisplayed()

            compose.onNodeWithText("Settings").assertIsDisplayed().performClick()
            scenario.recreate()
            compose.onNodeWithText("Settings").assertIsDisplayed()
            compose.onNode(hasText("Devices") and hasClickAction()).assertIsDisplayed().performClick()
            compose.waitUntil(10_000L) { compose.onNodeWithText("Scan pairing code").isDisplayed() }
            compose.onNodeWithText("Not now").assertIsDisplayed().performClick()
            compose.onNodeWithText("Settings").assertIsDisplayed()
            compose.onNodeWithText("Back").assertIsDisplayed().performClick()
            compose.onNodeWithText("Library").assertIsDisplayed()
        }
    }

    @Test fun settingsBackReturnsToInboxAfterRecreation() = withFreshLibrary {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            compose.onNodeWithText("Inbox").performClick()
            compose.onNodeWithText("Settings").performClick()
            scenario.recreate()
            compose.onNodeWithText("Devices").assertIsDisplayed()

            androidx.test.espresso.Espresso.pressBack()
            compose.onNodeWithText("Phone history").assertIsDisplayed()
        }
    }

    @Test fun coldUnpairedLibraryOffersCaptureAsAFirstAction() = withFreshLibrary {
        ActivityScenario.launch(MainActivity::class.java).use {
            val firstAction = compose.onNodeWithText("Capture something")
            compose.waitUntil(10_000L) { firstAction.isDisplayed() }
            firstAction.performClick()
            val note = compose.onNode(hasText("What do you want to keep?") and hasSetTextAction())
            compose.waitUntil(10_000L) { note.isDisplayed() }
            val comment = "First capture without pairing"
            note.performClick().performTextInput(comment)
            val save = compose.onNodeWithText("Save to Inbox")
            save.assertIsDisplayed().performClick()
            compose.waitUntil(10_000L) { compose.onNodeWithText("Saved on phone").isDisplayed() }
            compose.onNodeWithText("Inbox").performClick()
            val row = compose.onNode(hasText(comment) and hasClickAction())
            compose.waitUntil(10_000L) { row.isDisplayed() }
            row.performClick()
            compose.onNodeWithText("Saved on this phone").assertIsDisplayed()
            compose.onNodeWithText(comment).assertIsDisplayed()
        }
    }

    @Test fun legacyPairingOffersVerificationWithoutReplacingTheMac() = withFreshLibrary {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        check(context.packageName == "app.sira.android.verification")
        val file = File(context.noBackupFilesDir, "transfer-peer.json")
        check(!file.exists())
        val legacy = org.json.JSONObject().put("endpoint", "https://192.0.2.1:443")
            .put("library_id", java.util.UUID.randomUUID().toString())
            .put("alias", "test-legacy").put("pin", "0".repeat(64)).toString()
        file.writeText(legacy)
        try {
            ActivityScenario.launch(MainActivity::class.java).use {
                compose.onNodeWithText("Settings").performClick()
                compose.onNode(hasText("Devices") and hasClickAction()).performClick()
                compose.waitUntil(10_000L) { compose.onNodeWithText("Scan pairing code").isDisplayed() }
                compose.onNodeWithText("Verify Mac and resume sync").assertIsNotEnabled()
                compose.onNodeWithText("Sync now").assertIsNotEnabled()
                compose.onNodeWithText("Pair and send pending captures").assertDoesNotExist()
                compose.onNodeWithText("Close").performClick()
                assertTrue(file.readText() == legacy)
            }
        } finally {
            check(file.delete())
        }
    }

    @Test fun coldTextShortcutFocusesNote() = withFreshLibrary {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val intent = Intent(context, MainActivity::class.java).setAction(ACTION_TEXT)
        ActivityScenario.launch<MainActivity>(intent).use {
            val focusedNote = hasText("What do you want to keep?") and hasSetTextAction() and isFocused()
            compose.waitUntil(10_000L) { compose.onNode(focusedNote).isDisplayed() }
            compose.onNodeWithText("Capture").assertIsDisplayed()
        }
    }

    @Test fun warmVoiceShortcutKeepsDraftAndReturnsToInboxWithoutRecording() = withFreshLibrary {
        val text = "Keep this draft when opening voice capture"
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            compose.onNodeWithText("Capture").performClick()
            val note = compose.onNode(hasText("What do you want to keep?") and hasSetTextAction())
            compose.waitUntil(10_000L) { note.isDisplayed() }
            note.performClick().performTextInput(text)
            compose.onNodeWithText("Back").performClick()
            compose.onNodeWithText("Inbox").performClick()
            compose.onNodeWithText("Back").assertIsDisplayed()

            scenario.onActivity { activity ->
                val shortcuts = activity.getSystemService(ShortcutManager::class.java)!!.manifestShortcuts
                val voice = shortcuts.single { it.intent?.action == ACTION_VOICE }
                activity.startActivity(requireNotNull(voice.intent))
            }

            val recordAudio = compose.onNodeWithText("Record audio")
            compose.waitUntil(10_000L) { recordAudio.isDisplayed() }
            recordAudio.assertIsEnabled()
            scenario.onActivity { activity ->
                assertTrue("Voice entry should not open a microphone permission dialog", activity.hasWindowFocus())
            }
            compose.onNodeWithText("Stop recording").assertDoesNotExist()
            compose.onNodeWithText("Recording 1").assertDoesNotExist()
            compose.onNodeWithText(text).assertIsDisplayed()

            scenario.recreate()
            compose.onNodeWithText("Capture").assertIsDisplayed()
            compose.onNodeWithText(text).assertIsDisplayed()
            compose.onNodeWithText("Back").performClick()
            compose.onNodeWithText("Inbox").assertIsDisplayed()
            compose.onNodeWithText("Save to Inbox").assertDoesNotExist()
        }
    }

    @Test fun warmShareFromInboxSurvivesRecreationWithoutReplayAndBackRestoresInbox() = withFreshLibrary {
        val text = "A note shared while viewing Inbox"
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            compose.onNodeWithText("Inbox").assertIsDisplayed().performClick()
            compose.onNodeWithText("Back").assertIsDisplayed()
            scenario.onActivity { activity ->
                activity.startActivity(Intent(activity, MainActivity::class.java).apply {
                    action = Intent.ACTION_SEND
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    type = "text/plain"
                    putExtra(Intent.EXTRA_TEXT, text)
                })
            }

            compose.waitUntil(10_000L) { compose.onNodeWithText(text).isDisplayed() }
            compose.onNodeWithText("Capture").assertIsDisplayed()
            scenario.recreate()
            compose.onNodeWithText("Capture").assertIsDisplayed()
            compose.onNodeWithText(text).assertIsDisplayed()
            compose.onNodeWithText("Back").assertIsDisplayed().performClick()
            compose.onNodeWithText("Inbox").assertIsDisplayed()
            compose.onNodeWithText("Back").assertIsDisplayed()
            compose.onNodeWithText("Save to Inbox").assertDoesNotExist()

            scenario.recreate()
            compose.onNodeWithText("Inbox").assertIsDisplayed()
            compose.onNodeWithText("Back").assertIsDisplayed().performClick()
            compose.onNodeWithText("Library").assertIsDisplayed()
        }
    }
}
