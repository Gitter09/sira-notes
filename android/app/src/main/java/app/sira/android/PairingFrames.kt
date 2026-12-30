package app.sira.android

import java.security.MessageDigest
import java.util.Base64

/** Scanner-local only. The completed enrollment still goes through PairDevice validation. */
internal class PairingFrames {
    private var digest = ""
    private var parts = arrayOfNulls<String>(0)
    val total get() = parts.size
    val received get() = parts.count { it != null }

    fun accept(text: String): String? {
        if (!text.startsWith("sira1:")) return text
        val fields = text.split(':', limit = 5)
        if (fields.size != 5 || fields[1].length != 44 || fields[4].length !in 1..200) return null
        val count = fields[3].toIntOrNull()?.takeIf { it in 1..64 } ?: return null
        val index = fields[2].toIntOrNull()?.takeIf { it in 0 until count } ?: return null
        if (digest != fields[1] || total != count) {
            digest = fields[1]
            parts = arrayOfNulls(count)
        }
        parts[index] = fields[4]
        if (received != total) return null
        val encoded = parts.joinToString("")
        parts.fill(null)
        val bytes = try {
            Base64.getDecoder().decode(encoded)
        } catch (_: IllegalArgumentException) {
            return null
        }
        val actual = Base64.getEncoder().encodeToString(MessageDigest.getInstance("SHA-256").digest(bytes))
        return if (actual == digest) bytes.toString(Charsets.UTF_8) else null
    }
}
