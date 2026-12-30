package local.learning

import android.graphics.ImageDecoder
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.os.Build
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.findViewTreeLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import java.io.File
import java.io.FileInputStream
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.withContext
import uniffi.learning_bridge.Store
import uniffi.learning_bridge.TransferStatus

@Composable
internal fun InboxScreen(vm: CaptureViewModel, captureId: String? = null) {
    val playback = remember { InboxPlayback() }
    val context = LocalContext.current.applicationContext
    val lifecycle = LocalView.current.findViewTreeLifecycleOwner()?.lifecycle
    val listState = rememberLazyListState()
    var statuses by remember { mutableStateOf(emptyMap<String, String>()) }
    LaunchedEffect(context, lifecycle, listState) {
        lifecycle?.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            val visibleIds = snapshotFlow {
                listState.layoutInfo.visibleItemsInfo.asSequence()
                    .mapNotNull { it.key as? String }
                    .take(50)
                    .toList()
            }
            inboxStatusUpdates(visibleIds, TransferWorker.changes, TransferWorker.activeId) { ids ->
                withContext(Dispatchers.IO) {
                    try {
                        val peer = PairDevice.load(context)
                        val stored = Store.open(File(context.filesDir, "library").path).use {
                            it.transferStatuses(ids, peer?.libraryId)
                        }
                        InboxTransferSnapshot(stored, peer != null)
                    } catch (cancelled: CancellationException) {
                        throw cancelled
                    } catch (_: Exception) {
                        InboxTransferSnapshot(emptyMap(), null)
                    }
                }
            }.collect { statuses = it }
        }
    }
    DisposableEffect(lifecycle, playback) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_STOP) playback.stop()
        }
        lifecycle?.addObserver(observer)
        onDispose {
            lifecycle?.removeObserver(observer)
            playback.stop()
        }
    }

    val items = remember(vm.items, captureId) {
        if (captureId == null) vm.items.asReversed()
        else listOfNotNull(vm.items.firstOrNull { it.id == captureId })
    }
    val review = vm.review
    val correction = vm.correction
    val canRecognize = !vm.busy && review == null && correction == null && vm.recognizing == null
    if (review == null && correction == null) vm.notice?.let { message ->
        TextButton(onClick = vm::clearNotice) { Text(message) }
    }
    LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 20.dp, vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(20.dp),
    ) {
        if (items.isEmpty()) {
            item {
                val message = when {
                    vm.busy -> "Opening Inbox…"
                    captureId != null -> "Capture unavailable"
                    else -> "Nothing saved on this phone yet."
                }
                Text(message, style = MaterialTheme.typography.bodyLarge)
            }
        }
        items(items, key = { it.id }) { item ->
            val syncStatus = statuses[item.id] ?: "Checking…"
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    remember(item.created) { inboxDate(item.created) },
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    "Sync: $syncStatus",
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                item.sourceCreated?.let { created ->
                    Text("Follow-up to ${inboxDate(created)}", style = MaterialTheme.typography.labelMedium)
                }
                SelectionContainer {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        if (item.comment.isNotBlank()) Text(item.comment, style = MaterialTheme.typography.bodyLarge)
                        if (item.url.isNotBlank()) Text(item.url, color = MaterialTheme.colorScheme.primary)
                        val reading = item.reading
                        if (reading.title.isNotBlank()) Text("Book: ${reading.title}")
                        if (reading.chapter.isNotBlank()) Text("Chapter: ${reading.chapter}")
                        if (reading.location.isNotBlank()) Text("Location: ${reading.location}")
                    }
                }
                for ((index, part) in item.parts.withIndex()) {
                    when (part.role) {
                        "photo" -> {
                            InboxPhoto(part.path)
                            val running = vm.recognizing === part
                            TextButton(
                                onClick = {
                                    playback.stop()
                                    if (running) vm.cancelOcr() else vm.recognize(item, part)
                                },
                                enabled = running || canRecognize,
                                modifier = Modifier.heightIn(min = 48.dp),
                            ) { Text(if (running) "Cancel recognition" else "Recognize photo text") }
                        }
                        "audio" -> {
                            val active = playback.part == (item.id to index)
                            TextButton(
                                onClick = {
                                    if (active) playback.stop()
                                    else playback.play(item.id to index, part.path, vm::error)
                                },
                                modifier = Modifier.heightIn(min = 48.dp),
                            ) { Text(if (active) "Stop audio" else "Play audio") }
                        }
                    }
                }
                TextButton(
                    onClick = { playback.stop(); vm.beginCorrection(item) },
                    enabled = canRecognize,
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text("Correct capture") }
                if (item.hasComparison) {
                    TextButton(
                        onClick = { playback.stop(); vm.compare(item) },
                        enabled = canRecognize,
                        modifier = Modifier.heightIn(min = 48.dp),
                    ) { Text("Compare with original") }
                }
                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            }
        }
    }

    if (correction != null) CorrectionDialog(vm, correction)

    if (review != null) {
        AlertDialog(
            onDismissRequest = { if (!vm.busy) vm.cancelOcr() },
            properties = DialogProperties(dismissOnClickOutside = false),
            title = { Text(if (review.saved) "Saved review" else "Review photo text") },
            text = {
                Column(
                    Modifier.verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    InboxPhoto(review.photo.path)
                    if (review.machine.isNotEmpty()) {
                        Text("Machine extraction", style = MaterialTheme.typography.labelLarge)
                        SelectionContainer { Text(review.machine) }
                    }
                    OutlinedTextField(
                        value = review.reviewed,
                        onValueChange = vm::editOcr,
                        enabled = !vm.busy,
                        readOnly = review.saved,
                        label = { Text("Reviewed text") },
                        modifier = Modifier.fillMaxWidth(),
                        maxLines = 8,
                    )
                    vm.notice?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                }
            },
            confirmButton = {
                if (!review.saved) TextButton(
                    onClick = vm::saveOcr,
                    enabled = !vm.busy && review.reviewed.isNotBlank(),
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text("Save reviewed text") }
            },
            dismissButton = {
                TextButton(
                    onClick = vm::cancelOcr,
                    enabled = !vm.busy,
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text(if (review.saved) "Close" else "Cancel") }
            },
        )
    }
}

@Composable
private fun CorrectionDialog(vm: CaptureViewModel, draft: Draft) {
    val enabled = !vm.busy
    AlertDialog(
        onDismissRequest = { if (enabled) vm.cancelCorrection() },
        properties = DialogProperties(dismissOnClickOutside = false),
        title = { Text("Correct capture") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Column(
                    Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text(
                        "If delivery has started or its history is uncertain, add a comment. " +
                            "Sira saves a linked follow-up instead of changing the original.",
                    )
                    CorrectionField("Comment", draft.comment, enabled, singleLine = false) {
                        vm.editCorrection(draft.copy(comment = it))
                    }
                    CorrectionField("URL", draft.url, enabled) {
                        vm.editCorrection(draft.copy(url = it))
                    }
                    CorrectionField("Title (optional)", draft.reading.title, enabled) {
                        vm.editCorrection(draft.copy(reading = draft.reading.copy(title = it)))
                    }
                    CorrectionField("Chapter (optional)", draft.reading.chapter, enabled) {
                        vm.editCorrection(draft.copy(reading = draft.reading.copy(chapter = it)))
                    }
                    CorrectionField("Location (optional)", draft.reading.location, enabled) {
                        vm.editCorrection(draft.copy(reading = draft.reading.copy(location = it)))
                    }
                }
                vm.notice?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            }
        },
        confirmButton = {
            TextButton(
                onClick = vm::saveCorrection,
                enabled = enabled,
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text("Save correction") }
        },
        dismissButton = {
            TextButton(
                onClick = vm::cancelCorrection,
                enabled = enabled,
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text("Cancel") }
        },
    )
}

@Composable
private fun CorrectionField(
    label: String,
    value: String,
    enabled: Boolean,
    singleLine: Boolean = true,
    onChange: (String) -> Unit,
) {
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        enabled = enabled,
        label = { Text(label) },
        modifier = Modifier.fillMaxWidth(),
        singleLine = singleLine,
        maxLines = if (singleLine) 1 else 5,
    )
}

internal data class InboxTransferSnapshot(
    val stored: Map<String, TransferStatus>,
    val paired: Boolean?,
)

internal fun inboxStatusUpdates(
    visibleIds: Flow<List<String>>,
    changes: StateFlow<Long>,
    activeId: StateFlow<String?>,
    load: suspend (List<String>) -> InboxTransferSnapshot,
): Flow<Map<String, String>> = combine(visibleIds, changes) { ids, _ ->
    ids to if (ids.isEmpty()) null else load(ids)
}.combine(activeId) { (ids, snapshot), active ->
    val paired = snapshot?.paired
    ids.associateWith { id ->
        val status = snapshot?.stored?.get(id)
        when {
            status == TransferStatus.DELIVERED -> "Delivered to Mac"
            status == null || paired == null -> "Status unavailable"
            !paired -> "Unpaired"
            id == active -> "Sending"
            status == TransferStatus.ATTENTION -> "Needs attention"
            else -> "Pending"
        }
    }
}

@Composable
private fun InboxPhoto(path: String) {
    val photo by produceState<Result<ImageBitmap>?>(null, path) {
        value = withContext(Dispatchers.IO) {
            try {
                val bitmap = if (Build.VERSION.SDK_INT >= 28) {
                    ImageDecoder.decodeBitmap(ImageDecoder.createSource(File(path))) { decoder, info, _ ->
                        decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                        decoder.setTargetSampleSize(bitmapSampleSize(maxOf(info.size.width, info.size.height), 1600))
                    }
                } else {
                    decodeSampledBitmap(path, 1600)
                }
                Result.success(requireNotNull(bitmap).asImageBitmap())
            } catch (error: Exception) {
                Result.failure(error)
            }
        }
    }
    val image = photo?.getOrNull()
    if (image != null) {
        Image(
            bitmap = image,
            contentDescription = "Original photo preview",
            contentScale = ContentScale.Fit,
            modifier = Modifier.fillMaxWidth().heightIn(max = 360.dp),
        )
    } else {
        Text(
            if (photo == null) "Loading photo…" else "Photo unavailable",
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

private fun inboxDate(created: String): String = try {
    DateTimeFormatter.ofLocalizedDateTime(FormatStyle.MEDIUM, FormatStyle.SHORT)
        .withZone(ZoneId.systemDefault()).format(Instant.parse(created))
} catch (_: java.time.DateTimeException) {
    created
}

private class InboxPlayback {
    var part by mutableStateOf<Pair<String, Int>?>(null)
        private set
    private var player: MediaPlayer? = null

    fun play(key: Pair<String, Int>, path: String, onError: (String) -> Unit) {
        stop()
        fun failed() {
            stop()
            onError("This audio could not be played.")
        }
        try {
            val next = MediaPlayer()
            player = next
            part = key
            next.setAudioAttributes(AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
                .build())
            next.setOnPreparedListener { prepared ->
                if (player === prepared) {
                    try {
                        prepared.start()
                    } catch (_: IllegalStateException) {
                        failed()
                    }
                }
            }
            next.setOnCompletionListener { if (player === it) stop() }
            next.setOnErrorListener { source, _, _ ->
                if (player === source) failed()
                true
            }
            FileInputStream(path).use { next.setDataSource(it.fd) }
            next.prepareAsync()
        } catch (_: Exception) {
            failed()
        }
    }

    fun stop() {
        val previous = player
        player = null
        part = null
        previous?.release()
    }
}
