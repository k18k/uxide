// For: dev.uxide.NowPlaying
package dev.uxide

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.IBinder

class NowPlaying {
    fun show(call: Call) {
        val playback = Players.all[call.long("id")]
        call.reply()
        playback ?: return
        PlayingService.playback?.takeIf { it !== playback }?.onChange = null
        PlayingService.playback = playback
        PlayingService.title = call.string("title")
        PlayingService.artist = call.string("artist")
        playback.inBackground = true
        playback.stayAwake()
        val context = call.activity.applicationContext
        val changed = {
            val service = PlayingService.running
            // Android lets a service start only while the app is in front, so it
            // begins with the first sound and stays until the player is gone.
            if (service != null) service.tell()
            else if (playback.isPlaying) try {
                context.startForegroundService(Intent(context, PlayingService::class.java))
            } catch (_: IllegalStateException) {
                // The user has left the app before it began to play: it goes on for as
                // long as the system lets it, without a place in the notifications.
            }
        }
        playback.onChange = changed
        changed()
    }
}

/** Keeps the app alive while it plays, and shows what plays. */
class PlayingService : Service() {
    private lateinit var session: MediaSession

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        running = this
        session = MediaSession(this, "uxide")
        session.setCallback(object : MediaSession.Callback() {
            override fun onPlay() = Unit.also { playback?.play() }
            override fun onPause() = Unit.also { playback?.pause() }
            override fun onStop() = Unit.also { playback?.pause() }
            override fun onSeekTo(place: Long) = move { place / 1000.0 }
            override fun onFastForward() = move { it + 15 }
            override fun onRewind() = move { it - 15 }
        })
        session.isActive = true
    }

    private fun move(to: (Double) -> Double) {
        val playback = playback ?: return
        playback.seek(to(playback.position).coerceAtLeast(0.0))
    }

    override fun onStartCommand(intent: Intent?, flags: Int, id: Int): Int {
        when (intent?.action) {
            PAUSE -> playback?.pause()
            PLAY -> playback?.play()
        }
        tell()
        return START_NOT_STICKY
    }

    fun tell() {
        val playback = playback
        val isPlaying = playback?.isPlaying == true
        session.setMetadata(
            MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, ((playback?.duration ?: -0.001) * 1000).toLong()).build(),
        )
        val actions = PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
            PlaybackState.ACTION_SEEK_TO or PlaybackState.ACTION_FAST_FORWARD or PlaybackState.ACTION_REWIND
        session.setPlaybackState(
            PlaybackState.Builder().setActions(actions).setState(
                if (isPlaying) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
                ((playback?.position ?: 0.0) * 1000).toLong(), if (isPlaying) playback?.speed ?: 1f else 0f,
            ).build(),
        )
        val shown = notification(isPlaying)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(ID, shown, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        } else {
            startForeground(ID, shown)
        }
        // The player went away with its screen, or loads the next title: then
        // another one takes its place at once, and the service could not start again
        // while the screen is off.
        clock.removeCallbacks(leave)
        if (playback == null || playback.isGone) clock.postDelayed(leave, 2_000)
    }

    private val clock = android.os.Handler(android.os.Looper.getMainLooper())
    private val leave = Runnable {
        if (playback?.isGone != false) {
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
        }
    }

    private fun notification(isPlaying: Boolean): Notification {
        val manager = getSystemService(NotificationManager::class.java)
        val name = applicationInfo.loadLabel(packageManager)
        manager.createNotificationChannel(NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_LOW))
        val open = packageManager.getLaunchIntentForPackage(packageName)
        val action = Intent(this, PlayingService::class.java).setAction(if (isPlaying) PAUSE else PLAY)
        val button = Notification.Action.Builder(
            android.graphics.drawable.Icon.createWithResource(
                this, if (isPlaying) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play,
            ),
            if (isPlaying) "Pause" else "Play",
            PendingIntent.getService(this, 0, action, PendingIntent.FLAG_IMMUTABLE),
        ).build()
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle(title)
            .setContentText(artist)
            .setContentIntent(open?.let { PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE) })
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .addAction(button)
            .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(0))
            .build()
    }

    /** The user has thrown the app out of the list of open ones. */
    override fun onTaskRemoved(intent: Intent?) {
        playback?.pause()
        stopSelf()
    }

    override fun onDestroy() {
        running = null
        clock.removeCallbacks(leave)
        session.release()
        super.onDestroy()
    }

    companion object {
        private const val ID = 0x4b01
        private const val CHANNEL = "uxide.playing"
        private const val PAUSE = "uxide.pause"
        private const val PLAY = "uxide.play"
        internal var running: PlayingService? = null
        internal var playback: Playback? = null
        internal var title = ""
        internal var artist = ""
    }
}
