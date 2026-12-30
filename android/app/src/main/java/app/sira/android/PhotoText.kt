package app.sira.android

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import androidx.exifinterface.media.ExifInterface
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import java.io.IOException
import java.util.concurrent.Executor
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext

suspend fun recognizePhoto(path: String): String = withContext(Dispatchers.IO) {
    val image = readImage(path)
    suspendCancellableCoroutine { continuation ->
        if (!continuation.isActive) return@suspendCancellableCoroutine
        val recognizer = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)
        val task = try {
            recognizer.process(image)
        } catch (error: Exception) {
            recognizer.close()
            continuation.resumeWithException(error)
            return@suspendCancellableCoroutine
        }
        // Even if the caller cancels, keep the recognizer open until this task finishes.
        task.addOnCompleteListener(Executor { it.run() }) { result ->
            try {
                when {
                    result.isCanceled -> continuation.cancel()
                    result.isSuccessful -> continuation.resume(result.result.text)
                    else -> continuation.resumeWithException(
                        result.exception ?: IOException("Could not recognize text in the photo.")
                    )
                }
            } finally {
                recognizer.close()
            }
        }
    }
}

internal fun bitmapSampleSize(longestEdge: Int, maxEdge: Int): Int {
    var sample = 1
    while (longestEdge / sample > maxEdge) sample *= 2
    return sample
}

internal fun decodeSampledBitmap(path: String, maxEdge: Int): Bitmap? {
    val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(path, options)
    if (options.outWidth <= 0 || options.outHeight <= 0) return null
    options.inSampleSize = bitmapSampleSize(maxOf(options.outWidth, options.outHeight), maxEdge)
    options.inJustDecodeBounds = false
    return BitmapFactory.decodeFile(path, options)
}

private fun readImage(path: String): InputImage {
    val bitmap = decodeSampledBitmap(path, 4096)
        ?: throw IOException("Could not open the saved photo.")
    val orientation = try {
        ExifInterface(path).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
    } catch (_: IOException) {
        // BitmapFactory also supports formats with no readable EXIF metadata.
        ExifInterface.ORIENTATION_NORMAL
    }
    val rotation = when (orientation) {
        ExifInterface.ORIENTATION_ROTATE_90, ExifInterface.ORIENTATION_TRANSVERSE -> 90
        ExifInterface.ORIENTATION_ROTATE_180, ExifInterface.ORIENTATION_FLIP_VERTICAL -> 180
        ExifInterface.ORIENTATION_ROTATE_270, ExifInterface.ORIENTATION_TRANSPOSE -> 270
        else -> 0
    }
    val corrected = when (orientation) {
        ExifInterface.ORIENTATION_FLIP_HORIZONTAL, ExifInterface.ORIENTATION_FLIP_VERTICAL,
        ExifInterface.ORIENTATION_TRANSPOSE, ExifInterface.ORIENTATION_TRANSVERSE -> Bitmap.createBitmap(
            bitmap, 0, 0, bitmap.width, bitmap.height, Matrix().apply { setScale(-1f, 1f) }, false
        )
        else -> bitmap
    }
    return InputImage.fromBitmap(corrected, rotation)
}
