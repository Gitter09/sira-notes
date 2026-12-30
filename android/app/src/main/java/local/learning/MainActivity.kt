package local.learning

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color

class MainActivity : ComponentActivity() {
    private val vm: CaptureViewModel by viewModels()
    private var shareVersion by mutableIntStateOf(0)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (savedInstanceState == null) {
            acceptShare(intent)
        } else {
            shareVersion = savedInstanceState.getInt(SHARE_VERSION)
        }
        setContent {
            MaterialTheme(colorScheme = if (isSystemInDarkTheme()) DarkPaper else LightPaper) {
                Surface(modifier = Modifier.fillMaxSize()) {
                    Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                        SiraApp(vm, shareVersion)
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        // Consume the event without replacing the task's original launch intent.
        acceptShare(intent)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putInt(SHARE_VERSION, shareVersion)
    }

    override fun onStop() {
        if (vm.recording) vm.stopRecording()
        super.onStop()
    }

    private fun acceptShare(intent: Intent) {
        if (intent.action != Intent.ACTION_SEND) return
        vm.share(intent)
        shareVersion++
    }
}

private const val SHARE_VERSION = "shareVersion"

private val LightPaper = lightColorScheme(
    primary = Color(0xFF315B43),
    primaryContainer = Color(0xFFCDE7D2),
    onPrimaryContainer = Color(0xFF173827),
    background = Color(0xFFFAF7EF),
    onBackground = Color(0xFF222720),
    surface = Color(0xFFFAF7EF),
    onSurface = Color(0xFF222720),
    surfaceVariant = Color(0xFFE8E6DB),
    onSurfaceVariant = Color(0xFF494C43),
    outline = Color(0xFF75776D),
    outlineVariant = Color(0xFFCBCBC0),
)

private val DarkPaper = darkColorScheme(
    primary = Color(0xFFA8D2B2),
    onPrimary = Color(0xFF173827),
    primaryContainer = Color(0xFF315B43),
    onPrimaryContainer = Color(0xFFD8F0DE),
    background = Color(0xFF1A1E18),
    onBackground = Color(0xFFE7E8DC),
    surface = Color(0xFF1A1E18),
    onSurface = Color(0xFFE7E8DC),
    surfaceVariant = Color(0xFF383B33),
    onSurfaceVariant = Color(0xFFC7CABD),
    outline = Color(0xFF929689),
    outlineVariant = Color(0xFF45493F),
)
