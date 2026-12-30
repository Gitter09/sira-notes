package app.sira.android

import android.app.Application
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Process
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.net.toUri
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.learning_bridge.BridgeException
import uniffi.learning_bridge.HistoryFilter

class CaptureViewModel(application: Application) : AndroidViewModel(application) {
    var draft: Draft? by mutableStateOf(null)
        private set
    var recent: Reading? by mutableStateOf(null)
        private set
    internal var history: HistoryPage? by mutableStateOf(null)
        private set
    var historyError: String? by mutableStateOf(null)
        private set
    var retrying by mutableStateOf(false)
        private set
    var busy by mutableStateOf(false)
        private set
    var recording by mutableStateOf(false)
        private set
    var notice: String? by mutableStateOf(null)
        private set
    var review: OcrReview? by mutableStateOf(null)
        private set
    var recognizing: Part? by mutableStateOf(null)
        private set

    // Let in-flight writes finish when the screen's ViewModel is cleared.
    private val writes = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val serial = Mutex()
    private val voiceSerial = Mutex()
    private var store: DraftStore? = null
    private var recorder: VoiceRecorder? = null
    private var persisted: Draft? = null
    private var queued = 0
    private var cleared = false
    private var ocrJob: Job? = null
    private var ocrSaving = false
    var correction: Draft? by mutableStateOf(null)
        private set
    private var correctionSource: Item? = null
    private var correctionRequest = ""

    init {
        enqueue("Couldn't open the local library.") {
            val library = withContext(Dispatchers.IO) { DraftStore(application) }
            store = library
            val loaded = withContext(Dispatchers.IO) { library.load() }
            persisted = loaded
            draft = loaded
            TransferWorker.schedule(application)
            refresh(library)
        }
    }

    fun edit(comment: String) = editDraft { it.copy(comment = comment) }
    fun setUrl(url: String) = editDraft { it.copy(url = url) }
    fun setReading(reading: Reading) = editDraft { it.copy(reading = reading) }
    fun remove(part: Part) = editDraft { it.copy(parts = it.parts - part) }
    fun clearNotice() { notice = null }
    fun error(message: String) { notice = message }

    private fun editDraft(change: (Draft) -> Draft) {
        val current = draft ?: return
        val next = change(current)
        if (current == next) return
        draft = next
        writes.launch {
            serial.withLock {
                attempt("Couldn't keep the draft on this phone.") { persist() }
            }
        }
    }

    private suspend fun persist() {
        val latest = draft ?: return
        if (latest == persisted) return
        withContext(Dispatchers.IO) { checkNotNull(store).persist(latest) }
        persisted = latest
    }

    fun importPhotos(uris: List<Uri>) {
        if (uris.isEmpty()) return
        enqueue("Couldn't keep the photo in your draft.") {
            for (uri in uris) {
                val photo = try {
                    readAttachment(uri, "photo")
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    error("Couldn't import a photo. Choose the photo again or try another image.")
                    continue
                }
                attach(photo)
            }
        }
    }

    @Suppress("DEPRECATION")
    fun share(intent: Intent) {
        if (intent.action != Intent.ACTION_SEND) return
        val app = getApplication<Application>()
        val type = intent.type.orEmpty()
        val stream: Uri?
        val text: String
        try {
            stream = intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM)
                ?: intent.clipData?.takeIf { it.itemCount == 1 }?.getItemAt(0)?.uri
            text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString().orEmpty().trim()
        } catch (_: RuntimeException) {
            error("This share couldn't be read.")
            return
        }
        val role = when {
            type.startsWith("image/") -> "photo"
            type.startsWith("audio/") -> "audio"
            else -> null
        }
        if (role != null || stream != null) {
            if (role == null || stream == null || stream.scheme != "content" || stream.authority.isNullOrBlank() ||
                intent.flags and Intent.FLAG_GRANT_READ_URI_PERMISSION == 0 ||
                app.checkUriPermission(stream, Process.myPid(), Process.myUid(), Intent.FLAG_GRANT_READ_URI_PERMISSION) !=
                PackageManager.PERMISSION_GRANTED
            ) {
                error("Share an image or audio file with read access.")
                return
            }
        } else if (!type.startsWith("text/") || text.isBlank()) {
            error("Share text, a link, an image, or an audio file.")
            return
        }
        enqueue("Couldn't add this share. If it includes a file, share it again to renew access.") {
            val part = if (stream != null && role != null) readAttachment(stream, role) else null
            val current = checkNotNull(draft)
            val link = text.toUri()
            val isLink = (link.scheme.equals("http", true) || link.scheme.equals("https", true)) &&
                !link.host.isNullOrBlank() && text.none(Char::isWhitespace)
            val fillsUrl = isLink && current.url.isBlank()
            draft = current.copy(
                url = if (fillsUrl) text else current.url,
                comment = if (fillsUrl || text.isBlank()) current.comment
                    else if (current.comment.isBlank()) text else "${current.comment}\n\n$text",
                parts = if (part == null) current.parts else current.parts + part,
            )
            persist()
        }
    }

    private suspend fun readAttachment(uri: Uri, role: String): Part {
        checkNotNull(draft)
        val library = checkNotNull(store)
        return withContext(Dispatchers.IO) {
            importFile(getApplication<Application>(), uri, library.staging, role)
        }
    }

    private suspend fun attach(part: Part) {
        val current = checkNotNull(draft)
        draft = current.copy(parts = current.parts + part)
        persist()
    }

    fun startRecording() {
        if (busy || recording || draft == null) return
        recording = true
        enqueue("Couldn't start recording. Check microphone access and try again.", voiceSerial) {
            try {
                if (!recording) return@enqueue
                val library = checkNotNull(store)
                recorder = withContext(Dispatchers.IO) {
                    VoiceRecorder(getApplication<Application>()).apply {
                        try {
                            start(library.staging)
                        } catch (failure: Exception) {
                            close()
                            throw failure
                        }
                    }
                }
            } finally {
                if (recorder == null) recording = false
            }
        }
    }

    fun stopRecording() {
        if (!recording) return
        recording = false
        enqueue("That recording couldn't be kept. Other draft content is unchanged.", voiceSerial) {
            val voice = recorder ?: return@enqueue
            recorder = null
            val part = withContext(Dispatchers.IO) { voice.use { it.stop() } }
            serial.withLock { attach(part) }
        }
    }

    fun save() {
        if (busy || recording || draft == null) return
        enqueue("Couldn't save this capture. Your draft is still available.") {
            val captured = checkNotNull(draft)
            if (captured.comment.isBlank() && captured.url.isBlank() && captured.parts.isEmpty()) {
                error("Add text, a link, a photo, or audio before saving.")
                return@enqueue
            }
            val library = checkNotNull(store)
            val next = withContext(Dispatchers.IO) { library.save(captured) }
            val latest = checkNotNull(draft)
            persisted = next
            draft = next.copy(
                comment = if (latest.comment != captured.comment) latest.comment else next.comment,
                url = if (latest.url != captured.url) latest.url else next.url,
                reading = if (latest.reading != captured.reading) latest.reading else next.reading,
            )
            notice = "Saved on phone"
            TransferWorker.schedule(getApplication())
            attempt("Saved on phone, but couldn't keep the new draft.") { persist() }
            attempt("Saved on phone, but couldn't refresh the inbox.") { refresh(library) }
        }
    }

    private suspend fun refresh(library: DraftStore) {
        TransferWorker.invalidate()
        recent = withContext(Dispatchers.IO) { library.recent() }
    }

    private var historyJob: Job? = null

    fun loadHistory(filter: HistoryFilter, before: Long?, captureId: String?) {
        historyJob?.cancel()
        historyError = null
        history = null
        historyJob = viewModelScope.launch {
            try {
                history = serial.withLock {
                    val library = checkNotNull(store)
                    withContext(Dispatchers.IO) {
                        LibraryMirror.history(getApplication(), library, filter, before, captureId)
                    }
                }
                if (history?.reviewUnavailable == true) historyError = "Mac review unavailable. Sync to refresh."
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                historyError = "Couldn't load Inbox. Your captures are still on this phone."
            }
        }
    }

    fun retryDelivery() {
        if (retrying) return
        retrying = true
        viewModelScope.launch {
            try {
                attempt("Couldn't retry delivery. Check Devices and try again.") {
                    notice = TransferWorker.syncNow(getApplication()).message()
                }
            } finally {
                retrying = false
                TransferWorker.invalidate()
            }
        }
    }

    fun beginCorrection(item: Item) {
        if (busy || review != null || recognizing != null || correction != null) return
        clearNotice()
        correctionSource = item
        correctionRequest = java.util.UUID.randomUUID().toString()
        correction = item.asDraft()
    }

    fun editCorrection(value: Draft) {
        if (!busy && correction?.id == value.id) {
            clearNotice()
            correction = value
        }
    }

    fun cancelCorrection() {
        if (!busy) {
            correctionSource = null
            correction = null
            clearNotice()
        }
    }

    fun saveCorrection() {
        val edited = correction ?: return
        if (busy) return
        val original = checkNotNull(correctionSource)
        enqueue("Couldn't save the correction. Your edits are still here.") {
            val library = checkNotNull(store)
            val id = try {
                withContext(Dispatchers.IO) { library.correct(original, edited, correctionRequest) }
            } catch (e: BridgeException.Invalid) {
                error(e.detail)
                return@enqueue
            } catch (_: BridgeException.Conflict) {
                error("This capture changed. Cancel and reopen it to review the latest text.")
                refresh(library)
                return@enqueue
            }
            correctionSource = null
            correction = null
            notice = if (id == original.id) "Correction saved" else "Linked follow-up saved"
            TransferWorker.schedule(getApplication())
            attempt("Saved on phone, but couldn't refresh the inbox.") { refresh(library) }
        }
    }

    fun recognize(item: Item, photo: Part) {
        if (review != null || recognizing != null || busy) return
        recognizing = photo
        clearNotice()
        ocrJob = viewModelScope.launch {
            try {
                attempt("Couldn't read this photo. The original is unchanged.") {
                    val text = recognizePhoto(photo.path)
                    if (text.isBlank()) error("No text was found in this photo.")
                    else if (review == null) review = OcrReview(item.id, photo, text)
                }
            } finally {
                if (ocrJob == coroutineContext[Job]) recognizing = null
            }
        }
    }

    fun compare(item: Item) {
        if (review != null || recognizing != null || busy) return
        clearNotice()
        enqueue("Couldn't open the original photo.") {
            review = withContext(Dispatchers.IO) { checkNotNull(store).comparison(item) }
        }
    }

    fun editOcr(text: String) {
        val current = review ?: return
        if (!ocrSaving && !current.saved) review = current.copy(reviewed = text)
    }

    fun saveOcr() {
        val current = review ?: return
        if (ocrSaving || current.saved || current.reviewed.isBlank()) return
        ocrSaving = true
        enqueue("Couldn't save the reviewed text. Try again.") {
            try {
                val library = checkNotNull(store)
                withContext(Dispatchers.IO) { library.saveOcr(current) }
                review = null
                notice = "Reviewed text saved"
                TransferWorker.schedule(getApplication())
                attempt("Saved on phone, but couldn't refresh the inbox.") { refresh(library) }
            } finally {
                ocrSaving = false
            }
        }
    }

    fun cancelOcr() {
        if (ocrSaving) return
        ocrJob?.cancel()
        ocrJob = null
        recognizing = null
        review = null
        clearNotice()
    }

    private fun enqueue(failure: String, lock: Mutex = serial, action: suspend () -> Unit) {
        if (cleared) return
        queued++
        busy = true
        writes.launch {
            try {
                lock.withLock { attempt(failure, action) }
            } finally {
                busy = --queued > 0
            }
        }
    }

    private suspend fun attempt(message: String, action: suspend () -> Unit) {
        try {
            action()
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            error(message)
        }
    }

    override fun onCleared() {
        cleared = true
        recording = false
        writes.launch {
            try {
                voiceSerial.withLock {
                    attempt("Couldn't release the microphone.") {
                        withContext(Dispatchers.IO) { recorder?.close() }
                    }
                    recorder = null
                }
                serial.withLock {
                    attempt("Couldn't keep the draft on this phone.") { persist() }
                    attempt("Couldn't close the local library.") {
                        withContext(Dispatchers.IO) { store?.close() }
                    }
                }
            } finally {
                writes.cancel()
            }
        }
    }
}
