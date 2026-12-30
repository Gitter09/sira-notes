package app.sira.android

import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.TextObfuscationMode
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedSecureTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.google.zxing.client.android.Intents
import com.journeyapps.barcodescanner.CaptureActivity
import com.journeyapps.barcodescanner.DecoratedBarcodeView
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class PairingScannerActivity : CaptureActivity() {
    override fun onCreate(savedInstanceState: android.os.Bundle?) {
        super.onCreate(savedInstanceState)
        val scanner = findViewById<DecoratedBarcodeView>(com.google.zxing.client.android.R.id.zxing_barcode_scanner)
        scanner.barcodeView.marginFraction = 0.08
        scanner.cameraSettings.isContinuousFocusEnabled = true
        scanner.viewFinder.setLaserVisibility(false)
        val stroke = (3 * resources.displayMetrics.density).toInt()
        val outline = object : android.graphics.drawable.GradientDrawable() {
            override fun draw(canvas: android.graphics.Canvas) {
                val frame = scanner.barcodeView.framingRect ?: return
                if (bounds != frame) bounds = frame
                super.draw(canvas)
            }
        }
        outline.setStroke(stroke, android.graphics.Color.WHITE)
        scanner.viewFinder.foreground = outline
        val status = findViewById<android.widget.TextView>(com.google.zxing.client.android.R.id.zxing_status_view)
        status.accessibilityLiveRegion = android.view.View.ACCESSIBILITY_LIVE_REGION_POLITE
        status.setBackgroundColor(0xDD101412.toInt())
        status.setTextColor(android.graphics.Color.WHITE)
        status.gravity = android.view.Gravity.CENTER
        status.setPadding(stroke * 4, stroke * 3, stroke * 4, stroke * 6)
        val frames = PairingFrames()
        scanner.decodeContinuous { result ->
            val previous = frames.received
            val code = frames.accept(result.text)
            if (code == null) {
                if (frames.received == previous) return@decodeContinuous
                outline.setStroke(stroke, 0xFF94E4B7.toInt())
                scanner.setStatusText("Hold still · ${frames.received} of ${frames.total} codes scanned")
            } else {
                scanner.barcodeView.stopDecoding()
                setResult(RESULT_OK, android.content.Intent().putExtra(Intents.Scan.RESULT, code))
                finish()
            }
        }
    }
}

private const val LOCAL_NETWORK = "android.permission.ACCESS_LOCAL_NETWORK"
private const val OFFLINE = "Could not sync. Your captures stay on this phone. Check that your Mac is online and try again."
private const val NETWORK_DENIED = "Local network access is needed to reach your Mac. You can enable it in Android settings."
private const val LIBRARY_ACCESS = "On your Mac, open Inbox → Devices and choose Allow Library Access for this phone after verifying it."

internal fun SyncOutcome.message(): String {
    val parts = mutableListOf<String>()
    if (delivered > 0) parts += "Delivered to Mac: $delivered"
    when (delivery) {
        Delivery.COMPLETE -> if (delivered == 0) parts += "No pending captures"
        Delivery.ATTENTION -> parts += "Needs attention — check Inbox"
        Delivery.RETRY -> parts += "Pending — check the Mac receiver and your local network"
        Delivery.IDENTITY -> parts += "Check the Mac identity and pair again"
        Delivery.CHANGED -> parts += "Pairing changed"
        Delivery.UNPAIRED -> parts += "Unpaired"
    }
    when (refresh) {
        Refresh.UPDATED -> parts += "Library mirror refreshed"
        Refresh.CLEANUP_PENDING -> parts += "Library refreshed. Old downloads still need cleanup."
        Refresh.PUBLICATION_UNCONFIRMED -> parts += "New library opened, but storage could not confirm the change. Sync again."
        Refresh.REBUILD_REQUIRED -> parts += "Offline library needs a fresh copy. $LIBRARY_ACCESS Then tap Sync now."
        Refresh.DENIED -> parts += "Library access not granted. $LIBRARY_ACCESS Then tap Sync now."
        Refresh.UNREACHABLE -> parts += "Could not reach the Mac. Keep Devices open with receiving on and check the Mac address."
        Refresh.FAILED -> parts += "Library mirror refresh failed"
        Refresh.SKIPPED -> Unit
    }
    return parts.joinToString(" · ")
}

@Composable
internal fun SyncPanel(onDismiss: () -> Unit) {
    val context = LocalContext.current.applicationContext
    val scope = rememberCoroutineScope()
    var peer by remember { mutableStateOf<Peer?>(null) }
    val enrollment = remember { TextFieldState() }
    var phoneId by remember { mutableStateOf("") }
    var fingerprint by remember(peer?.alias) { mutableStateOf("") }
    var endpoint by remember { mutableStateOf("") }
    var message by remember { mutableStateOf("Checking pairing…") }
    var busy by remember { mutableStateOf(false) }
    var loaded by remember { mutableStateOf(false) }
    var afterPermission by remember { mutableStateOf<(() -> Unit)?>(null) }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        val action = afterPermission
        afterPermission = null
        if (granted) action?.invoke() else message = NETWORK_DENIED
    }

    fun runAction(progress: String, failure: String, action: suspend () -> String) {
        busy = true
        message = progress
        scope.launch {
            try {
                message = action()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                message = failure
            } finally {
                busy = false
            }
        }
    }

    fun withLocalNetwork(action: () -> Unit) {
        if (Build.VERSION.SDK_INT < 37 ||
            context.checkSelfPermission(LOCAL_NETWORK) == PackageManager.PERMISSION_GRANTED
        ) {
            action()
        } else {
            afterPermission = action
            try {
                permission.launch(LOCAL_NETWORK)
            } catch (_: IllegalStateException) {
                afterPermission = null
                message = NETWORK_DENIED
            } catch (_: SecurityException) {
                afterPermission = null
                message = NETWORK_DENIED
            }
        }
    }

    LaunchedEffect(context) {
        try {
            phoneId = withContext(Dispatchers.IO) { installationId(context) }
            peer = withContext(Dispatchers.IO) { PairDevice.load(context) }
            endpoint = peer?.endpoint.orEmpty()
            message = ""
            loaded = true
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            message = "Could not read pairing. Close Sync and try again."
        }
    }

    LaunchedEffect(peer) {
        val current = peer ?: return@LaunchedEffect
        fingerprint = withContext(Dispatchers.IO) {
            try {
                val certificate = transferKeyStore().getCertificate(current.alias)
                java.security.MessageDigest.getInstance("SHA-256").digest(certificate.encoded)
                    .joinToString("") { "%02x".format(it) }
            } catch (_: Exception) {
                "Fingerprint unavailable. Do not grant library access."
            }
        }
    }

    val address = remember(enrollment.text) { enrollmentAddress(enrollment.text.toString().trim()) }
    val scanner = rememberLauncherForActivityResult(ScanContract()) { result ->
        val text = result.contents?.trim()
        when {
            text == null -> message = "Scan cancelled. You can also paste the enrollment."
            enrollmentAddress(text) == null -> {
                enrollment.clearText()
                message = "Scan a new code from Devices on an updated Sira Mac."
            }
            else -> {
                enrollment.setTextAndPlaceCursorAtEnd(text)
                message = ""
            }
        }
    }

    val working = busy || afterPermission != null
    val paired = peer
    AlertDialog(
        onDismissRequest = { if (!working) onDismiss() },
        shape = MaterialTheme.shapes.small,
        title = { Text(if (loaded && paired?.certificate == null) "Pair a Mac" else "Devices") },
        text = {
            Column(
                modifier = Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                if (loaded && paired?.certificate == null) {
                    Text("Connect to your library", style = MaterialTheme.typography.titleLarge)
                    if (paired != null) {
                        Text("Scan a new code from the same Mac to resume sync. Your pairing and offline library will stay on this phone.")
                    }
                    Text("On your Mac, open Inbox → Devices → Start Receiving to show the pairing code.")
                    Surface(color = MaterialTheme.colorScheme.surface, shape = MaterialTheme.shapes.small) {
                        Column(Modifier.fillMaxWidth().padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text("1. Scan the code")
                            Text("2. Confirm the Mac and match your phone ID")
                            Text("3. Choose what to share on your Mac")
                        }
                    }
                    Button(enabled = !working, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp), onClick = {
                        enrollment.clearText()
                        scanner.launch(ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE)
                            .setCaptureActivity(PairingScannerActivity::class.java)
                            .addExtra("TRY_HARDER", true)
                            .setOrientationLocked(false)
                            .setPrompt("Fill the frame with the code, keeping the white border visible")
                            .setBeepEnabled(false).setBarcodeImageEnabled(false))
                    }) { Text("Scan pairing code") }
                    OutlinedSecureTextField(
                        state = enrollment,
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("Or paste Mac enrollment") },
                        enabled = !working,
                        textObfuscationMode = TextObfuscationMode.Hidden,
                    )
                    if (address != null) {
                        Text("Mac: $address")
                        Text("Phone ID: $phoneId", style = MaterialTheme.typography.bodyMedium)
                        if (paired == null) {
                            Text("Pairing sends all pending captures to this Mac. Match the phone ID and choose Allow Uploads on the Mac. Library access is separate.")
                        }
                    }
                    Button(
                        onClick = {
                            withLocalNetwork {
                                val code = enrollment.text.toString().trim()
                                enrollment.clearText()
                                val failure = if (paired == null) "Could not pair or start sending. Check the Mac and try again."
                                    else "Could not update trust. Use a new code from the originally paired Mac library."
                                runAction("Checking Mac…", failure) {
                                    val saved = withContext(Dispatchers.IO) {
                                        if (paired == null) PairDevice.pair(context, code, phoneId)
                                        else PairDevice.upgrade(context, paired, code)
                                    }
                                    peer = saved
                                    endpoint = saved.endpoint
                                    TransferWorker.schedule(context)
                                    "Paired. Pending captures are queued for this Mac."
                                }
                            }
                        },
                        enabled = !working && address != null,
                    ) { Text(if (paired == null) "Pair and send pending captures" else "Verify Mac and resume sync") }
                }
                if (paired != null) {
                    Text("Paired Mac: ${paired.endpoint}", style = MaterialTheme.typography.titleMedium)
                    Text("Phone ID: $phoneId", style = MaterialTheme.typography.bodyMedium)
                    Text("Phone fingerprint: $fingerprint")
                    Text("$LIBRARY_ACCESS This grants read access only for the current receiver run, separately from uploads. Offline copies already on this phone remain when the grant ends.")
                    Button(
                        onClick = {
                            withLocalNetwork {
                                runAction("Syncing…", OFFLINE) {
                                    TransferWorker.syncNow(context).message()
                                }
                            }
                        },
                        enabled = !working && paired.certificate != null,
                    ) { Text("Sync now") }
                    OutlinedTextField(
                        value = endpoint,
                        onValueChange = { endpoint = it },
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("Mac address") },
                        enabled = !working,
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    )
                    TextButton(
                        onClick = {
                            val address = endpoint.trim()
                            runAction("Updating…", "Could not update the Mac address. Check it and try again.") {
                                peer = withContext(Dispatchers.IO) {
                                    PairDevice.changeEndpoint(context, address)
                                    PairDevice.load(context)
                                }
                                endpoint = peer?.endpoint.orEmpty()
                                "Mac address updated."
                            }
                        },
                        enabled = !working && endpoint.isNotBlank() && endpoint.trim() != paired.endpoint,
                    ) { Text("Update address") }
                    TextButton(
                        onClick = {
                            runAction("Forgetting Mac…", "Could not forget this Mac. Try again.") {
                                withContext(Dispatchers.IO) { PairDevice.forget(context) }
                                peer = null
                                endpoint = ""
                                "Mac forgotten. Captures remain on this phone."
                            }
                        },
                        enabled = !working,
                    ) { Text("Forget Mac") }
                }
                if (message.isNotBlank()) {
                    Text(message, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss, enabled = !working) {
                Text(if (loaded && paired == null) "Not now" else "Close")
            }
        },
    )
}
