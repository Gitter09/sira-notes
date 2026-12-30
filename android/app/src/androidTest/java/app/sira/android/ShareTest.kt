package app.sira.android

import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.net.Uri
import android.os.Bundle
import android.os.SystemClock
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.isDisplayed
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class ShareTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext

    @Test fun manualRecognitionOfSecondPhotoKeepsReviewSeparateAcrossRecreation() = withFreshLibrary {
        DraftStore(context).use { store ->
            val parts = listOf("First passage", "Second passage").map { line ->
                val image = Bitmap.createBitmap(900, 180, Bitmap.Config.ARGB_8888)
                Canvas(image).apply {
                    drawColor(Color.WHITE)
                    drawText(line, 36f, 120f, Paint(Paint.ANTI_ALIAS_FLAG).apply { textSize = 88f })
                }
                val file = File.createTempFile("passage", ".png", store.staging)
                file.outputStream().use { check(image.compress(Bitmap.CompressFormat.PNG, 100, it)) }
                finalizePart(file, "photo")
            }
            store.save(store.load().copy(parts = parts))
        }
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            compose.onNodeWithText("Inbox").performClick()
            openInboxRow("Photo capture")
            val action = compose.onAllNodesWithText("Recognize photo text")[1]
            compose.onNodeWithText("Machine extraction").assertDoesNotExist()
            action.performScrollTo().performClick()
            compose.waitUntil(30_000L) { compose.onNodeWithText("Machine extraction").isDisplayed() }
            compose.onNode(hasSetTextAction()).performTextReplacement("Reviewed passage")
            scenario.onActivity {
                val vm = ViewModelProvider(it)[CaptureViewModel::class.java]
                val source = checkNotNull(vm.history).rows.single()
                vm.recognize(source, source.parts.first())
                assertEquals(null, vm.recognizing)
                assertEquals("Reviewed passage", vm.review?.reviewed)
            }
            scenario.recreate()
            compose.onNodeWithText("Second", substring = true).assertIsDisplayed()
            compose.onNodeWithText("Save reviewed text").performClick()
            compose.waitUntil(TIMEOUT_MS) { !compose.onNodeWithText("Save reviewed text").isDisplayed() }
            compose.onNodeWithText("Back").performClick()
            openInboxRow("Reviewed passage")
            val compare = compose.onNodeWithText("Compare with original")
            compose.waitUntil(TIMEOUT_MS) {
                compose.onAllNodesWithText("Compare with original")
                    .fetchSemanticsNodes(atLeastOneRootRequired = false).isNotEmpty()
            }
            compare.performScrollTo().performClick()
            compose.waitUntil(TIMEOUT_MS) { compose.onNodeWithText("Saved review").isDisplayed() }
            compose.onNodeWithText("Second", substring = true).assertIsDisplayed()
            compose.onNode(hasText("Reviewed passage") and hasAnyAncestor(isDialog())).assertIsDisplayed()
        }
    }

    @Test fun correctingSavedCaptureKeepsTheUnrelatedDraft() = withFreshLibrary {
        val unrelated = DraftStore(context).use { store ->
            store.save(store.load().copy(comment = "Original saved comment"))
            store.load().copy(
                comment = "Unrelated unsaved comment",
                url = "https://example.invalid/draft",
                reading = Reading("Book", "Chapter", "42"),
            ).also(store::persist)
        }

        ActivityScenario.launch(MainActivity::class.java).use {
            compose.onNodeWithText("Inbox").performClick()
            openInboxRow("Original saved comment")
            val correct = compose.onNodeWithText("Correct capture")
            val comment = compose.onNode(
                hasSetTextAction() and hasText("Original saved comment") and hasAnyAncestor(isDialog()),
            )
            val save = compose.onNodeWithText("Save correction")
            compose.waitUntil(TIMEOUT_MS) { correct.isDisplayed() }
            correct.performClick()
            comment.assertIsDisplayed().performTextReplacement("Corrected saved comment")
            save.performClick()
            compose.waitUntil(TIMEOUT_MS) {
                compose.onNodeWithText("Corrected saved comment").isDisplayed() && !save.isDisplayed()
            }
        }

        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            assertEquals(unrelated, settledDraft(scenario))
            compose.onNodeWithText("Inbox").performClick()
            openInboxRow("Corrected saved comment")
            val correct = compose.onNodeWithText("Correct capture")
            compose.waitUntil(TIMEOUT_MS) { correct.isDisplayed() }
            correct.performClick()
            compose.onNode(
                hasSetTextAction() and hasText("Corrected saved comment") and hasAnyAncestor(isDialog()),
            ).assertIsDisplayed()
        }
        DraftStore(context).use { store -> assertEquals(unrelated, store.load()) }
    }

    @Test fun expiredPickerAccessKeepsTheMixedDraftAfterReopening() = withFreshLibrary {
        val original = DraftStore(context).use { store ->
            store.staging.mkdirs()
            val parts = listOf("photo" to "photo.png", "audio" to "audio.wav").map { (role, file) ->
                stageImport(store.staging, role) { instrumentation.context.assets.open("media/$file") }
            }
            store.load().copy(
                comment = "Passage", parts = parts, reading = Reading("Book", "Chapter", "42"),
            ).also(store::persist)
        }
        val url = "https://example.invalid/passage"
        ActivityScenario.launch<MainActivity>(share(url)).use { scenario ->
            settledDraft(scenario)
            scenario.onActivity {
                ViewModelProvider(it)[CaptureViewModel::class.java].importPhotos(
                    listOf(Uri.parse("content://app.sira.android.ungranted/photo")),
                )
            }
            assertEquals(original.copy(url = url), settledDraft(scenario))
            compose.onNodeWithText("Choose the photo again", substring = true).assertIsDisplayed()
        }
        DraftStore(context).use { store ->
            assertEquals(original.copy(url = url), store.load())
            original.parts.forEach { assertEquals(it, finalizePart(File(it.path), it.role)) }
        }
    }

    @Test fun rotatingShareActivityDoesNotReplayTheOriginalUrl() = withFreshLibrary {
        val original = "https://example.invalid/original"
        val edited = "https://example.invalid/edited"
        ActivityScenario.launch<MainActivity>(share(original)).use { scenario ->
            assertEquals(original, settledDraft(scenario).url)
            scenario.onActivity { ViewModelProvider(it)[CaptureViewModel::class.java].setUrl(edited) }
            val beforeRotation = settledDraft(scenario)
            assertEquals(edited, beforeRotation.url)

            // Rotate only this activity, without changing system rotation settings.
            var before: MainActivity? = null
            var target = Configuration.ORIENTATION_UNDEFINED
            scenario.onActivity { activity ->
                before = activity
                val landscape = activity.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
                target = if (landscape) Configuration.ORIENTATION_PORTRAIT else Configuration.ORIENTATION_LANDSCAPE
                activity.requestedOrientation = if (landscape) {
                    ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
                } else {
                    ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE
                }
            }
            val afterRotation = settledDraft(scenario) { activity ->
                activity !== before && activity.resources.configuration.orientation == target
            }

            assertEquals(beforeRotation, afterRotation)
        }
    }

    @Test fun inboxShowsUnpairedAfterSaveAndRecreation() = withFreshLibrary {
        val url = "https://example.invalid/offline"
        ActivityScenario.launch<MainActivity>(share(url)).use { scenario ->
            assertEquals(url, settledDraft(scenario).url)
            compose.onNodeWithText("Save to Inbox").assertIsDisplayed().assertIsEnabled().performClick()
            compose.waitUntil(TIMEOUT_MS) { compose.onNodeWithText("Saved on phone").isDisplayed() }
            compose.onNodeWithText("Back").assertIsDisplayed().performClick()
            compose.onNodeWithText("Library").assertIsDisplayed()
            compose.onNodeWithText("Inbox").assertIsDisplayed().performClick()
            fun awaitStatus() = compose.waitUntil(TIMEOUT_MS) {
                compose.onNodeWithText("Unpaired · ", substring = true).isDisplayed()
            }
            openInboxRow(url)
            awaitStatus()
            scenario.recreate()
            compose.onNodeWithText("Inbox capture").assertIsDisplayed()
            compose.onNodeWithText("Back").assertIsDisplayed()
            awaitStatus()
        }
    }

    private fun openInboxRow(title: String) {
        val row = compose.onNodeWithText(title)
        compose.waitUntil(TIMEOUT_MS) { row.isDisplayed() }
        row.performClick()
    }

    @Test fun identicalSharesReturnFromInboxToCapture() = withFreshLibrary {
        val url = "https://example.invalid/repeated"
        ActivityScenario.launch<MainActivity>(share(url)).use { scenario ->
            assertEquals(url, settledDraft(scenario).url)
            compose.onNodeWithText("Back").assertIsDisplayed().performClick()
            compose.onNodeWithText("Inbox").assertIsDisplayed().performClick()
            for (count in 1..2) {
                scenario.onActivity { it.startActivity(share(url)) }

                // startActivity returns before onNewIntent has dispatched the new share.
                compose.waitUntil(TIMEOUT_MS) { compose.onNodeWithText("Save to Inbox").isDisplayed() }
                assertEquals(List(count) { url }.joinToString("\n\n"), settledDraft(scenario).comment)
                compose.onNodeWithText("Back").assertIsDisplayed().performClick()
                compose.onNodeWithText("Inbox").assertIsDisplayed()
                compose.onNodeWithText("Back").assertIsDisplayed()
            }
        }
    }

    @Test fun reportTenAppSideUrlSaveTimings() = withFreshLibrary { root ->
        val urls = (1..10).map { "https://example.invalid/share/$it" }
        for ((index, url) in urls.withIndex()) {
            val intent = share(url)
            val start = SystemClock.elapsedRealtime()
            ActivityScenario.launch<MainActivity>(intent).use { scenario ->
                assertEquals(url, settledDraft(scenario).url)
                compose.onNodeWithText("Save to Inbox").assertIsDisplayed().assertIsEnabled().performClick()
                val confirmation = compose.onNodeWithText("Saved on phone")
                compose.waitUntil(TIMEOUT_MS) { confirmation.isDisplayed() }
                val elapsed = SystemClock.elapsedRealtime() - start
                instrumentation.sendStatus(2, Bundle().apply {
                    putString("stream", "\nApp-side ACTION_SEND launch to save confirmation ${index + 1}/10: ${elapsed} ms\n")
                })
                assertEquals("", settledDraft(scenario).url)
            }
        }
        DraftStore(context, root).use { store ->
            assertEquals(urls.sorted(), store.inbox().map { it.url }.sorted())
        }
    }

    private fun share(url: String) = Intent(context, MainActivity::class.java).apply {
        action = Intent.ACTION_SEND
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        type = "text/plain"
        putExtra(Intent.EXTRA_TEXT, url)
    }

    private fun settledDraft(
        scenario: ActivityScenario<MainActivity>,
        activityMatches: (MainActivity) -> Boolean = { true },
    ): Draft {
        val deadline = SystemClock.uptimeMillis() + TIMEOUT_MS
        do {
            var draft: Draft? = null
            scenario.onActivity { activity ->
                // A resumed activity may not yet have an attached Compose hierarchy.
                if (activity.window.decorView.isShown && activity.hasWindowFocus() && activityMatches(activity)) {
                    val vm = ViewModelProvider(activity)[CaptureViewModel::class.java]
                    if (!vm.busy) draft = vm.draft
                }
            }
            draft?.let { return it }
            SystemClock.sleep(25)
        } while (SystemClock.uptimeMillis() < deadline)
        throw AssertionError("Capture did not settle in the expected activity configuration")
    }

    private companion object {
        const val TIMEOUT_MS = 10_000L
    }
}

internal fun withFreshLibrary(test: (File) -> Unit) {
    val context = InstrumentationRegistry.getInstrumentation().targetContext
    val root = File(context.filesDir, "library")
    assertFalse("Navigation and share instrumentation require an app install with no existing library", root.exists())
    val syntheticIdentityFiles = listOf("installation-id", "installation-id.new", "installation-id.bak")
        .map { File(context.filesDir, it) }
        .filterNot(File::exists)
    try {
        test(root)
    } finally {
        check(root.deleteRecursively()) { "Could not delete synthetic library" }
        for (file in syntheticIdentityFiles) {
            check(!file.exists() || file.delete()) { "Could not delete synthetic installation identity" }
        }
    }
}
