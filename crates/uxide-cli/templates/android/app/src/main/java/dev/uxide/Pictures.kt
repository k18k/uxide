package dev.uxide

import android.animation.ObjectAnimator
import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.graphics.drawable.AnimatedImageDrawable
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.Drawable
import android.net.http.HttpResponseCache
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.LruCache
import android.widget.ImageView
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.nio.ByteBuffer
import java.util.concurrent.Executors
import kotlin.math.ceil

/** Uxide's `Image`. */
internal class PictureView(context: Context) : ImageView(context) {
    var loadId = 0L
    var errorId = 0L
    var headers = emptyList<Pair<String, String>>()

    /** Whether a loaded picture fades in. */
    var fades = false

    /** The address it shows or waits for. Another thread asks whether it still matters. */
    @Volatile
    private var wanted = ""

    init {
        // With one side given, the other follows the shape of the picture.
        adjustViewBounds = true
        scaleType = ScaleType.CENTER_CROP
        clipToOutline = true
    }

    fun show(source: String) {
        wanted = source
        if (!source.contains("://")) {
            // A name: a drawable bundled with the app.
            val id = if (source.isEmpty()) 0 else resources.getIdentifier(source, "drawable", context.packageName)
            if (id != 0) setImageResource(id) else setImageDrawable(null)
            return
        }
        val note = Bridge.note(this)
        val screen = resources.displayMetrics
        fun pick(given: Int?, now: Int, screen: Int) = given?.takeIf { it > 0 } ?: now.takeIf { it > 0 } ?: screen
        val wide = pick(note.width, width, screen.widthPixels)
        val high = pick(note.height, height, screen.heightPixels)
        val key = "${wide}x$high $source"
        val ready = Pictures.ready[key]
        setImageBitmap(ready)
        if (ready != null) {
            // As if it was loaded: later, and not while the element is built.
            post { if (wanted == source && loadId != 0L) Bridge.nativeEvent(loadId, null, 0.0) }
            return
        }
        Pictures.load(context.applicationContext, source, headers, wide, high, { wanted == source }) { picture ->
            // One that moves belongs to a single view. It is loaded again from the disk.
            if (picture is BitmapDrawable) Pictures.ready.put(key, picture.bitmap)
            // Another picture may be wanted by now.
            if (wanted == source) loaded(picture)
        }
    }

    private fun loaded(picture: Drawable?) {
        setImageDrawable(picture)
        // Not for people who turned animations off.
        if (Build.VERSION.SDK_INT >= 28 && picture is AnimatedImageDrawable && ValueAnimator.areAnimatorsEnabled()) picture.start()
        if (fades && picture != null) {
            val note = Bridge.note(this)
            // Only the picture: the placeholder stays behind it.
            ObjectAnimator.ofInt(this, "imageAlpha", 0, 255).setDuration(if (note.animate > 0) note.animate else 250).start()
        }
        val id = if (picture != null) loadId else errorId
        if (id != 0L) Bridge.nativeEvent(id, null, 0.0)
    }
}

/** Loads pictures, and keeps them on the device as their servers allow. */
internal object Pictures {
    private const val ON_DISK = 256L shl 20
    private val main = Handler(Looper.getMainLooper())
    private val workers = Executors.newFixedThreadPool(6)

    /** Pictures that are ready to be shown, by size and address. */
    val ready = object : LruCache<String, Bitmap>((Runtime.getRuntime().maxMemory() / 6).toInt()) {
        override fun sizeOf(key: String, picture: Bitmap) = picture.allocationByteCount
    }

    fun load(
        context: Context,
        source: String,
        headers: List<Pair<String, String>>,
        wide: Int,
        high: Int,
        isWanted: () -> Boolean,
        done: (Drawable?) -> Unit,
    ) {
        workers.execute {
            // Its row may have scrolled away while this waited.
            if (!isWanted()) return@execute
            val picture = try {
                keep(context)
                decode(context, read(source, headers), wide, high)
            } catch (_: Exception) {
                null
            } catch (_: OutOfMemoryError) {
                null
            }
            main.post { done(picture) }
        }
    }

    /** Android's own cache for HTTP. Only pictures use it: other requests turn it off. */
    @Synchronized
    private fun keep(context: Context) {
        if (HttpResponseCache.getInstalled() == null) {
            try {
                HttpResponseCache.install(File(context.cacheDir, "uxide-pictures"), ON_DISK)
            } catch (_: IOException) {
                // No space: pictures are loaded every time.
            }
        }
    }

    /** For signing out: the next user may not see them. */
    fun forget() {
        ready.evictAll()
        workers.execute {
            synchronized(this) {
                try {
                    HttpResponseCache.getInstalled()?.delete()
                } catch (_: IOException) {
                    // What is left goes when the system needs the space.
                }
            }
        }
    }

    private fun read(source: String, headers: List<Pair<String, String>>): ByteArray = try {
        fetch(source, headers)
    } catch (problem: FileNotFoundException) {
        // The server has answered that there is none.
        throw problem
    } catch (_: IOException) {
        // Without a connection the one from the last time will do.
        fetch(source, headers + ("Cache-Control" to "only-if-cached, max-stale=${Int.MAX_VALUE}"))
    }

    private fun fetch(source: String, headers: List<Pair<String, String>>): ByteArray {
        // Files the user picked have an address too: file://...
        Bridge.openAsset(source)?.use { return it.readBytes() }
        val connection = URL(source).openConnection()
        for ((name, value) in headers) connection.setRequestProperty(name, value)
        if (connection is HttpURLConnection && connection.responseCode >= 400) throw FileNotFoundException(source)
        return connection.getInputStream().use { it.readBytes() }
    }

    /** Decodes a picture no larger than needed to cover the target. */
    private fun decode(context: Context, data: ByteArray, wide: Int, high: Int): Drawable? {
        if (Build.VERSION.SDK_INT >= 28) {
            // An `AnimatedImageDrawable` for a GIF or WebP that moves.
            return ImageDecoder.decodeDrawable(ImageDecoder.createSource(ByteBuffer.wrap(data))) { decoder, info, _ ->
                val part = maxOf(wide.toDouble() / info.size.width, high.toDouble() / info.size.height)
                if (part < 1) {
                    decoder.setTargetSize(ceil(info.size.width * part).toInt(), ceil(info.size.height * part).toInt())
                }
            }
        }
        val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(data, 0, data.size, options)
        options.inJustDecodeBounds = false
        options.inSampleSize = 1
        while (options.outWidth / (options.inSampleSize * 2) >= wide && options.outHeight / (options.inSampleSize * 2) >= high) {
            options.inSampleSize *= 2
        }
        return BitmapFactory.decodeByteArray(data, 0, data.size, options)?.let { BitmapDrawable(context.resources, it) }
    }
}
