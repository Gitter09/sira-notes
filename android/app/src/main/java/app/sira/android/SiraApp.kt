package app.sira.android

import android.os.StatFs
import android.text.format.Formatter
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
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
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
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
    var settingsReturn by rememberSaveable { mutableStateOf(Screen.Library) }
    // New entries overlay the current screen, even for identical payloads.
    var dismissed by rememberSaveable { mutableStateOf<Int?>(0) }
    var inboxCapture by rememberSaveable { mutableStateOf<String?>(null) }
    val screen = when {
        deliveryId != null -> Screen.Delivery
        dismissed != entryVersion -> Screen.Capture
        origin == Screen.Inbox && inboxCapture != null -> Screen.Delivery
        else -> origin
    }
    val states = rememberSaveableStateHolder()
    var reading by remember { mutableStateOf(false) }
    var pairing by rememberSaveable { mutableStateOf(false) }
    if (screen == Screen.Library && pairing) SyncPanel(onDismiss = { pairing = false })
    fun back() {
        if (screen == Screen.Delivery) {
            if (deliveryId != null) closeDelivery() else inboxCapture = null
            return
        }
        if (screen == Screen.Capture) {
            if (vm.recording) vm.stopRecording()
            dismissed = entryVersion
        } else origin = if (screen == Screen.Settings) settingsReturn else Screen.Library
    }
    fun capture() { if (screen != Screen.Capture) dismissed = null }
    fun settings() {
        if (screen == Screen.Capture) back()
        if (origin != Screen.Settings) {
            settingsReturn = origin
            origin = Screen.Settings
        }
    }
    BackHandler(screen != Screen.Library) { back() }
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Box(Modifier.widthIn(max = 760.dp).fillMaxSize()) {
            states.SaveableStateProvider(screen.name) {
                Column(Modifier.fillMaxSize()) {
                    val reader = screen == Screen.Library && reading
                    if (!reader) CompactToolbar(
                        title = when (screen) {
                            Screen.Delivery -> "Inbox capture"
                            Screen.Inbox -> "Phone history"
                            Screen.Capture -> "New capture"
                            Screen.Library -> ""
                            Screen.Settings -> "Settings"
                        },
                        brand = screen == Screen.Library,
                        onBack = if (screen == Screen.Library) null else ::back,
                        onSettings = if (screen == Screen.Library || screen == Screen.Inbox || screen == Screen.Capture) {
                            ::settings
                        } else null,
                    )
                    Box(Modifier.weight(1f).fillMaxWidth()) {
                        when (screen) {
                            Screen.Capture -> CaptureScreen(vm, entryVersion, if (dismissed != null) shortcut else null)
                            Screen.Inbox -> InboxScreen(vm, onOpen = { inboxCapture = it })
                            Screen.Delivery -> (deliveryId ?: inboxCapture)?.let { id -> key(id) { InboxScreen(vm, id) } }
                            Screen.Settings -> SettingsScreen()
                            Screen.Library -> LibraryScreen(onPair = { pairing = true }, onCapture = ::capture, onReading = { reading = it })
                        }
                    }
                    if (!reader && (screen == Screen.Library || screen == Screen.Capture || screen == Screen.Inbox)) {
                        CompactRail(screen) { target ->
                            if (target == Screen.Capture) capture()
                            else {
                                if (screen == Screen.Capture) back()
                                origin = target
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun CompactToolbar(
    title: String,
    brand: Boolean = false,
    onBack: (() -> Unit)? = null,
    onSettings: (() -> Unit)? = null,
) {
    Surface(color = MaterialTheme.colorScheme.surfaceVariant) {
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(horizontal = 16.dp),
            verticalAlignment = Alignment.CenterVertically) {
            if (onBack != null) TextButton(onClick = onBack, modifier = Modifier.heightIn(min = 48.dp)) { Text("Back") }
            if (brand) {
                Image(
                    painterResource(R.drawable.sira_wordmark),
                    contentDescription = "Sira",
                    modifier = Modifier.size(width = 106.dp, height = 32.dp),
                )
            }
            if (brand) Spacer(Modifier.weight(1f))
            else Text(title, Modifier.weight(1f).semantics { heading() },
                style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (onSettings != null) TextButton(onClick = onSettings, modifier = Modifier.heightIn(min = 48.dp)) {
                Text("Settings")
            }
        }
    }
    HorizontalDivider()
}

@Composable
private fun CompactRail(screen: Screen, navigate: (Screen) -> Unit) {
    val showIcons = LocalDensity.current.fontScale < 1.5f
    HorizontalDivider()
    Surface(color = MaterialTheme.colorScheme.surfaceVariant) {
        Row(Modifier.fillMaxWidth().selectableGroup().padding(horizontal = 16.dp)) {
            for (target in listOf(Screen.Library, Screen.Capture, Screen.Inbox)) {
                val selected = screen == target
                val color = if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant
                Box(Modifier.weight(1f).heightIn(min = 48.dp)
                    .selectable(selected, role = Role.Tab) { navigate(target) }) {
                    if (selected) Box(Modifier.align(Alignment.TopCenter).fillMaxWidth().height(2.dp).background(color))
                    Row(Modifier.align(Alignment.Center).padding(vertical = 8.dp),
                        horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                        if (showIcons) Canvas(Modifier.size(18.dp)) {
                            val u = size.width / 24f
                            fun line(x: Int, y: Int, endX: Int, endY: Int) =
                                drawLine(color, Offset(x * u, y * u), Offset(endX * u, endY * u), 1.7f * u)
                            when (target) {
                                Screen.Library -> { line(4, 4, 4, 20); line(9, 4, 9, 20); line(14, 5, 20, 19) }
                                Screen.Capture -> { line(12, 4, 12, 20); line(4, 12, 20, 12) }
                                else -> drawPath(Path().apply {
                                    moveTo(3 * u, 14 * u); lineTo(6 * u, 4 * u); lineTo(18 * u, 4 * u)
                                    lineTo(21 * u, 14 * u); lineTo(21 * u, 20 * u); lineTo(3 * u, 20 * u); close()
                                    moveTo(3 * u, 14 * u); lineTo(8 * u, 14 * u); lineTo(10 * u, 17 * u)
                                    lineTo(14 * u, 17 * u); lineTo(16 * u, 14 * u); lineTo(21 * u, 14 * u)
                                }, color, style = Stroke(1.7f * u))
                            }
                        }
                        Text(target.name, color = color, style = MaterialTheme.typography.labelMedium,
                            textAlign = TextAlign.Center)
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
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text("Pairing and sync", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
        Text("Pair a Mac, manage your connection or sync your library.",
            color = MaterialTheme.colorScheme.onSurfaceVariant)
        Button(onClick = { devices = true }, shape = MaterialTheme.shapes.small,
            modifier = Modifier.heightIn(min = 48.dp)) { Text("Devices") }
        HorizontalDivider()
        Text("On this phone", Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium)
        Text("Storage", style = MaterialTheme.typography.titleSmall)
        available?.let { Text("$it available on this phone") }
        Text("Inbox originals stay on this phone. Forgetting a Mac removes its offline library, not your captures.")
        DeliverySettings()
        HorizontalDivider()
        Text("About", Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium)
        Image(painterResource(R.drawable.sira_wordmark), "Sira", Modifier.width(106.dp))
    }
}
