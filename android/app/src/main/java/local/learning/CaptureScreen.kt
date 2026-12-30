package local.learning

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun CaptureScreen(vm: CaptureViewModel, entryVersion: Int, shortcut: String?, onBack: () -> Unit) {
    var handled by rememberSaveable { mutableStateOf<Int?>(null) }
    val snackbar = remember { SnackbarHostState() }
    val focus = LocalFocusManager.current
    val context = LocalContext.current
    val pickPhoto = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) vm.importPhoto(uri)
    }
    val microphone = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) vm.startRecording() else vm.error("Microphone permission denied. Your draft is unchanged.")
    }
    val notice = vm.notice
    LaunchedEffect(notice) {
        if (notice != null) {
            snackbar.showSnackbar(notice, withDismissAction = true)
            if (vm.notice == notice) vm.clearNotice()
        }
    }

    val draft = vm.draft
    val ready = draft != null && !vm.busy && !vm.recording
    val canSave = draft != null &&
        (draft.comment.isNotBlank() || draft.url.isNotBlank() || draft.parts.isNotEmpty())
    Scaffold(
        modifier = Modifier.imePadding(),
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = {
                    Text(
                        "Capture",
                        style = MaterialTheme.typography.headlineSmall,
                        fontFamily = FontFamily.Serif,
                    )
                },
                navigationIcon = {
                    TextButton(onClick = onBack) { Text("Back") }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.surfaceVariant),
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
        bottomBar = {
            Column(Modifier.navigationBarsPadding()) {
                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                Button(
                    onClick = { focus.clearFocus(); vm.save() },
                    enabled = ready && canSave,
                    modifier = Modifier.padding(horizontal = 24.dp, vertical = 8.dp)
                        .fillMaxWidth().heightIn(min = 48.dp),
                ) { Text("Save") }
            }
        },
    ) { padding ->
        Box(Modifier.fillMaxSize().padding(padding).consumeWindowInsets(padding)) {
            if (draft == null) {
                Text(
                    if (vm.busy) "Opening draft…" else notice ?: "Draft unavailable. Reopen the app to try again.",
                    modifier = Modifier.padding(24.dp),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            } else {
                key(draft.id) {
                    var linkFocused by remember { mutableStateOf(false) }
                    val list = rememberLazyListState()
                    val noteFocus = remember { FocusRequester() }
                    LaunchedEffect(entryVersion) {
                        if (handled == entryVersion) return@LaunchedEffect
                        when (shortcut) {
                            ACTION_TEXT -> list.scrollToItem(0)
                            ACTION_VOICE -> {
                                focus.clearFocus()
                                list.scrollToItem(if (draft.url.isNotEmpty() || linkFocused) 2 else 1)
                                handled = entryVersion
                            }
                        }
                    }
                    LazyColumn(
                        state = list,
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(start = 24.dp, end = 24.dp, top = 12.dp, bottom = 24.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        item {
                            OutlinedTextField(
                                value = draft.comment,
                                onValueChange = vm::edit,
                                modifier = Modifier.fillMaxWidth().focusRequester(noteFocus),
                                label = { Text("Note") },
                                textStyle = MaterialTheme.typography.bodyLarge.copy(fontFamily = FontFamily.Serif),
                                placeholder = { Text("What do you want to remember?") },
                                minLines = 4,
                                maxLines = 8,
                                readOnly = vm.busy,
                            )
                            LaunchedEffect(entryVersion, vm.busy) {
                                if (shortcut == ACTION_TEXT && handled != entryVersion && !vm.busy) {
                                    noteFocus.requestFocus()
                                    handled = entryVersion
                                }
                            }
                        }
                        if (draft.url.isNotEmpty() || linkFocused) {
                            item {
                                OutlinedTextField(
                                    value = draft.url,
                                    onValueChange = vm::setUrl,
                                    modifier = Modifier.fillMaxWidth().onFocusChanged { linkFocused = it.isFocused },
                                    label = { Text("URL") },
                                    singleLine = true,
                                    readOnly = vm.busy,
                                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                                )
                            }
                        }
                        item {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                OutlinedButton(
                                    onClick = { pickPhoto.launch(arrayOf("image/*")) },
                                    enabled = ready,
                                    modifier = Modifier.weight(1f).heightIn(min = 48.dp),
                                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                                ) { Text("Import photo", textAlign = TextAlign.Center) }
                                OutlinedButton(
                                    onClick = {
                                        if (vm.recording) vm.stopRecording()
                                        else if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) ==
                                            PackageManager.PERMISSION_GRANTED
                                        ) vm.startRecording()
                                        else microphone.launch(Manifest.permission.RECORD_AUDIO)
                                    },
                                    enabled = !vm.busy,
                                    modifier = Modifier.weight(1f).heightIn(min = 48.dp),
                                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                                ) {
                                    Text(if (vm.recording) "Stop recording" else "Record audio", textAlign = TextAlign.Center)
                                }
                            }
                            if (vm.recording) {
                                Text(
                                    "Recording…",
                                    modifier = Modifier.padding(top = 6.dp),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                        itemsIndexed(draft.parts, key = { _, part -> part.path }) { index, part ->
                            val photo = part.role == "photo"
                            val label = "${if (photo) "Photo" else "Recording"} ${index + 1}"
                            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                            Row(
                                modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(label, modifier = Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
                                TextButton(
                                    onClick = { vm.remove(part) },
                                    enabled = ready,
                                    modifier = Modifier.semantics { contentDescription = "Remove $label" },
                                ) { Text("Remove") }
                            }
                            if (photo) PhotoPreview(part.path, label)
                        }
                        item {
                            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                            ReadingContext(draft.reading, vm.recent, vm::setReading, enabled = !vm.busy)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun PhotoPreview(path: String, label: String) {
    val preview by produceState<ImageBitmap?>(null, path) {
        value = withContext(Dispatchers.IO) {
            decodeSampledBitmap(path, 512)?.asImageBitmap()
        }
    }
    preview?.let {
        Image(
            bitmap = it,
            contentDescription = "$label preview",
            modifier = Modifier.fillMaxWidth().heightIn(max = 192.dp),
            alignment = Alignment.CenterStart,
        )
    }
}
