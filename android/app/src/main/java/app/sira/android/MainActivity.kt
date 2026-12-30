package app.sira.android

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.background
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Shapes
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color

internal const val ACTION_TEXT = "app.sira.android.action.TEXT"
internal const val ACTION_VOICE = "app.sira.android.action.VOICE"

class MainActivity : ComponentActivity() {
    private val vm: CaptureViewModel by viewModels()
    private var entryVersion by mutableIntStateOf(0)
    private var shortcut: String? = null
    private var deliveryId by mutableStateOf<String?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (savedInstanceState == null) {
            acceptEntry(intent)
        } else {
            entryVersion = savedInstanceState.getInt(ENTRY_VERSION)
            shortcut = savedInstanceState.getString(ENTRY_SHORTCUT)
            deliveryId = savedInstanceState.getString(ACTION_DELIVERY)
        }
        setContent {
            MaterialTheme(
                colorScheme = if (isSystemInDarkTheme()) DarkPaper else LightPaper,
                shapes = CompactShapes,
            ) {
                Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surfaceVariant).safeDrawingPadding()) {
                    Surface(Modifier.fillMaxSize()) {
                        SiraApp(vm, entryVersion, shortcut, deliveryId) { deliveryId = null }
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        // Consume the event without replacing the task's original launch intent.
        acceptEntry(intent)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putInt(ENTRY_VERSION, entryVersion)
        outState.putString(ENTRY_SHORTCUT, shortcut)
        outState.putString(ACTION_DELIVERY, deliveryId)
    }

    override fun onStop() {
        if (vm.recording) vm.stopRecording()
        super.onStop()
    }

    private fun acceptEntry(intent: Intent) {
        shortcut = when (intent.action) {
            ACTION_DELIVERY -> {
                val id = intent.data?.lastPathSegment ?: return
                if (id.length != 36) return
                if (vm.recording) vm.stopRecording()
                deliveryId = id
                return
            }
            Intent.ACTION_SEND -> { vm.share(intent); null }
            ACTION_TEXT, ACTION_VOICE -> intent.action
            else -> return
        }
        deliveryId = null
        entryVersion++
    }
}

private const val ENTRY_VERSION = "entryVersion"
private const val ENTRY_SHORTCUT = "entryShortcut"

private val CompactCorner = RoundedCornerShape(4.dp)
private val CompactShapes = Shapes(
    extraSmall = CompactCorner, small = CompactCorner, medium = CompactCorner,
    large = CompactCorner, extraLarge = CompactCorner,
)

private val LightPaper = lightColorScheme(
    primary = Color(0xFF245841),
    primaryContainer = Color(0xFFE6EEE6),
    onPrimaryContainer = Color(0xFF173827),
    background = Color(0xFFFFFEFB),
    onBackground = Color(0xFF242722),
    surface = Color(0xFFFFFEFB),
    onSurface = Color(0xFF242722),
    surfaceVariant = Color(0xFFF5F4EF),
    surfaceContainerLow = Color(0xFFF8F7F2),
    surfaceContainer = Color(0xFFF5F4EF),
    surfaceContainerHigh = Color(0xFFECECE5),
    onSurfaceVariant = Color(0xFF626961),
    outline = Color(0xFF75776D),
    outlineVariant = Color(0xFFDEDFD7),
)

private val DarkPaper = darkColorScheme(
    primary = Color(0xFFABCDB4),
    onPrimary = Color(0xFF173827),
    primaryContainer = Color(0xFF304236),
    onPrimaryContainer = Color(0xFFD8F0DE),
    background = Color(0xFF191A1B),
    onBackground = Color(0xFFF0EEE7),
    surface = Color(0xFF191A1B),
    onSurface = Color(0xFFF0EEE7),
    surfaceVariant = Color(0xFF232524),
    surfaceContainerLow = Color(0xFF202221),
    surfaceContainer = Color(0xFF232524),
    surfaceContainerHigh = Color(0xFF30332F),
    onSurfaceVariant = Color(0xFFBBBBB2),
    outline = Color(0xFF929689),
    outlineVariant = Color(0xFF434640),
)
