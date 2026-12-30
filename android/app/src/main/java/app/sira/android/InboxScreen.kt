package app.sira.android

import android.graphics.ImageDecoder
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.os.Build
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Surface
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import java.time.LocalDate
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
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.withContext
import uniffi.learning_bridge.HistoryFilter
import uniffi.learning_bridge.TransferStatus

private fun captureDay(stamp: String): LocalDate? =
    runCatching { Instant.parse(stamp).atZone(ZoneId.systemDefault()).toLocalDate() }.getOrNull()

private val historyFilters = listOf(
    HistoryFilter.ALL to "All",
    HistoryFilter.PENDING to "Pending",
    HistoryFilter.DELIVERED to "Delivered",
    HistoryFilter.PROCESSED to "Processed",
    HistoryFilter.ARCHIVED to "Archived",
)

@Composable
internal fun InboxScreen(vm: CaptureViewModel, captureId: String? = null, onOpen: (String) -> Unit = {}) {
    val playback = remember { InboxPlayback() }
    var note by rememberSaveable { mutableStateOf<String?>(null) }
    var alias by rememberSaveable { mutableStateOf<String?>(null) }
    note?.let { id ->
        androidx.compose.ui.window.Dialog(
            onDismissRequest = { note = null },
            properties = androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false),
        ) {
            androidx.compose.material3.Surface(Modifier.fillMaxSize()) {
                PairedLibrary({ note = null }) { peer ->
                    if (peer.alias == alias) {
                        ReaderScreen(peer, id, null, 0) { note = null }
                    } else LaunchedEffect(peer.alias) { note = null }
                }
            }
        }
    }
    val lifecycle = LocalView.current.findViewTreeLifecycleOwner()?.lifecycle
    var filter by rememberSaveable(captureId) { mutableStateOf(HistoryFilter.ALL) }
    var before by rememberSaveable(captureId) { mutableStateOf<Long?>(null) }
    val listState = key(captureId, filter, before) { rememberLazyListState() }
    val activeId by TransferWorker.activeId.collectAsState()
    LaunchedEffect(vm, lifecycle, captureId, filter, before) {
        lifecycle?.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            TransferWorker.changes.collect { vm.loadHistory(filter, before, captureId) }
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

    val history = vm.history
    val historyError = vm.historyError
    // The ViewModel is shared by list and detail; don't render the previous request's rows as detail.
    val items = history?.rows.orEmpty().let { rows ->
        if (captureId == null) rows else rows.filter { it.id == captureId }
    }
    val today = LocalDate.now()
    val review = vm.review
    val correction = vm.correction
    val canRecognize = !vm.busy && review == null && correction == null && vm.recognizing == null
    LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (review == null && correction == null) vm.notice?.let { message ->
                    TextButton(onClick = vm::clearNotice) { Text(message) }
                }
                if (captureId == null) {
                    Row(Modifier.horizontalScroll(rememberScrollState())) {
                        fun select(choice: HistoryFilter) {
                            if (filter != choice) {
                                filter = choice
                                before = null
                            }
                        }
                        for ((choice, label) in historyFilters.take(3)) {
                            TextButton(onClick = { select(choice) }, modifier = Modifier.heightIn(min = 48.dp)
                                .semantics { selected = filter == choice }) {
                                Text(label, color = if (filter == choice) MaterialTheme.colorScheme.primary
                                    else MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }
                        Box {
                            var more by remember { mutableStateOf(false) }
                            val label = historyFilters.drop(3).firstOrNull { it.first == filter }?.second ?: "More"
                            TextButton(onClick = { more = true }, modifier = Modifier.heightIn(min = 48.dp)) { Text(label) }
                            DropdownMenu(expanded = more, onDismissRequest = { more = false }) {
                                for ((choice, option) in historyFilters.drop(3)) {
                                    DropdownMenuItem(text = { Text(option) }, onClick = { select(choice); more = false })
                                }
                            }
                        }
                    }
                }
                if (history != null && captureId == null) {
                    val refreshedAt = history.refreshedAt
                    if (history.paired) Text(
                        if (refreshedAt == null) "Mac review refresh time unknown."
                        else "Mac review snapshot: ${inboxDate(Instant.ofEpochMilli(refreshedAt).toString())}",
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    if (history.paired) {
                        TextButton(
                            onClick = { vm.retryDelivery() },
                            enabled = !vm.retrying,
                            modifier = Modifier.heightIn(min = 48.dp),
                        ) { Text(if (vm.retrying) "Retrying delivery…" else "Retry all pending") }
                    }
                }
                if (historyError != null) {
                    Text(historyError, color = MaterialTheme.colorScheme.error)
                    TextButton(
                        onClick = { vm.loadHistory(filter, before, captureId) },
                        modifier = Modifier.heightIn(min = 48.dp),
                    ) { Text("Reload Inbox") }
                } else if (items.isEmpty()) {
                    val message = when {
                        history == null -> "Opening Inbox…"
                        captureId != null -> "Capture unavailable"
                        history.refreshedAt == null && (filter == HistoryFilter.PROCESSED || filter == HistoryFilter.ARCHIVED) ->
                            "Mac review unknown. Refresh an authorized library to see results."
                        before != null -> "No older captures."
                        filter == HistoryFilter.ALL -> "Nothing saved on this phone yet."
                        else -> "No ${historyFilters.first { it.first == filter }.second.lowercase()} captures."
                    }
                    Text(message, style = MaterialTheme.typography.bodyLarge)
                }
                if (captureId == null) {
                    val next = history?.next
                    if (before != null || next != null) {
                        Row {
                            if (before != null) {
                                TextButton(
                                    onClick = { before = null },
                                    modifier = Modifier.heightIn(min = 48.dp),
                                ) { Text("Newest") }
                            }
                            if (next != null) {
                                TextButton(
                                    onClick = { before = next },
                                    modifier = Modifier.heightIn(min = 48.dp),
                                ) { Text("Older") }
                            }
                        }
                    }
                }
            }
        }
        itemsIndexed(items, key = { _, item -> item.id }) { index, item ->
            val syncStatus = inboxSyncStatus(item.delivery, history?.paired, item.id == activeId)
            val stamp = remember(item.created) { inboxDate(item.created) }
            if (captureId == null) {
                val day = captureDay(item.created)
                if (index == 0 || day != captureDay(items[index - 1].created)) {
                    val heading = when (day) {
                        today -> "Today"
                        today.minusDays(1) -> "Yesterday"
                        else -> day?.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM)) ?: "Unknown date"
                    }
                    Text(heading, Modifier.padding(top = 12.dp), color = MaterialTheme.colorScheme.primary,
                        style = MaterialTheme.typography.labelLarge)
                }
                val title = item.comment.lineSequence().firstOrNull { it.isNotBlank() }
                    ?: item.url.ifBlank { item.reading.title.ifBlank {
                        when (item.parts.firstOrNull()?.role) {
                            "photo" -> "Photo capture"
                            "audio" -> "Audio capture"
                            else -> "Capture"
                        }
                    } }
                Column(Modifier.fillMaxWidth().heightIn(min = 48.dp)
                    .clickable(role = Role.Button) { onOpen(item.id) }.padding(vertical = 8.dp)) {
                    Text(title, style = MaterialTheme.typography.titleMedium, fontFamily = FontFamily.Serif,
                        maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text("${if (item.processed) "Processed" else syncStatus} · $stamp",
                        style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                HorizontalDivider()
                return@itemsIndexed
            }
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Surface(color = MaterialTheme.colorScheme.surfaceVariant, shape = MaterialTheme.shapes.small) {
                    Column(Modifier.fillMaxWidth().padding(12.dp)) {
                        Text("Saved on this phone", style = MaterialTheme.typography.titleMedium)
                        Text("$syncStatus · $stamp", style = MaterialTheme.typography.bodyMedium)
                    }
                }
                val reviewStatus = when {
                    item.archived == true && item.processed -> "Processed · Archived"
                    item.archived == true -> "Archived"
                    item.processed -> "Processed"
                    item.archived == null -> "Unknown"
                    else -> "Awaiting review"
                }
                Text(
                    "Review: $reviewStatus",
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                if (item.noteId != null && history?.alias != null) {
                    TextButton(onClick = {
                        playback.stop()
                        alias = history.alias
                        note = item.noteId
                    }) { Text("Open resulting note") }
                } else if (item.processed) {
                    Text("Resulting note unavailable on this phone.", style = MaterialTheme.typography.labelMedium)
                }
                item.sourceCreated?.let { created ->
                    Text("Follow-up to ${inboxDate(created)}", style = MaterialTheme.typography.labelMedium)
                }
                SelectionContainer {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        item.quotation?.let { quote ->
                            Surface(color = MaterialTheme.colorScheme.surfaceVariant, shape = MaterialTheme.shapes.small) {
                                Text(quote, Modifier.fillMaxWidth().padding(12.dp), fontFamily = FontFamily.Serif)
                            }
                            item.locator?.let { Text(it, style = MaterialTheme.typography.labelMedium) }
                        }
                        if (item.comment.isNotBlank()) Text(item.comment, style = MaterialTheme.typography.bodyLarge,
                            fontFamily = FontFamily.Serif)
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

internal fun inboxSyncStatus(status: TransferStatus?, paired: Boolean?, active: Boolean): String = when {
    status == TransferStatus.DELIVERED -> "Delivered to Mac"
    status == null || paired == null -> "Status unavailable"
    !paired -> "Unpaired"
    active -> "Sending"
    status == TransferStatus.ATTENTION -> "Needs attention"
    else -> "Pending"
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
