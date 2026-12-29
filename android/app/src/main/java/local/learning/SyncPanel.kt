package local.learning

import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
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
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val LOCAL_NETWORK = "android.permission.ACCESS_LOCAL_NETWORK"
private const val OFFLINE = "Could not sync. Your captures stay on this phone. Check that your Mac is online and try again."
private const val NETWORK_DENIED = "Local network access is needed to reach your Mac. You can enable it in Android settings."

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
        Refresh.REBUILD_REQUIRED -> parts += "Offline library needs a fresh copy. Allow library access on the Mac and sync again."
        Refresh.DENIED -> parts += "Library access not granted"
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
    var enrollment by remember { mutableStateOf("") }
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

    val working = busy || afterPermission != null
    val paired = peer
    AlertDialog(
        onDismissRequest = { if (!working) onDismiss() },
        title = { Text("Sync") },
        text = {
            Column(
                modifier = Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                if (loaded && paired == null) {
                    Text("Paste the enrollment from your Mac. After you tap Pair, confirm the request in the Mac terminal.")
                    Text("Pairing and sending shares all pending captures with the selected Mac, including personal captures already saved on this phone.")
                    OutlinedTextField(
                        value = enrollment,
                        onValueChange = { enrollment = it },
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("Mac enrollment") },
                        enabled = !working,
                        singleLine = true,
                        visualTransformation = PasswordVisualTransformation(),
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                    )
                    Button(
                        onClick = {
                            withLocalNetwork {
                                val code = enrollment.trim()
                                enrollment = ""
                                runAction("Pairing…", "Could not pair or start sending. Check the Mac and try again.") {
                                    val saved = withContext(Dispatchers.IO) {
                                        PairDevice.pair(context, code, installationId(context))
                                    }
                                    peer = saved
                                    endpoint = saved.endpoint
                                    TransferWorker.schedule(context)
                                    "Paired. Pending captures are queued for this Mac."
                                }
                            }
                        },
                        enabled = !working && enrollment.isNotBlank(),
                    ) { Text("Pair and send pending captures") }
                } else if (paired != null) {
                    Text("Paired Mac: ${paired.endpoint}")
                    Button(
                        onClick = {
                            withLocalNetwork {
                                runAction("Syncing…", OFFLINE) {
                                    TransferWorker.syncNow(context).message()
                                }
                            }
                        },
                        enabled = !working,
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
            TextButton(onClick = onDismiss, enabled = !working) { Text("Close") }
        },
    )
}
