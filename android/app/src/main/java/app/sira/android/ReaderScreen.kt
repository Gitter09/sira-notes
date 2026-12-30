package app.sira.android

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadataRetriever
import android.widget.MediaController
import android.widget.VideoView
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Button
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Surface
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.edit
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.learning_bridge.ReadingPage

@Composable
internal fun ReaderScreen(peer: Peer, id: String, revision: String?, offset: Int, onBack: () -> Unit) {
    key(peer.alias, id, revision, offset) {
        var searching by rememberSaveable { mutableStateOf(false) }
        var routes by rememberSaveable { mutableStateOf(listOf(id, revision, offset.toString())) }
        val holder = rememberSaveableStateHolder()
        val route = routes.size - 3
        fun back() {
            when {
                searching -> searching = false
                route == 0 -> onBack()
                else -> {
                    holder.removeState(route)
                    routes = routes.take(route)
                }
            }
        }
        fun open(target: String, pinned: String?, position: Int) {
            routes = routes + listOf(target, pinned, position.toString())
            searching = false
        }
        BackHandler(onBack = ::back)
        if (searching) {
            Column {
                TextButton(onClick = ::back, modifier = Modifier.heightIn(min = 48.dp)) { Text("Return to reading") }
                LibraryBrowser(peer, ::open)
            }
        } else {
            holder.SaveableStateProvider(route) {
                ReaderDocument(
                    peer, checkNotNull(routes[route]), routes[route + 1],
                    checkNotNull(routes[route + 2]).toInt(), ::back, { searching = true },
                    { link -> open(link.id, link.revision, 0) },
                )
            }
        }
    }
}

@Composable
private fun ReaderDocument(
    peer: Peer, id: String, revision: String?, offset: Int,
    onBack: () -> Unit, onSearch: () -> Unit, onOpen: (uniffi.learning_bridge.ReadingConnection) -> Unit,
) {
    val context = LocalContext.current
    key(peer.alias, id, revision, offset) {
        val history = remember(context, peer) { ReadingHistory(context, peer) }
        var currentOffset by rememberSaveable { mutableIntStateOf(offset) }
        var requestedRevision by rememberSaveable { mutableStateOf(revision) }
        var attempt by remember { mutableIntStateOf(0) }
        val preferences = remember(context) { context.getSharedPreferences("reader-appearance", Context.MODE_PRIVATE) }
        var size by remember(preferences) { mutableIntStateOf(preferences.getInt("size", 18).coerceIn(14, 32)) }
        var leading by remember(preferences) { mutableIntStateOf(preferences.getInt("leading", 9).coerceIn(4, 18)) }
        var appearance by remember { mutableStateOf(false) }
        val change by TransferWorker.changes.collectAsState()
        val result = key(currentOffset, attempt) {
            // A delivery update must not dispose an open thought sheet or its save coroutine.
            produceState<Result<ReadingPage>?>(null, context, peer, change) {
                value = readerAttempt {
                    LibraryMirror.read(context, peer, id, requestedRevision, currentOffset).also {
                        requestedRevision = it.revision
                    }
                }
            }.value
        }
        val page = result?.getOrNull()
        var connecting by rememberSaveable { mutableStateOf(false) }
        if (connecting && page != null) {
            BackHandler { connecting = false }
            ReaderConnections(context, peer, id, page, { connecting = false }) { link ->
                connecting = false
                onOpen(link)
            }
        } else Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            Surface(color = MaterialTheme.colorScheme.surfaceVariant) {
                FlowRow(Modifier.fillMaxWidth().padding(horizontal = 16.dp), horizontalArrangement = Arrangement.SpaceBetween) {
                    TextButton(onClick = onBack, modifier = Modifier.heightIn(min = 48.dp)) { Text("Back") }
                    Box {
                        TextButton(onClick = { appearance = true }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Reader options") }
                        DropdownMenu(expanded = appearance, onDismissRequest = { appearance = false }) {
                            DropdownMenuItem(text = { Text("Search library") }, onClick = {
                                appearance = false
                                onSearch()
                            })
                            DropdownMenuItem(text = { Text("Connections") }, enabled = page != null, onClick = {
                                appearance = false
                                connecting = true
                            })
                            DropdownMenuItem(text = { Text("Increase text size") }, enabled = size < 32, onClick = {
                                size += 2
                                preferences.edit { putInt("size", size) }
                            })
                            DropdownMenuItem(text = { Text("Decrease text size") }, enabled = size > 14, onClick = {
                                size -= 2
                                preferences.edit { putInt("size", size) }
                            })
                            DropdownMenuItem(text = { Text("Increase line spacing") }, enabled = leading < 18, onClick = {
                                leading++
                                preferences.edit { putInt("leading", leading) }
                            })
                            DropdownMenuItem(text = { Text("Decrease line spacing") }, enabled = leading > 4, onClick = {
                                leading--
                                preferences.edit { putInt("leading", leading) }
                            })
                        }
                    }
                }
            }
            HorizontalDivider()
            when {
                result == null -> ReaderStatus("Loading offline page…")
                page == null -> Column(Modifier.padding(horizontal = 20.dp)) {
                    ReaderStatus(when (result.exceptionOrNull()) {
                        is uniffi.learning_bridge.BridgeException.NotFound -> "This revision is no longer in the offline copy."
                        else -> "Could not read this page offline."
                    })
                    TextButton(onClick = { attempt++ }) { Text("Retry") }
                }
                else -> {
                    key(page.revision, currentOffset) {
                        Box(Modifier.weight(1f).widthIn(max = 640.dp).fillMaxWidth()) {
                            ReaderPage(page, id, currentOffset, history, context, peer, size, leading)
                        }
                    }
                    val previous = page.previous?.takeIf { it <= Int.MAX_VALUE.toUInt() }?.toInt()
                    val next = page.next?.takeIf { it <= Int.MAX_VALUE.toUInt() }?.toInt()
                    if (previous != null || next != null) {
                        fun navigate(destination: Int?) {
                            if (destination != null) {
                                requestedRevision = page.revision
                                currentOffset = destination
                            }
                        }
                        HorizontalDivider()
                        FlowRow(Modifier.widthIn(max = 640.dp).fillMaxWidth().padding(horizontal = 16.dp), horizontalArrangement = Arrangement.SpaceBetween) {
                            TextButton(enabled = previous != null, onClick = { navigate(previous) },
                                modifier = Modifier.heightIn(min = 48.dp)) { Text("Previous page") }
                            TextButton(enabled = next != null, onClick = { navigate(next) },
                                modifier = Modifier.heightIn(min = 48.dp)) { Text("Next page") }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ReaderPage(
    page: ReadingPage, id: String, offset: Int, history: ReadingHistory,
    context: Context, peer: Peer, size: Int, leading: Int,
) {
    val passages = page.passages
    val saved = remember(history, id, page.revision, offset) { history.position(id, page.revision, offset) }
    val index = remember(passages, saved) { passages.indexOfFirst { it.anchor == saved?.first } }
    val initialScroll = saved?.second?.takeIf { index >= 0 }?.coerceAtLeast(0) ?: 0
    val scroll = rememberLazyListState(if (index >= 0) index else page.focus.toInt(), initialScroll)
    fun position(): Pair<String, Int>? {
        if (scroll.layoutInfo.visibleItemsInfo.isEmpty()) return null
        val passage = passages.getOrNull(scroll.firstVisibleItemIndex) ?: return null
        return passage.anchor to scroll.firstVisibleItemScrollOffset
    }
    val savePosition = remember(history, id, page, offset) {
        var last: Pair<String, Int>? = null
        val save: (Pair<String, Int>?) -> Unit = { current ->
            if (current != null && current != last) {
                history.remember(id, page.revision, offset, current.first, current.second)
                last = current
            }
        }
        save
    }
    LaunchedEffect(scroll, savePosition) {
        snapshotFlow { position() }.conflate().collect {
            savePosition(it)
            delay(250)
        }
    }
    DisposableEffect(scroll, savePosition) { onDispose { savePosition(position()) } }

    var selectedAnchor by rememberSaveable { mutableStateOf<String?>(null) }
    var selection by rememberSaveable { mutableStateOf<String?>(null) }
    var captureAnchor by rememberSaveable { mutableStateOf<String?>(null) }
    var captureQuote by rememberSaveable { mutableStateOf("") }
    var savedThought by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        LazyColumn(
            state = scroll,
            modifier = Modifier.weight(1f).fillMaxWidth(),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(20.dp),
        ) {
            if (passages.isEmpty()) item {
                ReaderTitle(page)
                ReaderStatus("No passages on this page.")
            }
            itemsIndexed(passages, key = { i, passage -> "${i}:${passage.anchor}" }) { i, passage ->
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (i == 0) ReaderTitle(page)
                    if (passage.locator.isNotBlank()) {
                        Text(passage.locator, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    if (passage.text.isNotBlank()) {
                        val field = remember(passage.text) { TextFieldState(passage.text) }
                        LaunchedEffect(field) {
                            snapshotFlow { field.selection }.collect { range ->
                                if (!range.collapsed) {
                                    selectedAnchor = passage.anchor
                                    selection = passage.text.substring(range.min, range.max)
                                } else if (selectedAnchor == passage.anchor) {
                                    selectedAnchor = null
                                    selection = null
                                }
                            }
                        }
                        BasicTextField(
                            state = field,
                            readOnly = true,
                            modifier = Modifier.fillMaxWidth(),
                            textStyle = MaterialTheme.typography.bodyLarge.copy(
                                color = MaterialTheme.colorScheme.onSurface, fontFamily = FontFamily.Serif,
                                fontSize = size.sp, lineHeight = (size + leading).sp,
                            ),
                        )
                    }
                    passage.digest?.let { digest -> key(digest) { ReaderAttachment(context, peer, digest) } }
                }
            }
        }
        if (savedThought) ReaderStatus("Thought saved to Inbox on this phone.")
        if (passages.any { it.text.isNotBlank() }) {
            Button(
                onClick = {
                    val selected = passages.firstOrNull { it.anchor == selectedAnchor && selection != null }
                    val source = selected ?: passages.drop(scroll.firstVisibleItemIndex).firstOrNull { it.text.isNotBlank() }
                        ?: passages.last { it.text.isNotBlank() }
                    savedThought = false
                    captureQuote = selection?.takeIf { selected != null } ?: source.text
                    captureAnchor = source.anchor
                },
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).heightIn(min = 48.dp),
                shape = RoundedCornerShape(4.dp),
            ) { Text("Capture a thought") }
        }
        val captured = passages.firstOrNull { it.anchor == captureAnchor }
        if (captured != null) {
            ThoughtSheet(
                context, peer, id, page, captured.anchor, captured.locator, captureQuote,
                onDismiss = { captureAnchor = null },
                onSaved = { captureAnchor = null; savedThought = true },
            )
        }
    }
}

@Composable
private fun ReaderTitle(page: ReadingPage) {
    Text(
        page.title.ifBlank { page.kind.replaceFirstChar { it.uppercase() } },
        Modifier.padding(bottom = 10.dp).semantics { heading() },
        style = MaterialTheme.typography.headlineMedium,
        fontFamily = FontFamily.Serif,
    )
}

@Composable
private fun ReaderStatus(message: String) {
    Text(message, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, style = MaterialTheme.typography.bodyLarge)
}

@Composable
private fun ReaderAttachment(context: Context, peer: Peer, digest: String) {
    val scope = rememberCoroutineScope()
    var result by remember { mutableStateOf<Result<String?>?>(null) }
    var downloading by remember { mutableStateOf(false) }
    LaunchedEffect(context, peer, digest) {
        result = readerAttempt { LibraryMirror.cached(context, peer, digest) }
    }
    val path = result?.getOrNull()
    when {
        downloading -> ReaderStatus("Downloading original…")
        path != null -> key(path) { CachedReaderMedia(path) }
        result == null -> ReaderStatus("Checking for an offline original…")
        else -> {
            ReaderStatus(if (result?.isFailure == true) "Could not get the original. You can still read this passage offline." else "Original not saved on this phone. Download it from your Mac to use it offline.")
            TextButton(onClick = {
                downloading = true
                scope.launch {
                    try {
                        result = readerAttempt {
                            LibraryMirror.download(context, peer, digest) ?: error("Original unavailable")
                        }
                    } finally {
                        downloading = false
                    }
                }
            }) { Text("Download original") }
        }
    }
}

private data class ReaderMedia(val image: Bitmap? = null, val playable: Boolean = false)

private fun inspectReaderMedia(path: String): ReaderMedia {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(path, bounds)
    if (bounds.outWidth > 0 && bounds.outHeight > 0) {
        var sample = 1
        while (maxOf(bounds.outWidth, bounds.outHeight) / sample > 1600) sample *= 2
        return ReaderMedia(image = BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample }))
    }
    val metadata = MediaMetadataRetriever()
    return try {
        metadata.setDataSource(path)
        ReaderMedia(playable = metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO) == "yes" ||
            metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_VIDEO) == "yes")
    } finally {
        metadata.release()
    }
}

@Composable
private fun CachedReaderMedia(path: String) {
    val result by produceState<Result<ReaderMedia>?>(null, path) {
        value = readerAttempt { withContext(Dispatchers.IO) { inspectReaderMedia(path) } }
    }
    val media = result?.getOrNull()
    val image = media?.image
    var playing by remember { mutableStateOf(false) }
    var playbackFailed by remember { mutableStateOf(false) }
    when {
        result == null -> ReaderStatus("Opening offline original…")
        image != null -> {
            val bitmap = remember(image) { image.asImageBitmap() }
            Image(bitmap, contentDescription = "Original image", modifier = Modifier.fillMaxWidth().heightIn(max = 420.dp))
        }
        media?.playable == true -> {
            TextButton(onClick = { playing = !playing; playbackFailed = false }) {
                Text(if (playing) "Close player" else "Play offline original")
            }
            if (playbackFailed) ReaderStatus("Could not play this original on this phone.")
            if (playing) AndroidView(
                factory = { context ->
                    VideoView(context).apply {
                        contentDescription = "Offline original player"
                        setMediaController(MediaController(context))
                        setOnErrorListener { _, _, _ ->
                            playing = false
                            playbackFailed = true
                            true
                        }
                        setOnPreparedListener { start() }
                        setVideoPath(path)
                    }
                },
                onRelease = { it.stopPlayback() },
                modifier = Modifier.fillMaxWidth().height(216.dp),
            )
        }
        else -> ReaderStatus("This original is saved offline but cannot be shown here.")
    }
}

internal inline fun <T> readerAttempt(block: () -> T): Result<T> = try {
    Result.success(block())
} catch (error: CancellationException) {
    throw error
} catch (error: Exception) {
    Result.failure(error)
}
