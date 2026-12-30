package app.sira.android

import android.Manifest
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.core.content.edit
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner

private const val DELIVERY_OPT_IN = "enabled"

private fun Context.deliveryPreferences() =
    getSharedPreferences("delivery_notifications", Context.MODE_PRIVATE)

private fun Context.hasNotificationPermission() =
    Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
        checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

private enum class NotificationBlock { App, Channel }

private fun notificationBlock(context: Context): NotificationBlock? {
    val manager = context.getSystemService(NotificationManager::class.java) ?: return NotificationBlock.App
    if (!context.hasNotificationPermission() || !manager.areNotificationsEnabled()) {
        return NotificationBlock.App
    }
    val channel = manager.getNotificationChannel(DELIVERY_CHANNEL) ?: return null
    return if (channel.importance == NotificationManager.IMPORTANCE_NONE) NotificationBlock.Channel else null
}

internal fun deliveryEnabled(context: Context): Boolean =
    context.deliveryPreferences().getBoolean(DELIVERY_OPT_IN, false) && notificationBlock(context) == null

@Composable
internal fun DeliverySettings() {
    val context = LocalContext.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val preferences = remember(context) { context.deliveryPreferences() }
    var optedIn by remember(preferences) { mutableStateOf(preferences.getBoolean(DELIVERY_OPT_IN, false)) }
    var block by remember(context) { mutableStateOf(notificationBlock(context)) }
    val requestPermission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        block = notificationBlock(context)
    }

    DisposableEffect(context, lifecycle) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) block = notificationBlock(context)
        }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }

    Column {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 48.dp)
                .toggleable(value = optedIn, role = Role.Switch) { enabled ->
                    preferences.edit { putBoolean(DELIVERY_OPT_IN, enabled) }
                    optedIn = enabled
                    block = notificationBlock(context)
                    if (enabled && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                        !context.hasNotificationPermission()
                    ) {
                        requestPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
                    }
                },
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("Delivery notifications", modifier = Modifier.weight(1f))
            Switch(checked = optedIn, onCheckedChange = null)
        }
        Text("Get updates about capture delivery. Notifications don’t include capture contents.",
            style = MaterialTheme.typography.bodyMedium)
        val blockedBy = block
        if (optedIn && blockedBy != null) {
            Text("Android is blocking delivery notifications.", style = MaterialTheme.typography.bodyMedium)
            TextButton(
                modifier = Modifier.heightIn(min = 48.dp),
                onClick = {
                    val intent = if (blockedBy == NotificationBlock.Channel) {
                        Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS)
                            .putExtra(Settings.EXTRA_CHANNEL_ID, DELIVERY_CHANNEL)
                    } else {
                        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                    }
                    context.startActivity(intent.putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName))
                },
            ) {
                Text("Open notification settings")
            }
        }
    }
}
