package app.sira.android

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Build
import android.os.Process
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.security.MessageDigest

private const val MAX_BYTES = 256L * 1024 * 1024
private const val PREVIEW_EDGE = 2048

fun importFile(context: Context, uri: Uri, staging: File, role: String): Part {
    require(uri.scheme == ContentResolver.SCHEME_CONTENT && !uri.authority.isNullOrEmpty()) {
        "Choose a file from the system picker or share it from another app."
    }
    val granted = context.checkUriPermission(uri, Process.myPid(), Process.myUid(), Intent.FLAG_GRANT_READ_URI_PERMISSION)
    if (granted != PackageManager.PERMISSION_GRANTED) {
        throw SecurityException("File access expired. Choose or share it again.")
    }
    // Never use our own provider privileges to open a URI supplied by another app.
    val provider = context.packageManager.resolveContentProvider(uri.authority!!.substringAfter('@'), 0)
    if (provider?.applicationInfo?.uid == Process.myUid()) {
        throw SecurityException("Cannot import files from this app's private storage.")
    }
    return stageImport(staging, role) {
        context.contentResolver.openInputStream(uri) ?: throw IOException("Cannot open the selected file.")
    }
}

internal fun stageImport(staging: File, role: String, open: () -> InputStream): Part {
    require(role == "photo" || role == "audio")
    val directory = staging.absoluteFile.toPath()
    if (!Files.isDirectory(directory, NOFOLLOW_LINKS)) throw IOException("Draft storage is unavailable.")
    val temporary = Files.createTempFile(directory, "import-", ".partial").toFile()
    try {
        val digest = MessageDigest.getInstance("SHA-256")
        val size = open().use { input ->
            temporary.outputStream().use { output ->
                val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
                var copied = 0L
                while (true) {
                    val count = input.read(buffer, 0, minOf(buffer.size.toLong(), MAX_BYTES - copied + 1).toInt())
                    if (count < 0) break
                    copied += count
                    checkSize(copied)
                    output.write(buffer, 0, count)
                    digest.update(buffer, 0, count)
                }
                output.fd.sync()
                copied
            }
        }
        checkSize(size)
        val installed = File(staging.absoluteFile, temporary.nameWithoutExtension)
        val part = Part(installed.path, role, mediaType(temporary, role), digest.hex(), size)
        Files.move(temporary.toPath(), installed.toPath(), ATOMIC_MOVE)
        return part
    } finally {
        Files.deleteIfExists(temporary.toPath())
    }
}

fun finalizePart(file: File, role: String): Part {
    val path = file.absoluteFile.toPath()
    if (!Files.isRegularFile(path, NOFOLLOW_LINKS)) throw IOException("Media must be a regular file.")
    val size = Files.size(path)
    checkSize(size)
    val type = mediaType(file, role)
    val digest = MessageDigest.getInstance("SHA-256")
    Files.newInputStream(path, NOFOLLOW_LINKS).use { input ->
        val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
        var read = 0L
        while (true) {
            val count = input.read(buffer)
            if (count < 0) break
            read += count
            if (read > size) throw IOException("Media changed while being read.")
            digest.update(buffer, 0, count)
        }
        if (read != size) throw IOException("Media changed while being read.")
    }
    return Part(path.toString(), role, type, digest.hex(), size)
}

private fun MessageDigest.hex() = digest().joinToString("") { "%02x".format(it) }

private fun checkSize(size: Long) {
    if (size == 0L) throw IOException("The selected file is empty.")
    if (size > MAX_BYTES) throw IOException("The selected file exceeds 256 MiB.")
}

private fun mediaType(file: File, role: String): String = when (role) {
    "photo" -> photoType(file)
    "audio" -> audioType(file)
    else -> throw IllegalArgumentException("Unsupported media role: $role")
}

private fun photoType(file: File): String {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(file.path, bounds)
    val mime = bounds.outMimeType?.takeIf { it.startsWith("image/") }
        ?: throw IOException("The selected file is not a readable photo.")
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) throw IOException("The selected photo has invalid dimensions.")

    // Some PNG decoders return pixels even if the required IEND chunk is missing.
    if (mime == "image/png") {
        RandomAccessFile(file, "r").use { input ->
            if (input.length() < 12) throw IOException("The selected PNG is incomplete.")
            input.seek(input.length() - 12)
            if (input.readInt() != 0 || input.readInt() != 0x49454e44 || input.readInt() != 0xae426082.toInt()) {
                throw IOException("The selected PNG is incomplete.")
            }
        }
    }
    val edge = maxOf(bounds.outWidth, bounds.outHeight)
    if (Build.VERSION.SDK_INT >= 28) {
        ImageDecoder.decodeBitmap(ImageDecoder.createSource(file)) { decoder, _, _ ->
            if (edge > PREVIEW_EDGE) decoder.setTargetSampleSize((edge - 1) / PREVIEW_EDGE + 1)
        }.recycle()
    } else {
        val preview = BitmapFactory.Options().apply {
            val sample = (edge - 1) / PREVIEW_EDGE + 1
            inSampleSize = if (sample == 1) 1 else Integer.highestOneBit(sample - 1) shl 1
        }
        BitmapFactory.decodeFile(file.path, preview)?.recycle()
            ?: throw IOException("The selected photo is incomplete or unreadable.")
    }
    return mime
}

private fun audioType(file: File): String {
    try {
        val metadata = MediaMetadataRetriever()
        val mime = try {
            metadata.setDataSource(file.path)
            if (metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO) != "yes" ||
                metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_VIDEO) == "yes" ||
                (metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0) <= 0
            ) throw IOException("The selected file is not a readable audio recording.")
            when (val type = metadata.extractMetadata(MediaMetadataRetriever.METADATA_KEY_MIMETYPE)) {
                "video/mp4", "application/mp4" -> "audio/mp4"
                "video/webm" -> "audio/webm"
                "audio/x-wav" -> "audio/wav"
                else -> type?.takeIf { it.startsWith("audio/") }
                    ?: throw IOException("The selected audio format is unsupported.")
            }
        } finally {
            metadata.release()
        }
        val extractor = MediaExtractor()
        try {
            extractor.setDataSource(file.path)
            val track = (0 until extractor.trackCount).firstOrNull {
                extractor.getTrackFormat(it).getString(MediaFormat.KEY_MIME)?.startsWith("audio/") == true
            } ?: throw IOException("The selected file has no audio track.")
            extractor.selectTrack(track)
            val format = extractor.getTrackFormat(track)
            val bufferSize = if (format.containsKey(MediaFormat.KEY_MAX_INPUT_SIZE)) {
                format.getInteger(MediaFormat.KEY_MAX_INPUT_SIZE).coerceIn(16 * 1024, 1024 * 1024)
            } else {
                64 * 1024
            }
            if (extractor.readSampleData(ByteBuffer.allocate(bufferSize), 0) <= 0) {
                throw IOException("The selected recording has no readable audio samples.")
            }
        } finally {
            extractor.release()
        }
        return mime
    } catch (e: RuntimeException) {
        throw IOException("The selected audio is incomplete or unreadable.", e)
    }
}
