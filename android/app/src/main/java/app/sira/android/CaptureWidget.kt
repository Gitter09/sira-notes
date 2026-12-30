package app.sira.android

import android.app.Activity
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.widget.RemoteViews

// Android adds CLEAR_TASK to static shortcuts. Keep that flag off the reader's task.
class CaptureShortcutActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val action = intent.action
        if (action == ACTION_TEXT || action == ACTION_VOICE) {
            startActivity(Intent(this, MainActivity::class.java).setAction(action).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
        finish()
    }
}

class CaptureWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, appWidgetIds: IntArray) {
        val views = RemoteViews(context.packageName, R.layout.capture_widget).apply {
            setOnClickPendingIntent(R.id.capture_widget_text, captureIntent(context, ACTION_TEXT))
            setOnClickPendingIntent(R.id.capture_widget_voice, captureIntent(context, ACTION_VOICE))
        }
        manager.updateAppWidget(appWidgetIds, views)
    }

    private fun captureIntent(context: Context, action: String): PendingIntent =
        PendingIntent.getActivity(
            context,
            0,
            Intent(context, MainActivity::class.java).setAction(action),
            PendingIntent.FLAG_IMMUTABLE,
        )
}
