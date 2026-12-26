// For: dev.uxide.Players
// The native half of ../mod.rs.
package dev.uxide

import android.annotation.SuppressLint
import android.app.Activity
import android.app.Application
import android.app.Dialog
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.SurfaceTexture
import android.graphics.drawable.Drawable
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaPlayer
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.Surface
import android.view.TextureView
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.SeekBar
import android.widget.TextView
import org.json.JSONObject

class Players {
    fun open(call: Call) {
        val id = call.long("id")
        val playback = Playback(call)
        all[id] = playback
        call.onCancel {
            playback.release()
            if (all[id] === playback) all.remove(id)
        }
        playback.load(call.string("url"))
    }

    fun act(call: Call) {
        val playback = all[call.long("id")]
        val value = call.double("value")
        when (call.string("what")) {
            "play" -> playback?.play()
            "pause" -> playback?.pause()
            "seek" -> playback?.seek(value)
            "volume" -> playback?.volume = value.toFloat()
            "rate" -> playback?.speed = value.toFloat()
            "repeat" -> playback?.repeats = value > 0
            "full" -> playback?.let { fullScreen(call.activity, it) }
        }
        call.reply()
    }

    fun sound(call: Call) {
        call.reply()
        val media = MediaPlayer()
        media.setAudioAttributes(
            AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build(),
        )
        media.setOnPreparedListener { it.start() }
        media.setOnCompletionListener { sounds.remove(it); it.release() }
        media.setOnErrorListener { failed, _, _ -> sounds.remove(failed); failed.release(); true }
        try {
            media.read(call.activity, call.string("url"))
            sounds.add(media)
            media.prepareAsync()
        } catch (_: java.io.IOException) {
            media.release()
        }
    }

    /** Short sounds, so that nothing collects them before they have ended. */
    private val sounds = HashSet<MediaPlayer>()

    companion object {
        internal val all = HashMap<Long, Playback>()

        /** Set by SmallWindow.kt, which not every app has. */
        internal var smallWindows: SmallWindows? = null

        /** Shows the film over everything, until the user goes back. */
        internal fun fullScreen(context: Context, playback: Playback) {
            val dialog = Dialog(context, android.R.style.Theme_Black_NoTitleBar_Fullscreen)
            dialog.setContentView(Picture(context, playback, cover = false, controls = true) { dialog.dismiss() })
            dialog.show()
            val window = dialog.window ?: return
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                window.insetsController?.hide(WindowInsets.Type.systemBars())
            } else {
                @Suppress("DEPRECATION")
                window.decorView.systemUiVisibility =
                    View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
            }
            playback.play()
        }
    }
}

/** Opens the small window over other apps: picture in picture. */
internal interface SmallWindows {
    /** Not every device can, and the user may have forbidden it. */
    fun isAllowed(context: Context): Boolean

    fun open(playback: Playback, from: View)
}

/** The small window that shows a film at the moment. */
internal interface AwayWindow {
    fun update()

    /** Back to the app, where the film goes on. */
    fun comeBack()

    /** The film is gone. */
    fun end()
}

private fun MediaPlayer.read(context: Context, url: String) {
    val asset = "file:///android_asset/"
    if (url.startsWith(asset)) {
        context.assets.openFd(Uri.decode(url.removePrefix(asset))).use { setDataSource(it.fileDescriptor, it.startOffset, it.length) }
    } else {
        setDataSource(context, Uri.parse(url))
    }
}

/** One film or sound that plays. */
internal class Playback(private val call: Call) {
    val activity = call.activity
    private val audio = activity.getSystemService(AudioManager::class.java)
    private val clock = Handler(Looper.getMainLooper())
    private val media = MediaPlayer()
    private var isReady = false
    private var isReleased = false
    private var isWaiting = false
    private var wantsToPlay = false
    private var hasEnded = false
    private var last = ""

    /** Where to go once it is loaded. */
    private var start = 0.0

    /** Goes on when the user leaves the app. */
    var inBackground = false

    /** For the lock screen. */
    var onChange: (() -> Unit)? = null

    /** What listens to the buttons there, `next` and `previous`. */
    val buttons = HashMap<String, ArrayList<Call>>()

    /** While the film is in the small window. */
    var away: AwayWindow? = null
        set(value) {
            field = value
            pictures.forEach { it.update() }
        }

    /** The views that show it; the last one has the picture. */
    private val pictures = ArrayList<Picture>()

    var volume = 1f
        set(value) {
            field = value
            media.setVolume(value, value)
        }

    var speed = 1f
        set(value) {
            field = value
            // Setting it also starts the film, so not while it stands.
            if (isPlaying) media.playbackParams = media.playbackParams.setSpeed(value)
        }

    var repeats = false
        set(value) {
            field = value
            media.isLooping = value
        }

    val isPlaying get() = isReady && media.isPlaying
    val duration get() = if (isReady && media.duration > 0) media.duration / 1000.0 else null
    val position get() = if (isReady) media.currentPosition / 1000.0 else start
    val width get() = if (isReady) media.videoWidth else 0
    val height get() = if (isReady) media.videoHeight else 0

    val isGone get() = isReleased


    /** The headphones were pulled out: nobody wants the loudspeaker then. */
    private val unplugged = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = pause()
    }

    private val leaving = object : Application.ActivityLifecycleCallbacks {
        override fun onActivityStopped(stopped: Activity) {
            if (stopped === activity && !inBackground && away == null) pause()
        }

        override fun onActivityCreated(activity: Activity, state: Bundle?) = Unit
        override fun onActivityStarted(activity: Activity) = Unit
        override fun onActivityResumed(activity: Activity) = Unit
        override fun onActivityPaused(activity: Activity) = Unit
        override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) = Unit
        override fun onActivityDestroyed(destroyed: Activity) {
            // The user has thrown the app out of the list of open ones.
            if (destroyed === activity) away?.let { pause(); it.end() }
        }
    }

    private val tick = object : Runnable {
        override fun run() {
            report()
            if (isPlaying) clock.postDelayed(this, 250)
        }
    }

    init {
        activity.application.registerActivityLifecycleCallbacks(leaving)
        val noisy = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            activity.applicationContext.registerReceiver(unplugged, noisy, Context.RECEIVER_NOT_EXPORTED)
        } else {
            @SuppressLint("UnspecifiedRegisterReceiverFlag")
            activity.applicationContext.registerReceiver(unplugged, noisy)
        }
        media.setAudioAttributes(ATTRIBUTES)
        media.setOnPreparedListener {
            isReady = true
            if (start > 0) seek(start) else if (pictures.isNotEmpty()) drawAgain()
            pictures.forEach { it.fit() }
            if (wantsToPlay) play() else report()
        }
        media.setOnVideoSizeChangedListener { _, _, _ -> pictures.forEach { it.fit() } }
        media.setOnCompletionListener {
            wantsToPlay = false
            hasEnded = true
            quiet()
            report()
        }
        media.setOnInfoListener { _, what, _ ->
            if (what == MediaPlayer.MEDIA_INFO_BUFFERING_START) isWaiting = true
            if (what == MediaPlayer.MEDIA_INFO_BUFFERING_END) isWaiting = false
            report()
            false
        }
        media.setOnSeekCompleteListener { report() }
        media.setOnErrorListener { _, what, extra ->
            // The second is what the system says of a server that does not answer.
            val isLost = extra == MediaPlayer.MEDIA_ERROR_IO || extra == Int.MIN_VALUE
            fail(if (isLost) "it could not be loaded" else "it cannot be played ($what, $extra)")
            true
        }
    }

    fun load(url: String) {
        try {
            media.read(activity, url)
            media.prepareAsync()
            // For a server that does not answer, the system tries for minutes and
            // says nothing.
            clock.postDelayed({ if (!isReady) fail("it could not be loaded") }, 30_000)
        } catch (error: Exception) {
            fail("it could not be loaded: ${error.message}")
        }
    }

    private fun fail(reason: String) {
        isReady = false
        wantsToPlay = false
        call.reply(mapOf("error" to reason))
    }

    fun play() {
        wantsToPlay = true
        if (!isReady) return
        if (volume > 0) {
            heard.add(this)
            audio.requestAudioFocus(FOCUS)
        }
        hasEnded = false
        media.start()
        if (speed != 1f) media.playbackParams = media.playbackParams.setSpeed(speed)
        clock.removeCallbacks(tick)
        clock.post(tick)
    }

    fun pause() {
        wantsToPlay = false
        if (isPlaying) media.pause()
        quiet()
        report()
    }

    private fun quiet() {
        if (heard.remove(this) && heard.isEmpty()) audio.abandonAudioFocusRequest(FOCUS)
    }

    fun seek(seconds: Double) {
        hasEnded = false
        start = seconds
        if (isReady) media.seekTo((seconds * 1000).toLong(), MediaPlayer.SEEK_CLOSEST)
    }

    /** Lets it go on while the phone sleeps. */
    fun stayAwake() = media.setWakeMode(activity.applicationContext, android.os.PowerManager.PARTIAL_WAKE_LOCK)

    fun release() {
        if (isReleased) return
        isReady = false
        isReleased = true
        clock.removeCallbacksAndMessages(null)
        quiet()
        activity.application.unregisterActivityLifecycleCallbacks(leaving)
        activity.applicationContext.unregisterReceiver(unplugged)
        media.release()
        away?.end()
        onChange?.invoke()
        onChange = null
    }

    /** The view shows the film from now on, instead of the one before. */
    fun show(picture: Picture) {
        pictures.remove(picture)
        pictures.add(picture)
        if (!isReleased) media.setSurface(picture.surface)
        drawAgain()
    }

    /** Without this a film that stands still shows nothing, or an old picture. */
    private fun drawAgain() {
        if (isReady && !isPlaying) media.seekTo(media.currentPosition.toLong(), MediaPlayer.SEEK_CLOSEST)
    }

    fun hide(picture: Picture) {
        val wasShown = pictures.lastOrNull() === picture
        pictures.remove(picture)
        if (wasShown && !isReleased) {
            media.setSurface(pictures.lastOrNull()?.surface)
            drawAgain()
        }
    }

    private fun report() {
        if (isReleased) return
        val state = when {
            hasEnded -> "ended"
            !isReady || isWaiting && wantsToPlay -> "loading"
            media.isPlaying -> "playing"
            else -> "paused"
        }
        val now = mapOf("state" to state, "position" to position, "duration" to duration)
        if (now.toString() == last) return
        val isOther = !last.startsWith("{state=$state,")
        last = now.toString()
        call.reply(now)
        pictures.forEach { it.update() }
        away?.update()
        if (isOther) onChange?.invoke()
    }

    companion object {
        private val ATTRIBUTES: AudioAttributes = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE).build()

        /** Those of this app that can be heard. They may play together. */
        private val heard = LinkedHashSet<Playback>()

        /** What to do when other apps want to be heard. */
        private val FOCUS: AudioFocusRequest = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(ATTRIBUTES)
            .setOnAudioFocusChangeListener { change ->
                if (change == AudioManager.AUDIOFOCUS_LOSS || change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
                    heard.toList().forEach { it.pause() }
                }
            }
            .build()
    }
}

/** The element `Video`. */
class VideoView(context: Context) : FrameLayout(context) {
    private var wanted = ""

    fun setData(json: String) {
        if (json == wanted) return
        wanted = json
        val data = JSONObject(json)
        val playback = Players.all[data.getLong("player")] ?: return
        val picture = Picture(context, playback, data.getBoolean("cover"), data.getBoolean("controls"), null)
        removeAllViews()
        addView(picture, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
    }
}

/** The picture of a film, with buttons if they are wanted. `close` ends the full screen. */
@SuppressLint("ViewConstructor")
internal class Picture(
    context: Context, private val playback: Playback, private val cover: Boolean, controls: Boolean, close: (() -> Unit)?,
) : FrameLayout(context), TextureView.SurfaceTextureListener {
    private val texture = TextureView(context)
    var surface: Surface? = null
        private set
    private var bar: Bar? = null

    /** Whether this is the picture in the small window. */
    var isSmall = false

    /** What stands here while the film is in the small window. A tap brings it back. */
    private val instead = ImageView(context).apply {
        setBackgroundColor(Color.BLACK)
        scaleType = ImageView.ScaleType.CENTER
        setImageDrawable(Sign(context, Sign.AWAY))
        contentDescription = "Picture in picture"
        visibility = GONE
        setOnClickListener { playback.away?.comeBack() }
    }

    init {
        setBackgroundColor(if (cover) Color.TRANSPARENT else Color.BLACK)
        texture.surfaceTextureListener = this
        addView(texture, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        addView(instead, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        if (controls) {
            val bar = Bar(context, playback, close)
            this.bar = bar
            addView(bar, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT, Gravity.BOTTOM))
            setOnClickListener { bar.turn() }
        }
    }

    fun update() {
        keepScreenOn = playback.isPlaying && playback.width > 0
        instead.visibility = if (playback.away != null && !isSmall) VISIBLE else GONE
        bar?.update()
    }

    /** Gives the film its shape in the space there is. */
    fun fit() {
        val (film, own) = playback.width.toFloat() / playback.height to width.toFloat() / height
        if (playback.width == 0 || playback.height == 0 || width == 0 || height == 0) return
        // Whether the sides of the film touch those of the view.
        val isWide = if (cover) film < own else film > own
        texture.scaleX = if (isWide) 1f else film / own
        texture.scaleY = if (isWide) own / film else 1f
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        fit()
    }

    override fun onSurfaceTextureAvailable(texture: SurfaceTexture, width: Int, height: Int) {
        surface = Surface(texture)
        playback.show(this)
        fit()
        update()
    }

    override fun onSurfaceTextureDestroyed(texture: SurfaceTexture): Boolean {
        playback.hide(this)
        surface?.release()
        surface = null
        return true
    }

    override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, width: Int, height: Int) = Unit
    override fun onSurfaceTextureUpdated(texture: SurfaceTexture) = Unit
}

/** Play, the place in the film, and the full screen. */
@SuppressLint("ViewConstructor", "SetTextI18n")
private class Bar(context: Context, private val playback: Playback, private val close: (() -> Unit)?) : LinearLayout(context) {
    private val play = button("Play", Sign.PLAY) { if (playback.isPlaying) playback.pause() else playback.play() }
    private val place = SeekBar(context)
    private val time = TextView(context)
    private val small = button("Picture in picture", Sign.AWAY) {
        val away = playback.away
        if (away != null) away.comeBack() else {
            Players.smallWindows?.open(playback, parent as View)
            close?.invoke()
        }
    }
    private val canBeSmall = Players.smallWindows?.isAllowed(context) == true
    private var isMoving = false
    private val leave = Runnable { if (playback.isPlaying) visibility = View.INVISIBLE }

    init {
        gravity = Gravity.CENTER_VERTICAL
        // The same way round in every language, as on any player.
        layoutDirection = View.LAYOUT_DIRECTION_LTR
        setBackgroundColor(0x99000000.toInt())
        isClickable = true
        addView(play)
        addView(place, LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        time.setTextColor(Color.WHITE)
        time.textSize = 13f
        addView(time)
        addView(small)
        addView(button(if (close == null) "Full screen" else "Close", if (close == null) Sign.FULL else Sign.SMALL) {
            close?.invoke() ?: Players.fullScreen(context, playback)
        })
        place.max = 1000
        place.contentDescription = "Position"
        place.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(bar: SeekBar, progress: Int, byUser: Boolean) {
                if (byUser) playback.duration?.let { playback.seek(it * progress / 1000) }
            }

            override fun onStartTrackingTouch(bar: SeekBar) {
                isMoving = true
            }

            override fun onStopTrackingTouch(bar: SeekBar) {
                isMoving = false
                stay()
            }
        })
        update()
    }

    fun turn() {
        if (visibility == View.VISIBLE) visibility = View.INVISIBLE else stay()
    }

    /** Shows itself for a while. */
    private fun stay() {
        visibility = View.VISIBLE
        removeCallbacks(leave)
        postDelayed(leave, 3000)
    }

    private var wasPlaying = false

    fun update() {
        val isPlaying = playback.isPlaying
        if (isPlaying != wasPlaying) {
            wasPlaying = isPlaying
            play.setImageDrawable(Sign(context, if (isPlaying) Sign.PAUSE else Sign.PLAY))
            play.contentDescription = if (isPlaying) "Pause" else "Play"
            stay()
        }
        // A sound has nothing to show there.
        small.visibility = if (canBeSmall && playback.width > 0) View.VISIBLE else View.GONE
        val duration = playback.duration
        place.isEnabled = duration != null
        if (!isMoving) place.progress = if (duration == null) 0 else (playback.position / duration * 1000).toInt()
        time.text = if (duration == null) clock(playback.position) else "${clock(playback.position)} / ${clock(duration)}"
    }

    private fun clock(seconds: Double): String {
        val all = seconds.toInt()
        val short = "%d:%02d".format(all / 60 % 60, all % 60)
        return if (all < 3600) short else "%d:%02d:%02d".format(all / 3600, all / 60 % 60, all % 60)
    }

    private fun button(name: String, sign: Int, run: () -> Unit) = ImageButton(context).apply {
        setImageDrawable(Sign(context, sign))
        setBackgroundColor(Color.TRANSPARENT)
        contentDescription = name
        val size = (48 * resources.displayMetrics.density).toInt()
        layoutParams = LayoutParams(size, size)
        setOnClickListener { run() }
    }
}

/** The signs on the buttons, 24 points large. */
private class Sign(context: Context, private val kind: Int) : Drawable() {
    private val scale = context.resources.displayMetrics.density
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE }

    override fun getIntrinsicWidth() = (24 * scale).toInt()
    override fun getIntrinsicHeight() = (24 * scale).toInt()

    override fun draw(canvas: Canvas) {
        canvas.save()
        canvas.translate(bounds.left.toFloat(), bounds.top.toFloat())
        canvas.scale(scale, scale)
        when (kind) {
            PLAY -> canvas.drawPath(Path().apply { moveTo(8f, 5f); lineTo(19f, 12f); lineTo(8f, 19f); close() }, paint)
            PAUSE -> {
                canvas.drawRect(7f, 5f, 10.5f, 19f, paint)
                canvas.drawRect(13.5f, 5f, 17f, 19f, paint)
            }
            AWAY -> {
                canvas.drawRect(12f, 12f, 19f, 17f, paint)
                paint.style = Paint.Style.STROKE
                paint.strokeWidth = 2f
                canvas.drawRect(3f, 5f, 21f, 19f, paint)
                paint.style = Paint.Style.FILL
            }
            else -> {
                paint.style = Paint.Style.STROKE
                paint.strokeWidth = 2f
                // A corner, and the same one turned three times.
                val (tip, end) = if (kind == FULL) 5f to 10f else 10f to 5f
                repeat(4) {
                    canvas.drawPath(Path().apply { moveTo(end, tip); lineTo(tip, tip); lineTo(tip, end) }, paint)
                    canvas.rotate(90f, 12f, 12f)
                }
            }
        }
        canvas.restore()
    }

    override fun setAlpha(alpha: Int) {
        paint.alpha = alpha
    }

    override fun setColorFilter(filter: ColorFilter?) {
        paint.colorFilter = filter
    }

    @Deprecated("Nothing asks any more", ReplaceWith("PixelFormat.TRANSLUCENT"))
    override fun getOpacity() = PixelFormat.TRANSLUCENT

    companion object {
        const val PLAY = 0
        const val PAUSE = 1
        const val FULL = 2
        const val SMALL = 3
        const val AWAY = 4
    }
}
