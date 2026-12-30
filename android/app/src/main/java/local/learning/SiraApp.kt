package local.learning

import android.os.StatFs
import android.text.format.Formatter
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private enum class Screen { Library, Inbox, Settings, Capture, Delivery }

@Composable
internal fun SiraApp(
    vm: CaptureViewModel, entryVersion: Int, shortcut: String?,
    deliveryId: String?, closeDelivery: () -> Unit,
) {
    var origin by rememberSaveable { mutableStateOf(Screen.Library) }
    // New entries overlay the current screen, even for identical payloads.
    var dismissed by rememberSaveable { mutableStateOf<Int?>(0) }
    val screen = when {
        deliveryId != null -> Screen.Delivery
        dismissed != entryVersion -> Screen.Capture
        else -> origin
    }
    val states = rememberSaveableStateHolder()
    fun back() {
        if (screen == Screen.Delivery) return closeDelivery()
        if (screen == Screen.Capture) {
            if (vm.recording) vm.stopRecording()
            dismissed = entryVersion
        } else origin = Screen.Library
    }
    BackHandler(screen != Screen.Library) { back() }
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Box(Modifier.widthIn(max = 760.dp).fillMaxSize()) {
            states.SaveableStateProvider(screen.name) {
                if (screen == Screen.Capture) {
                    CaptureScreen(vm, entryVersion, shortcut, ::back)
                } else {
                    Column(Modifier.fillMaxSize().imePadding()) {
                        Surface(color = MaterialTheme.colorScheme.surfaceVariant) {
                            Row(Modifier.fillMaxWidth().heightIn(min = 56.dp), verticalAlignment = Alignment.CenterVertically) {
                                if (screen != Screen.Library) TextButton(onClick = ::back) { Text("Back") }
                                Text(if (screen == Screen.Delivery) "Inbox capture" else screen.name,
                                    Modifier.padding(horizontal = 16.dp),
                                    style = MaterialTheme.typography.headlineSmall, fontFamily = FontFamily.Serif)
                            }
                        }
                        HorizontalDivider()
                        when (screen) {
                            Screen.Inbox -> InboxScreen(vm)
                            Screen.Delivery -> key(deliveryId) { InboxScreen(vm, requireNotNull(deliveryId)) }
                            Screen.Settings -> SettingsScreen()
                            else -> {
                                Box(Modifier.weight(1f)) {
                                    LibraryScreen(onSettings = { origin = Screen.Settings })
                                }
                                HorizontalDivider()
                                FlowRow(Modifier.fillMaxWidth().padding(8.dp), horizontalArrangement = Arrangement.SpaceEvenly) {
                                    TextButton(onClick = { origin = Screen.Inbox }) { Text("Inbox") }
                                    Button(onClick = { dismissed = null }) { Text("Capture") }
                                    TextButton(onClick = { origin = Screen.Settings }) { Text("Settings") }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SettingsScreen() {
    var devices by rememberSaveable { mutableStateOf(false) }
    if (devices) SyncPanel(onDismiss = { devices = false })
    val context = LocalContext.current
    val available by produceState<String?>(null, devices) {
        value = withContext(Dispatchers.IO) {
            Formatter.formatFileSize(context, StatFs(context.filesDir.path).availableBytes)
        }
    }
    Column(Modifier.verticalScroll(rememberScrollState()).padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        TextButton(onClick = { devices = true }) { Text("Devices") }
        HorizontalDivider()
        DeliverySettings()
        HorizontalDivider()
        Text("Storage", style = MaterialTheme.typography.titleMedium)
        available?.let { Text("$it available on this phone") }
        Text("Inbox originals stay on this phone. Forgetting a Mac removes its offline library, not your captures.")
    }
}
