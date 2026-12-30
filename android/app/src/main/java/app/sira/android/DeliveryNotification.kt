package app.sira.android

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.util.Log

internal const val DELIVERY_CHANNEL = "capture_delivery"
internal const val ACTION_DELIVERY = "app.sira.android.action.DELIVERY"

internal fun deliveryIntent(context: Context, captureId: String): PendingIntent =
    PendingIntent.getActivity(
        context, 0,
        Intent(context, MainActivity::class.java).apply {
            action = ACTION_DELIVERY
            data = Uri.Builder().scheme("sira").authority("delivery").appendPath(captureId).build()
        },
        PendingIntent.FLAG_IMMUTABLE,
    )

internal fun notifyDelivery(context: Context, captureId: String) {
    // Notification service failures must never turn an accepted receipt into a retry.
    try {
        if (!deliveryEnabled(context)) return
        if (Build.VERSION.SDK_INT >= 33 && context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
            != PackageManager.PERMISSION_GRANTED) return
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        if (manager.getNotificationChannel(DELIVERY_CHANNEL) == null) {
            manager.createNotificationChannel(NotificationChannel(
                DELIVERY_CHANNEL, "Capture delivery", NotificationManager.IMPORTANCE_LOW,
            ))
        }
        val notification = Notification.Builder(context, DELIVERY_CHANNEL)
            .setSmallIcon(R.drawable.ic_delivery)
            .setContentTitle("Capture delivered to Mac")
            .setContentText("View in Inbox")
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setContentIntent(deliveryIntent(context, captureId))
            .setOnlyAlertOnce(true)
            .setAutoCancel(true)
            .build()
        manager.notify(captureId, 1, notification)
    } catch (error: RuntimeException) {
        Log.w("Sira", "Delivery was recorded but Android could not show the notification", error)
    }
}
