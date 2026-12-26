// For: dev.uxide.LottieView
// The native half of ../mod.rs.
package dev.uxide

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.content.Context
import android.graphics.BitmapFactory
import android.graphics.Typeface
import android.widget.ImageView
import com.airbnb.lottie.FontAssetDelegate
import com.airbnb.lottie.LottieComposition
import com.airbnb.lottie.LottieCompositionFactory
import com.airbnb.lottie.LottieDrawable
import com.airbnb.lottie.LottieFeatureFlag
import org.json.JSONException
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.EOFException
import java.io.FileNotFoundException
import java.io.IOException
import java.net.HttpURLConnection
import java.net.MalformedURLException
import java.net.URL
import java.util.zip.ZipInputStream
import kotlin.concurrent.thread

/** The element `Lottie`. */
class LottieView(context: Context) : ImageView(context) {
    private class Wanted(data: JSONObject) {
        val source: String = data.getString("source")
        val playing = data.getBoolean("playing")
        val speed = data.getDouble("speed").toFloat()
        val progress = if (data.isNull("progress")) null else data.getDouble("progress").toFloat()
        val repeat = data.getBoolean("repeat")
        val cover = data.getBoolean("cover")
        val still = data.getDouble("still").toFloat()
        val moves = data.getBoolean("moves")
    }

    private var wanted: Wanted? = null
    private var player: LottieDrawable? = null
    private var hasEnded = false

    fun setData(json: String) {
        val before = wanted
        val next = Wanted(JSONObject(json))
        wanted = next
        if (before?.source != next.source) return open(next)
        if (player == null) return
        if (next.progress != null && next.progress != before.progress) jump(next.progress)
        if (next.playing && !before.playing && hasEnded) jump(0f)
        follow()
    }

    private fun open(opening: Wanted) {
        player?.cancelAnimation()
        player = null
        setImageDrawable(null)
        if (opening.source.isEmpty()) return
        thread {
            val animation = try {
                LottieFile.read(opening.source)
            } catch (_: FileNotFoundException) {
                "there is no such file in the app"
            } catch (_: MalformedURLException) {
                "this is not an address"
            } catch (error: Exception) {
                error.message ?: error.toString()
            } catch (_: OutOfMemoryError) {
                "it is too large"
            }
            post {
                // Another one may be wanted by now.
                if (wanted?.source != opening.source || player != null) return@post
                if (animation is LottieComposition) show(animation) else report("error", animation)
            }
        }
    }

    private fun show(animation: LottieComposition) {
        val wanted = wanted ?: return
        val player = LottieDrawable()
        // A mistake in the file must not close the app.
        player.setSafeMode(true)
        // What less motion means is decided in `follow`, as on the other platforms.
        player.setSystemAnimationsAreEnabled(true)
        player.enableFeatureFlag(LottieFeatureFlag.MergePathsApi19, true)
        player.maintainOriginalImageBounds = true
        player.setFontAssetDelegate(object : FontAssetDelegate() {
            override fun fetchFont(family: String?, style: String?, name: String?): Typeface {
                val weight = when {
                    style == null -> 400
                    "semi" in style.lowercase() -> 600
                    "bold" in style.lowercase() -> 700
                    "medium" in style.lowercase() -> 500
                    else -> 400
                }
                return Bridge.typeface(family, weight)
            }
        })
        player.composition = animation
        player.repeatCount = if (wanted.repeat) LottieDrawable.INFINITE else 0
        player.addAnimatorListener(object : AnimatorListenerAdapter() {
            override fun onAnimationEnd(animation: Animator) = end()
        })
        scaleType = if (wanted.cover) ScaleType.CENTER_CROP else ScaleType.FIT_CENTER
        this.player = player
        setImageDrawable(player)
        jump(wanted.progress ?: 0f)
        follow()
    }

    private fun jump(place: Float) {
        hasEnded = false
        player?.progress = place
    }

    private fun follow() {
        val wanted = wanted ?: return
        val player = player ?: return
        player.speed = wanted.speed
        when {
            !wanted.playing || hasEnded -> player.pauseAnimation()
            !wanted.moves && !ValueAnimator.areAnimatorsEnabled() -> {
                player.pauseAnimation()
                jump(wanted.still)
                if (!wanted.repeat) end()
            }
            // The library would start again.
            !wanted.repeat && player.progress >= 0.999f -> end()
            !player.isAnimating -> player.resumeAnimation()
        }
    }

    private fun end() {
        if (hasEnded) return
        hasEnded = true
        report("ended", true)
    }

    private fun report(name: String, value: Any) = Bridge.emit(this, JSONObject().put(name, value).toString())
}

/** Reads a file in JSON, or a `.lottie` file, which is a ZIP archive. */
private object LottieFile {
    fun read(source: String): LottieComposition {
        val bytes = load(source)
        val isZip = bytes.size > 1 && bytes[0] == 'P'.code.toByte() && bytes[1] == 'K'.code.toByte()
        val files = if (isZip) unzip(bytes) else emptyMap()
        val json = if (isZip) chosen(files) else bytes
        val result = LottieCompositionFactory.fromJsonInputStreamSync(ByteArrayInputStream(json), null)
        val animation = result.value?.takeIf { it.layers.isNotEmpty() } ?: throw IOException("it is not a Lottie file")
        for (picture in animation.images.values) {
            val name = picture.fileName
            if (name.startsWith("data:")) continue
            val file = files["images/$name"] ?: files["i/$name"] ?: throw IOException(
                "it needs the picture $name, which is not in the file. Export it with its pictures inside, or as .lottie")
            picture.bitmap = BitmapFactory.decodeByteArray(file, 0, file.size) ?: throw IOException("its picture $name cannot be read")
        }
        return animation
    }

    private fun load(source: String): ByteArray {
        Bridge.openAsset(source)?.use { return it.readBytes() }
        val connection = URL(source).openConnection()
        connection.connectTimeout = 30_000
        connection.readTimeout = 30_000
        if (connection is HttpURLConnection && connection.responseCode >= 400) throw IOException("status ${connection.responseCode}")
        return connection.getInputStream().use { it.readBytes() }
    }

    private fun unzip(bytes: ByteArray): Map<String, ByteArray> = try {
        ZipInputStream(ByteArrayInputStream(bytes)).use { zip ->
            generateSequence { zip.nextEntry }.associate { it.name to zip.readBytes() }
        }
    } catch (_: EOFException) {
        throw IOException("the file is not complete")
    }

    /** Of several animations in one file the active one, or the first. */
    private fun chosen(files: Map<String, ByteArray>): ByteArray {
        val manifest = try {
            JSONObject(files["manifest.json"]?.decodeToString() ?: "{}")
        } catch (_: JSONException) {
            JSONObject()
        }
        val id = manifest.optString("activeAnimationId")
            .ifEmpty { manifest.optJSONObject("initial")?.optString("animation").orEmpty() }
            .ifEmpty { manifest.optJSONArray("animations")?.optJSONObject(0)?.optString("id").orEmpty() }
        return files["animations/$id.json"] ?: files["a/$id.json"] ?: throw IOException("there is no animation in the file")
    }
}
