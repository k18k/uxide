// For: dev.uxide.SmallWindow
package dev.uxide

import android.annotation.SuppressLint
import android.app.Activity
import android.app.ActivityOptions
import android.app.AppOpsManager
import android.app.PendingIntent
import android.app.PictureInPictureParams
import android.app.RemoteAction
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Rect
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Bundle
import android.util.Rational
import android.view.View
import android.widget.FrameLayout

/** Lets the controls of a film offer picture in picture. */
internal class SmallWindow : SmallWindows {
    fun offer(call: Call) {
        Players.smallWindows = this
        call.reply()
    }

    override fun isAllowed(context: Context): Boolean {
        if (!context.packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)) return false
        val rules = context.getSystemService(AppOpsManager::class.java)
        val name = AppOpsManager.OPSTR_PICTURE_IN_PICTURE
        val user = context.applicationInfo.uid
        @Suppress("DEPRECATION")
        val rule = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) rules.unsafeCheckOpNoThrow(name, user, context.packageName)
        else rules.checkOpNoThrow(name, user, context.packageName)
        return rule == AppOpsManager.MODE_ALLOWED
    }

    override fun open(playback: Playback, from: View) {
        // There is only one such window. The film that was in it goes on in the app.
        SmallWindowActivity.shown?.comeBack()
        SmallWindowActivity.next = playback
        SmallWindowActivity.place = Rect().also(from::getGlobalVisibleRect)
        val activity = playback.activity
        // Not `makeLaunchIntoPip`: with that one Android 17 opens the app when the user
        // closes the window, and says the same as when they make it large.
        val still = ActivityOptions.makeCustomAnimation(activity, 0, 0).toBundle()
        activity.startActivity(Intent(activity, SmallWindowActivity::class.java), still)
    }
}

/**
 * The film in a small window over other apps. It is an activity of its own, so that
 * the user can go on in the app below it, as on an iPhone.
 */
class SmallWindowActivity : Activity(), AwayWindow {
    private var playback: Playback? = null
    private var isBack = false
    private var wasSmall = false
    private var isStopped = false
    private lateinit var picture: Picture
    private var last = ""

    private val pressed = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val playback = playback ?: return
            when (intent.getIntExtra(WHAT, 0)) {
                BACK -> playback.seek((playback.position - 15).coerceAtLeast(0.0))
                FORWARD -> playback.seek(playback.position + 15)
                else -> if (playback.isPlaying) playback.pause() else playback.play()
            }
        }
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        // There is none if Android has ended the app and starts only this again.
        val playback = next?.takeIf { !it.isGone } ?: return finish()
        next = null
        this.playback = playback
        shown = this
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(pressed, IntentFilter(PRESSED), Context.RECEIVER_NOT_EXPORTED)
        } else {
            @SuppressLint("UnspecifiedRegisterReceiverFlag")
            registerReceiver(pressed, IntentFilter(PRESSED))
        }
        picture = Picture(this, playback, cover = false, controls = false, null)
        picture.isSmall = true
        // Over its place in the app, from where the system lets it shrink.
        setContentView(FrameLayout(this).apply {
            addView(picture, FrameLayout.LayoutParams(place.width(), place.height()).apply { setMargins(place.left, place.top, 0, 0) })
        })
        // The place is one on the screen, so the window has to begin at its corner; and
        // around the film the app stays visible. Before Android 11 it is black there.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.setDecorFitsSystemWindows(false)
            window.setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
            setTranslucent(true)
        }
        @Suppress("DEPRECATION") // Android 15 does it by itself.
        window.run {
            statusBarColor = Color.TRANSPARENT
            navigationBarColor = Color.TRANSPARENT
        }
        playback.away = this
        // The user may have forbidden it a moment ago.
        if (!enterPictureInPictureMode(about(this, playback))) comeBack()
    }

    override fun onPictureInPictureModeChanged(isSmall: Boolean, config: Configuration) {
        super.onPictureInPictureModeChanged(isSmall, config)
        if (isSmall) {
            wasSmall = true
            val all = FrameLayout.LayoutParams.MATCH_PARENT
            picture.layoutParams = FrameLayout.LayoutParams(all, all)
        } else if (isStopped) close()
    }

    override fun onStart() {
        super.onStart()
        isStopped = false
    }

    override fun onResume() {
        super.onResume()
        // The user has made it large again, which is a way back to the app.
        if (wasSmall && !isInPictureInPictureMode) comeBack()
    }

    override fun onStop() {
        super.onStop()
        isStopped = true
        if (isBack) return
        if (!isInPictureInPictureMode) close()
        // The screen is off.
        else if (playback?.inBackground == false) playback?.pause()
    }

    /** The user does not want to see the film any more. Android leaves the activity as it is. */
    private fun close() {
        if (isBack) return
        playback?.pause()
        comeBack()
    }

    override fun onDestroy() {
        super.onDestroy()
        if (shown === this) shown = null
        val playback = playback ?: return
        unregisterReceiver(pressed)
        if (playback.away === this) playback.away = null
        // Such as when Android needs the memory.
        if (!isBack) playback.pause()
    }

    override fun update() {
        val playback = playback ?: return
        val now = "${playback.isPlaying} ${playback.width} ${playback.height}"
        if (now != last && !isBack) setPictureInPictureParams(about(this, playback))
        last = now
    }

    override fun comeBack() {
        if (isBack) return
        isBack = true
        playback?.away = null
        finish()
        @Suppress("DEPRECATION")
        overridePendingTransition(0, 0)
    }

    override fun end() {
        isBack = true
        finish()
    }

    companion object {
        private const val PRESSED = "dev.uxide.SMALL_WINDOW"
        private const val WHAT = "what"
        private const val PLAY = 0
        private const val BACK = 1
        private const val FORWARD = 2
        internal var shown: SmallWindowActivity? = null

        /** The film to show, and where it is in the app. */
        internal var next: Playback? = null
        internal var place = Rect()

        internal fun about(activity: Activity, playback: Playback): PictureInPictureParams {
            val (width, height) = maxOf(1, playback.width) to maxOf(1, playback.height)
            // Android refuses windows that are longer than this.
            val shape = (width.toFloat() / height).coerceIn(0.42f, 2.38f)
            val scale = minOf(place.width().toFloat() / width, place.height().toFloat() / height)
            val film = Rect(place).apply {
                inset(((place.width() - width * scale) / 2).toInt(), ((place.height() - height * scale) / 2).toInt())
            }
            val play = if (playback.isPlaying) action(activity, PLAY, "Pause", android.R.drawable.ic_media_pause)
            else action(activity, PLAY, "Play", android.R.drawable.ic_media_play)
            val around = listOf(
                action(activity, BACK, "15 seconds back", android.R.drawable.ic_media_rew), play,
                action(activity, FORWARD, "15 seconds on", android.R.drawable.ic_media_ff),
            )
            return PictureInPictureParams.Builder().setAspectRatio(Rational((shape * 1000).toInt(), 1000)).setSourceRectHint(film)
                .setActions(if (activity.maxNumPictureInPictureActions < around.size) listOf(play) else around).build()
        }

        private fun action(context: Context, what: Int, name: String, sign: Int): RemoteAction {
            val intent = Intent(PRESSED).setPackage(context.packageName).putExtra(WHAT, what)
            val press = PendingIntent.getBroadcast(context, what, intent, PendingIntent.FLAG_IMMUTABLE)
            return RemoteAction(Icon.createWithResource(context, sign), name, name, press)
        }
    }
}
