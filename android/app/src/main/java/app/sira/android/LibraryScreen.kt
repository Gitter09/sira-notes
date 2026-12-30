package app.sira.android

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import uniffi.learning_bridge.BridgeException
import uniffi.learning_bridge.ShelfPage

@Composable
internal fun LibraryScreen(onPair: () -> Unit, onCapture: () -> Unit, onReading: (Boolean) -> Unit) {
    PairedLibrary(onPair, unpaired = {
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Spacer(Modifier.height(16.dp))
            Icon(painterResource(R.drawable.ic_delivery), null, Modifier.size(54.dp),
                tint = MaterialTheme.colorScheme.primary)
            Text("Your library", Modifier.semantics { heading() },
                style = MaterialTheme.typography.headlineMedium, fontFamily = FontFamily.Serif)
            Text("Save a passage, photo or thought here, even offline. Pair with your Mac to read your notes.",
                color = MaterialTheme.colorScheme.onSurfaceVariant)
            Button(onClick = onCapture, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                shape = MaterialTheme.shapes.small) { Text("Capture something") }
            TextButton(onClick = onPair, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Pair with your Mac") }
        }
    }) { peer -> OfflineLibrary(peer, onReading) }
}

@Composable
internal fun PairedLibrary(
    onSettings: () -> Unit,
    unpaired: @Composable () -> Unit = { Message("Pair with your Mac in Settings to start using the offline library.", "Open Settings", onSettings) },
    content: @Composable (Peer) -> Unit,
) {
    val context = LocalContext.current.applicationContext
    val change by TransferWorker.changes.collectAsState()
    var attempt by remember { mutableIntStateOf(0) }
    val pairing by produceState<Result<Peer?>?>(null, change, attempt) {
        value = withContext(Dispatchers.IO) { runCatching { PairDevice.load(context) } }
    }
    val peer = pairing?.getOrNull()
    when {
        pairing == null -> Message("Opening offline library…")
        pairing?.isFailure == true -> Message("Could not open pairing settings.", "Retry") { attempt++ }
        peer == null -> unpaired()
        else -> key(peer.alias) { content(peer) }
    }
}

@Composable
private fun OfflineLibrary(peer: Peer, onReading: (Boolean) -> Unit) {
    val browser = androidx.compose.runtime.saveable.rememberSaveableStateHolder()
    var id by rememberSaveable { mutableStateOf<String?>(null) }
    var revision by rememberSaveable { mutableStateOf<String?>(null) }
    var offset by rememberSaveable { mutableIntStateOf(0) }
    val selected = id
    if (selected != null) {
        DisposableEffect(Unit) {
            onReading(true)
            onDispose { onReading(false) }
        }
        BackHandler { id = null }
        ReaderScreen(peer, selected, revision, offset) { id = null }
    } else browser.SaveableStateProvider("browse") {
        LibraryBrowser(peer) { target, version, start ->
            revision = version
            offset = start
            id = target
        }
    }
}

@Composable
internal fun LibraryBrowser(peer: Peer, open: (String, String?, Int) -> Unit) {
    val context = LocalContext.current.applicationContext
    val history = remember(peer.alias) { ReadingHistory(context, peer) }
    var collectionId by rememberSaveable(peer.alias) { mutableStateOf<String?>(null) }
    var collectionTitle by rememberSaveable(peer.alias) { mutableStateOf<String?>(null) }
    var query by rememberSaveable { mutableStateOf("") }
    var kind by rememberSaveable { mutableStateOf<String?>(null) }
    var cursor by rememberSaveable { mutableStateOf<String?>(null) }
    fun leaveCollection() {
        collectionId = null
        collectionTitle = null
        query = ""
        kind = "collection"
        cursor = null
    }
    val filtered = kind != null || query.isNotEmpty() || cursor != null
    BackHandler(filtered || collectionId != null) {
        if (filtered) {
            kind = null
            query = ""
            cursor = null
        } else leaveCollection()
    }
    val focus = LocalFocusManager.current
    val text = query.trim()
    val scroll = key(text, kind, cursor, collectionId) { rememberLazyListState() }
    val change by TransferWorker.changes.collectAsState()
    val home = text.isEmpty() && kind == null && cursor == null && collectionId == null
    var pins by remember { mutableStateOf(history.pins) }
    val recent = remember { history.recent }
    var attempt by remember { mutableIntStateOf(0) }
    var result by remember(text, kind, cursor, collectionId, change, attempt) {
        mutableStateOf<Result<Pair<ShelfPage, Map<String, String>>>?>(null)
    }
    LaunchedEffect(text, kind, cursor, collectionId, change, attempt) {
        if (text.isNotEmpty()) delay(220)
        result = try {
            Result.success(LibraryMirror.shelf(
                context, peer, text, kind, cursor, if (home) pins + recent else emptyList(), collectionId = collectionId,
            ))
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Result.failure(e)
        }
    }
    val page = result?.getOrNull()?.first
    val titles = result?.getOrNull()?.second.orEmpty()
    Column(Modifier.fillMaxSize()) {
        if (collectionId != null) {
            FlowRow(Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = ::leaveCollection, modifier = Modifier.heightIn(min = 48.dp)) { Text("All collections") }
                Text(collectionTitle?.takeIf { it.isNotBlank() } ?: "Collection", Modifier.semantics { heading() },
                    style = MaterialTheme.typography.titleMedium)
            }
        }
        OutlinedTextField(query, { query = it; cursor = null }, singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { focus.clearFocus() }),
            label = { Text(if (collectionId == null) "Search offline library" else "Search this collection") },
            shape = MaterialTheme.shapes.small,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp))
        if (!home) Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((value, label) in listOf(null to "All", "note" to "Notes", "source" to "Sources",
                "conversation" to "Conversations", "board" to "Boards", "collection" to "Collections")
                .filter { collectionId == null || it.first != "collection" }) {
                FilterChip(kind == value, { kind = value; cursor = null }, { Text(label) },
                    modifier = Modifier.heightIn(min = 48.dp),
                    colors = FilterChipDefaults.filterChipColors(
                        selectedContainerColor = MaterialTheme.colorScheme.primaryContainer,
                        selectedLabelColor = MaterialTheme.colorScheme.onPrimaryContainer,
                    ))
            }
        }
        when {
            result == null -> Message("Loading library…")
            page == null -> Message(when (result?.exceptionOrNull()) {
                is BridgeException.Unsupported -> "Sync with your Mac to replace this incompatible snapshot."
                is BridgeException.Invalid -> "Try a shorter or more specific search."
                else -> "Could not read the offline library."
            }, "Retry") { attempt++ }
            else -> LazyColumn(state = scroll, modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp)) {
                if (home) {
                    val visible = recent.filter { it in titles }
                    for ((heading, ids) in listOf("Continue reading" to visible.take(1), "Pinned" to pins.filter { it in titles },
                        "Recently opened" to visible.drop(1))) {
                        if (ids.isNotEmpty()) item { Heading(heading) }
                        items(ids, key = { "$heading:$it" }) { target ->
                            Entry(titles.getValue(target), "", {
                                val resume = history.resume(target)
                                open(target, resume?.first, resume?.second ?: 0)
                            }, if (heading == "Pinned") "Unpin" else null) {
                                history.toggle(target); pins = history.pins
                            }
                        }
                    }
                    item {
                        Entry("Collections", "Browse your offline collections", {
                            kind = "collection"
                            cursor = null
                        }, null) {}
                    }
                }
                item {
                    val stamp = page.refreshedAt?.let { DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT).format(Date(it)) }
                    val status = when (history.refresh) {
                        Refresh.DENIED -> if (stamp == null) "Upload only. Allow library access on your Mac." else "Read access withdrawn. Showing the last offline copy."
                        Refresh.UNREACHABLE, Refresh.FAILED, Refresh.REBUILD_REQUIRED -> "Refresh failed. Sync again in Settings."
                        Refresh.PUBLICATION_UNCONFIRMED -> "Refresh not confirmed. Sync again in Settings."
                        else -> if (stamp == null && page.rows.isEmpty()) "No snapshot yet. Allow library access on your Mac and sync in Settings." else null
                    }
                    if (status != null) Text(status)
                    if (stamp != null) Text("Offline copy · $stamp", style = MaterialTheme.typography.labelMedium)
                    if (page.restarted) Text("Library changed. Showing the first page.")
                    if (home && page.rows.isNotEmpty()) Heading("Browse")
                }
                if (page.rows.isEmpty() && page.refreshedAt != null) item {
                    Text(if (home) "Nothing saved in this offline library yet." else "No matches in the offline library.", Modifier.padding(vertical = 16.dp))
                }
                if (pins.size >= 48) item { Text("48 pins saved. Unpin an item to add another.") }
                items(page.rows, key = { it.id }) { row ->
                    val collection = row.kind == "collection"
                    Entry(row.title.ifBlank { if (collection) "Collection" else row.kind }, row.snippet, {
                        if (collection) {
                            collectionId = row.id
                            collectionTitle = row.title
                            query = ""
                            kind = null
                            cursor = null
                        } else open(row.id, row.revision, row.offset.toInt())
                    }, if (collection) null else if (row.id in pins) "Unpin" else if (pins.size < 48) "Pin" else null) {
                        history.toggle(row.id); pins = history.pins
                        if (home) attempt++
                    }
                }
                item {
                    FlowRow {
                        if (cursor != null) TextButton(onClick = { cursor = null }, modifier = Modifier.heightIn(min = 48.dp)) {
                            Text("First page")
                        }
                        page.next?.let { next ->
                            TextButton(onClick = { cursor = next }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Next page") }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Heading(label: String) {
    Text(label, Modifier.padding(top = 12.dp, bottom = 4.dp).semantics { heading() },
        color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge)
}

@Composable
private fun Entry(title: String, snippet: String, open: () -> Unit, action: String?, toggle: () -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).heightIn(min = 48.dp).clickable(onClick = open).padding(vertical = 8.dp),
            verticalArrangement = Arrangement.Center) {
            Text(title, style = MaterialTheme.typography.titleMedium)
            if (snippet.isNotBlank()) Text(snippet, maxLines = 2, overflow = TextOverflow.Ellipsis,
                fontFamily = FontFamily.Serif, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        if (action != null) TextButton(onClick = toggle, modifier = Modifier.heightIn(min = 48.dp)) { Text(action) }
    }
    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
}

@Composable
private fun Message(message: String, action: String? = null, click: () -> Unit = {}) {
    Column(Modifier.verticalScroll(rememberScrollState()).padding(16.dp)) {
        Text(message)
        if (action != null) TextButton(onClick = click, modifier = Modifier.heightIn(min = 48.dp)) { Text(action) }
    }
}
