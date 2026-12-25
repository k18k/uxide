// For: dev.uxide.Photos dev.uxide.Camera dev.uxide.Files
// The native half of crates/uxide/src/device.rs.
package dev.uxide

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.provider.OpenableColumns
import java.io.File
import java.util.UUID
import kotlin.math.max

/** What the modules for photos, the camera and files share. */
internal object Picking {
    /** Runs off the main thread; copying a file can take a while. */
    fun work(call: Call, run: () -> Map<String, Any>) = Thread {
        try {
            call.reply(run())
        } catch (error: Throwable) {
            call.fail(error.message ?: error.toString())
        }
    }.start()

    fun fresh(context: Context, ending: String): File {
        val folder = File(context.cacheDir, "uxide").apply { mkdirs() }
        return File(folder, UUID.randomUUID().toString() + ending)
    }

    fun answer(file: File, name: String, mime: String): Map<String, Any> =
        mapOf("url" to "file://" + file.path, "name" to name, "mime" to mime, "size" to file.length())

    fun nameOf(context: Context, uri: Uri): String =
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        } ?: "file"

    /** Writes the photo as an upright JPEG that is not larger than needed. */
    fun photo(context: Context, uri: Uri, name: String): Map<String, Any> {
        val open = { context.contentResolver.openInputStream(uri)!! }
        val turn = open().use { ExifInterface(it) }
            .getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        open().use { BitmapFactory.decodeStream(it, null, bounds) }
        val longest = max(bounds.outWidth, bounds.outHeight)
        val options = BitmapFactory.Options()
        // Halves the size while reading, as long as enough is left.
        while (longest / (options.inSampleSize.coerceAtLeast(1) * 2) >= 2560) {
            options.inSampleSize = options.inSampleSize.coerceAtLeast(1) * 2
        }
        val read = open().use { BitmapFactory.decodeStream(it, null, options) } ?: error("the photo could not be read")
        val matrix = Matrix()
        val shrink = minOf(1f, 2560f / max(read.width, read.height))
        matrix.postScale(shrink, shrink)
        when (turn) {
            ExifInterface.ORIENTATION_ROTATE_90 -> matrix.postRotate(90f)
            ExifInterface.ORIENTATION_ROTATE_180 -> matrix.postRotate(180f)
            ExifInterface.ORIENTATION_ROTATE_270 -> matrix.postRotate(270f)
            ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> matrix.postScale(-1f, 1f)
        }
        val upright = Bitmap.createBitmap(read, 0, 0, read.width, read.height, matrix, true)
        val file = fresh(context, ".jpg")
        file.outputStream().use { upright.compress(Bitmap.CompressFormat.JPEG, 85, it) }
        return answer(file, name.substringBeforeLast('.') + ".jpg", "image/jpeg")
    }
}
