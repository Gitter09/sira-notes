package app.sira.android

import android.content.Context
import androidx.core.content.edit
import org.json.JSONArray

/** Navigation only. Titles always come from the currently visible Rust projection. */
internal class ReadingHistory(context: Context, peer: Peer) {
    private val prefs = context.getSharedPreferences("reading", Context.MODE_PRIVATE)
    private val prefix = peer.alias + ":"
    private fun ids(key: String) = prefs.getString(prefix + key, null)?.takeIf { it.isNotEmpty() }?.split(',').orEmpty()
    val recent get() = ids("recent")
    val pins get() = ids("pins")
    var refresh: Refresh
        get() = Refresh.valueOf(prefs.getString(prefix + "refresh", null) ?: Refresh.SKIPPED.name)
        set(value) { prefs.edit { putString(prefix + "refresh", value.name) } }

    fun toggle(id: String) {
        val old = pins
        val updated = if (id in old) old - id else listOf(id) + old
        if (updated.size <= 48) prefs.edit { putString(prefix + "pins", updated.joinToString(",")) }
    }

    fun remember(id: String, revision: String, offset: Int, anchor: String, scroll: Int) {
        val ordered = listOf(id) + (recent - id)
        prefs.edit {
            if (ordered.size > 16) remove(prefix + ordered.last())
            putString(prefix + "recent", ordered.take(16).joinToString(","))
            putString(prefix + id, JSONArray().put(revision).put(offset).put(anchor).put(scroll).toString())
        }
    }

    private fun saved(id: String) = prefs.getString(prefix + id, null)?.let { JSONArray(it) }
    fun resume(id: String) = saved(id)?.let { it.getString(0) to it.getInt(1) }
    fun position(id: String, revision: String, offset: Int) = saved(id)?.takeIf {
        it.getString(0) == revision && it.getInt(1) == offset
    }?.let { it.getString(2) to it.getInt(3) }
}
