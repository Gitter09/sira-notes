package app.sira.android

import android.content.ContextWrapper
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.nio.file.Files
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.learning_bridge.Store

internal fun DraftStore.inbox() =
    history(null, null, uniffi.learning_bridge.HistoryFilter.ALL, null, null).rows.asReversed()

@RunWith(AndroidJUnit4::class)
class DraftTest {
    @Test fun mixedCaptureKeepsReadingCommentAndOriginalBytesAcrossRestarts() = withStore { open, root ->
        val reading = Reading("Synthetic field guide", "Lichens", "p. 7")
        val (draft, originals) = open().use { store ->
            val photo = stageFixture(store, "photo.png")
            val audio = stageFixture(store, "audio.wav")
            val bytes = listOf(photo.readBytes(), audio.readBytes())
            val draft = store.load().copy(
                comment = "Compare the two specimens.",
                reading = reading,
                parts = listOf(finalizePart(photo, "photo"), finalizePart(audio, "audio")),
            )
            store.persist(draft)
            draft to bytes
        }
        val next = open().use { store ->
            val restored = store.load()
            assertEquals(draft, restored)
            for ((part, original) in restored.parts.zip(originals)) {
                assertArrayEquals(original, File(part.path).readBytes())
            }
            assertNull(store.recent())
            store.save(restored)
        }
        assertFalse(File(root, "draft.json").exists())
        assertTrue(draft.parts.none { File(it.path).exists() })
        open().use { store ->
            assertEquals(next, store.load())
            assertNotEquals(draft.id, next.id)
            assertEquals(Reading(), next.reading)
            assertEquals("", next.comment)
            assertTrue(next.parts.isEmpty())
            assertEquals(reading.copy(location = ""), store.recent())
            val saved = store.inbox().single()
            assertEquals(draft.id, saved.id)
            assertEquals(draft.comment, saved.comment)
            assertEquals(reading, saved.reading)
            val byRole = saved.parts.associateBy { it.role }
            assertEquals(setOf("photo", "audio"), byRole.keys)
            assertArrayEquals(originals[0], File(byRole.getValue("photo").path).readBytes())
            assertArrayEquals(originals[1], File(byRole.getValue("audio").path).readBytes())
        }
    }

    @Test fun emptySaveDoesNotCommitOrReplaceDraft() = withStore { open, _ ->
        val draft = open().use { store ->
            store.load().also {
                store.persist(it)
                rejectSave(store, it)
            }
        }
        open().use { store ->
            assertEquals(draft, store.load())
            assertTrue(store.inbox().isEmpty())
        }
    }

    @Test fun missingMediaRejectsSaveWithoutLosingRecoverableDraft() = withStore { open, _ ->
        val (draft, bytes) = open().use { store ->
            val audio = stageFixture(store, "audio.wav")
            val draft = store.load().copy(
                comment = "Preserve this even if the save fails.",
                reading = Reading("Synthetic field guide"),
                parts = listOf(finalizePart(audio, "audio")),
            )
            store.persist(draft)
            val staged = File(draft.parts.single().path)
            val bytes = staged.readBytes()
            assertTrue(staged.delete())
            rejectSave(store, draft)
            assertTrue(store.inbox().isEmpty())
            staged.writeBytes(bytes)
            draft to bytes
        }
        open().use { store ->
            assertEquals(draft, store.load())
            store.save(store.load())
            val saved = store.inbox().single()
            assertEquals(draft.comment, saved.comment)
            assertEquals(draft.reading, saved.reading)
            assertArrayEquals(bytes, File(saved.parts.single().path).readBytes())
        }
    }

    @Test fun urlOnlySaveCanBeReplayedAfterCommitWithoutReplacingCurrentDraft() = withStore { open, root ->
        val journal = File(root, "draft.json")
        val committed = open().use { store ->
            val draft = store.load().copy(url = "https://example.invalid/reading?chapter=7#notes")
            store.persist(draft)
            val beforeCommit = journal.readBytes()
            store.save(draft)
            // Re-create a process interruption after commit but before the draft was rotated.
            journal.writeBytes(beforeCommit)
            draft
        }
        open().use { store ->
            val recovered = store.load()
            assertNotEquals(committed.id, recovered.id)
            assertEquals("", recovered.url)
            assertFalse(journal.exists())
            assertEquals(recovered, store.save(committed))
            val current = recovered.copy(comment = "A different draft in progress.")
            store.persist(current)
            assertEquals(current, store.save(committed))
            assertEquals(current, store.load())
            val saved = store.inbox().single()
            assertEquals(committed.id, saved.id)
            assertEquals(committed.url, saved.url)
            assertEquals("", saved.comment)
            assertTrue(saved.parts.isEmpty())
        }
    }

    @Test fun persistingRemovalReleasesOnlyUnreferencedDirectStagingFiles() = withStore { open, root ->
        val next = open().use { store ->
            val removed = stageFixture(store, "photo.png")
            val kept = File(store.staging, "kept.png").apply { writeBytes(removed.readBytes()) }
            val nested = File(store.staging, "nested").apply { mkdir() }
            val nestedPhoto = File(nested, "nested.png").apply { writeBytes(removed.readBytes()) }
            val external = File(root, "external.png").apply { writeBytes(removed.readBytes()) }
            val parts = listOf(removed, kept, nestedPhoto, external).map { finalizePart(it, "photo") }
            val draft = store.load().copy(parts = parts)
            store.persist(draft)
            val retained = draft.parts[1].copy(path = File(nested, "../kept.png").path)
            draft.copy(parts = listOf(retained)).also {
                store.persist(it)
                assertFalse(removed.exists())
                assertTrue(kept.isFile)
                assertTrue(nestedPhoto.isFile)
                assertTrue(external.isFile)
            }
        }
        open().use { store ->
            assertEquals(next, store.load())
            assertTrue(File(next.parts.single().path).isFile)
        }
    }

    @Test fun staleHandleCannotOverwriteAnEditedOrRetiredDraft() = withStore { open, _ ->
        open().use { active ->
            open().use { stale ->
                val original = stale.load()
                val edited = active.load().copy(comment = "Keep this edit.")
                active.persist(edited)
                fun rejectStaleEdit(expected: Draft) {
                    try {
                        stale.persist(original.copy(comment = "Stale edit."))
                        fail("Unexpectedly persisted a stale draft")
                    } catch (_: IllegalStateException) {
                        assertEquals(expected, active.load())
                    }
                }
                rejectStaleEdit(edited)
                rejectStaleEdit(active.save(edited))
            }
        }
    }

    @Test fun acceptedOcrIsLinkedWithoutReplacingTheOriginalPhotoOrActiveDraft() =
        withStore { open, root ->
            val (source, bytes) = open().use { store ->
                val photo = stageFixture(store, "photo.png")
                val bytes = photo.readBytes()
                val source = store.load().copy(
                    comment = "Original observation.",
                    parts = listOf(finalizePart(photo, "photo")),
                )
                val next = store.save(source).copy(comment = "Unrelated draft.")
                store.persist(next)
                store.saveOcr(OcrReview(source.id, source.parts.single(), "Mach1ne", "Accepted synthetic OCR."))
                assertEquals(next, store.load())
                source to bytes
            }
            val addition = open().use { store ->
                val items = store.inbox()
                val original = items.single { it.id == source.id }
                assertEquals(source.comment, original.comment)
                assertArrayEquals(bytes, File(original.parts.single().path).readBytes())
                items.single { it.id != source.id }.also {
                    assertEquals("Accepted synthetic OCR.", it.comment)
                    assertEquals(source.id, it.derivedFrom)
                    val comparison = store.comparison(it)
                    assertEquals("Mach1ne", comparison.machine)
                    assertEquals(original.parts.single(), comparison.photo)
                    assertEquals(it.comment, comparison.reviewed)
                    assertTrue(it.parts.isEmpty())
                }
            }
            val native = Store.open(root.absolutePath)
            try {
                val metadata = JSONObject(native.readCapture(addition.id)).getJSONObject("metadata")
                assertEquals(source.id, metadata.getString("derived_from"))
                assertEquals("Accepted synthetic OCR.", metadata.getString("comment"))
                assertEquals(2, metadata.length())
            } finally {
                native.destroy()
            }
        }

    @Test fun correctionAfterInterruptedUploadKeepsOriginalAndReplaysOneFollowUp() = withStore { open, root ->
        val original = open().use { store ->
            store.save(store.load().copy(comment = "Original", url = "https://example.invalid"))
            store.inbox().single()
        }
        Store.open(root.path).use { native ->
            assertTrue(native.claimTransfer(original.id, "01944160-0000-7000-8000-000000000009", false))
            native.finishAttempt(original.id, null)
        }
        open().use { store ->
            val edited = original.asDraft().copy(comment = "Correction", reading = Reading("Book"))
            val id = store.correct(original, edited, "retry")
            assertNotEquals(original.id, id)
            assertEquals(id, store.correct(original, edited, "retry"))
            val items = store.inbox()
            assertEquals(original, items.first())
            val followUp = items.single { it.derivedFrom == original.id }
            assertEquals("Correction", followUp.comment)
            assertEquals("Book", followUp.reading.title)
            assertFalse(followUp.hasComparison)
        }
    }

    private fun rejectSave(store: DraftStore, draft: Draft) {
        try {
            store.save(draft)
            fail("Unexpectedly saved an invalid draft")
        } catch (_: Exception) {
            // The public contract requires refusal, not a particular exception type.
        }
    }

    private fun withStore(test: (() -> DraftStore, File) -> Unit) {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val privateFiles = Files.createTempDirectory(context.cacheDir.toPath(), "draft-test-").toFile()
        val isolatedContext = object : ContextWrapper(context) {
            override fun getFilesDir(): File = privateFiles
        }
        val root = File(privateFiles, "library")
        try {
            test({ DraftStore(isolatedContext, root) }, root)
        } finally {
            check(privateFiles.deleteRecursively()) { "Could not delete synthetic draft library" }
        }
    }

    private fun stageFixture(store: DraftStore, name: String): File {
        store.staging.mkdirs()
        val file = File.createTempFile("fixture-", ".${name.substringAfterLast('.')}", store.staging)
        InstrumentationRegistry.getInstrumentation().context.assets.open("media/$name").use { input ->
            file.outputStream().use { input.copyTo(it) }
        }
        return file
    }
}
