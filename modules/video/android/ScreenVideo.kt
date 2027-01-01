// For: dev.uxide.ScreenVideo
// The native half of `ScreenVideo` in ../mod.rs.
package dev.uxide

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.PixelFormat
import android.graphics.Point
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.ImageReader
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.view.Display

class ScreenVideo {
    private var running: Running? = null
    private var listener: Call? = null

    fun start(call: Call) {
        val projections = call.context.getSystemService(MediaProjectionManager::class.java)
        call.open(projections.createScreenCaptureIntent()) { code, data ->
            if (code != Activity.RESULT_OK || data == null) return@open call.fail("The user does not want to show the screen")
            // Android gives the screen only to an app with such a service, and only once that runs.
            ScreenService.begun = { problem ->
                if (problem != null) call.fail(problem)
                else try {
                    val projection = projections.getMediaProjection(code, data) ?: error("it is in use")
                    running?.close()
                    running = Running(call.context, projection, ::ended)
                    call.reply()
                } catch (error: RuntimeException) {
                    call.context.stopService(Intent(call.context, ScreenService::class.java))
                    call.fail("Android does not give the screen: ${error.message}")
                }
            }
            call.context.startForegroundService(Intent(call.context, ScreenService::class.java))
        }
    }

    fun stop(call: Call) {
        running?.close()
        running = null
        call.context.stopService(Intent(call.context, ScreenService::class.java))
        call.reply()
    }

    fun ended(call: Call) {
        listener = call
        call.onCancel { if (listener === call) listener = null }
    }

    /** The user has stopped it in the status bar, or Android has, as when the phone is locked. */
    private fun ended(which: Running) {
        if (running !== which) return
        running = null
        which.context.stopService(Intent(which.context, ScreenService::class.java))
        listener?.reply()
    }

    private class Running(
        val context: Context, private val projection: MediaProjection, private val ended: (Running) -> Unit,
    ) : MediaProjection.Callback(), DisplayManager.DisplayListener {
        private val thread = HandlerThread("uxide.screen").apply { start() }
        private val handler = Handler(thread.looper)
        private val main = Handler(context.mainLooper)
        private val displays = context.getSystemService(DisplayManager::class.java)
        private var size = screen()
        private var reader = reader(size)
        private val display: VirtualDisplay?

        init {
            projection.registerCallback(this, main)
            display = projection.createVirtualDisplay(
                "uxide", size.x, size.y, context.resources.displayMetrics.densityDpi,
                DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, reader.surface, null, null,
            )
            displays.registerDisplayListener(this, main)
        }

        private fun screen() = Point().also {
            @Suppress("DEPRECATION")
            displays.getDisplay(Display.DEFAULT_DISPLAY).getRealSize(it)
        }.let { smaller(it.x, it.y) }

        /** As large as the pictures of a camera, and even, as encoders want it. */
        private fun smaller(width: Int, height: Int): Point {
            val part = minOf(1f, 1280f / maxOf(width, height, 1))
            return Point(maxOf(2, (width * part).toInt() / 2 * 2), maxOf(2, (height * part).toInt() / 2 * 2))
        }

        private fun reader(size: Point) = ImageReader.newInstance(size.x, size.y, PixelFormat.RGBA_8888, 3).also { own ->
            own.setOnImageAvailableListener({ take(own) }, handler)
        }

        private fun take(reader: ImageReader) {
            val picture = try {
                reader.acquireLatestImage() ?: return
            } catch (_: IllegalStateException) {
                return
            }
            picture.use {
                val points = it.planes[0]
                Bridge.nativeScreenTaken(it.width, it.height, it.timestamp, points.buffer, points.rowStride)
            }
        }

        /** The phone was turned, or the one app that the user shows has another size. */
        private fun fit(next: Point) {
            if (next == size) return
            size = next
            val old = reader
            reader = reader(next)
            display?.resize(next.x, next.y, context.resources.displayMetrics.densityDpi)
            display?.surface = reader.surface
            // On the thread of the frames, which may be reading from it.
            handler.post { old.close() }
        }

        override fun onDisplayChanged(id: Int) {
            // Since Android 14 `onCapturedContentResize` says it, for one app too.
            if (id == Display.DEFAULT_DISPLAY && Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) fit(screen())
        }

        override fun onCapturedContentResize(width: Int, height: Int) = fit(smaller(width, height))
        override fun onDisplayAdded(id: Int) = Unit
        override fun onDisplayRemoved(id: Int) = Unit

        override fun onStop() {
            release()
            ended(this)
        }

        fun close() {
            projection.unregisterCallback(this)
            release()
            projection.stop()
        }

        private fun release() {
            displays.unregisterDisplayListener(this)
            display?.release()
            handler.post {
                reader.close()
                thread.quitSafely()
            }
        }
    }
}

/** Android wants one while an app takes the screen. */
class ScreenService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, id: Int): Int {
        val manager = getSystemService(NotificationManager::class.java)
        val name = applicationInfo.loadLabel(packageManager)
        manager.createNotificationChannel(NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_LOW))
        val shown = Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.presence_video_online)
            .setContentTitle(name)
            .setOngoing(true)
            .build()
        val problem = try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                startForeground(ID, shown, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
            } else {
                startForeground(ID, shown)
            }
            null
        } catch (error: RuntimeException) {
            stopSelf()
            "Android does not give the screen: ${error.message}"
        }
        begun?.invoke(problem)
        begun = null
        return START_NOT_STICKY
    }

    companion object {
        private const val CHANNEL = "uxide.screen"
        private const val ID = 0x5c4ee
        /** Who waits until it runs. */
        var begun: ((problem: String?) -> Unit)? = null
    }
}
