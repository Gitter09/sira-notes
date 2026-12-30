package app.sira.android

import android.content.Context
import android.media.MediaRecorder
import android.os.Build
import java.io.Closeable
import java.io.File

class VoiceRecorder(private val context: Context) : Closeable {
    private data class Recording(val recorder: MediaRecorder, val file: File)

    private var active: Recording? = null

    @Suppress("DEPRECATION")
    @Synchronized
    fun start(staging: File) {
        check(active == null) { "A voice note is already recording." }
        val file = File.createTempFile("voice-", ".m4a", staging)
        var started = false
        try {
            val recorder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                MediaRecorder(context)
            } else {
                MediaRecorder()
            }
            try {
                recorder.setOnErrorListener { source, _, _ ->
                    synchronized(this) {
                        if (active?.recorder === source) close()
                    }
                }
                recorder.setAudioSource(MediaRecorder.AudioSource.MIC)
                recorder.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
                recorder.setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
                recorder.setOutputFile(file.absolutePath)
                recorder.prepare()
                recorder.start()
                active = Recording(recorder, file)
                started = true
            } finally {
                if (!started) recorder.release()
            }
        } finally {
            if (!started) file.delete()
        }
    }

    @Synchronized
    fun stop(): Part {
        val (recorder, file) = checkNotNull(active) { "The voice recording was interrupted." }
        active = null
        var finalized = false
        try {
            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    check(recorder.activeRecordingConfiguration?.isClientSilenced != true) {
                        "The microphone was unavailable during recording."
                    }
                }
                recorder.stop()
            } finally {
                recorder.release()
            }
            return finalizePart(file, "audio").also { finalized = true }
        } finally {
            if (!finalized) file.delete()
        }
    }

    @Synchronized
    override fun close() {
        val (recorder, file) = active ?: return
        active = null
        try {
            recorder.release()
        } finally {
            file.delete()
        }
    }
}
