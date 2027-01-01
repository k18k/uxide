// For: dev.uxide.CallSound
package dev.uxide

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager

class CallSound {
    private var focus: AudioFocusRequest? = null

    fun start(call: Call) = call.permissions(Manifest.permission.RECORD_AUDIO) { granted ->
        if (granted) begin(call) else call.fail("The app may not use the microphone")
    }

    private fun begin(call: Call) {
        val context = call.context
        val sound = context.getSystemService(AudioManager::class.java)
        val attributes = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()
        focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT).setAudioAttributes(attributes).build()
            .also { sound.requestAudioFocus(it) }
        sound.mode = AudioManager.MODE_IN_COMMUNICATION
        CallService.title = call.string("title")
        try {
            context.startForegroundService(Intent(context, CallService::class.java))
        } catch (_: IllegalStateException) {
            // Android lets a service start only while the app is in front. Without it the call goes on
            // for as long as the system lets it.
        }
        call.reply()
    }

    fun speaker(call: Call) {
        val sound = call.context.getSystemService(AudioManager::class.java)
        val on = call.bool("on")
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val speaker = sound.availableCommunicationDevices.find { it.type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER }
            if (on && speaker != null) sound.setCommunicationDevice(speaker) else sound.clearCommunicationDevice()
        } else {
            @Suppress("DEPRECATION")
            sound.isSpeakerphoneOn = on
        }
        call.reply()
    }

    fun stop(call: Call) {
        val context = call.context
        val sound = context.getSystemService(AudioManager::class.java)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) sound.clearCommunicationDevice()
        else @Suppress("DEPRECATION") run { sound.isSpeakerphoneOn = false }
        sound.mode = AudioManager.MODE_NORMAL
        focus?.let { sound.abandonAudioFocusRequest(it) }
        focus = null
        context.stopService(Intent(context, CallService::class.java))
        call.reply()
    }
}

/** Keeps the app and its microphone alive while the user talks. */
class CallService : Service() {
    private var awake: PowerManager.WakeLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, id: Int): Int {
        val manager = getSystemService(NotificationManager::class.java)
        val name = applicationInfo.loadLabel(packageManager)
        manager.createNotificationChannel(NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_LOW))
        val open = packageManager.getLaunchIntentForPackage(packageName)
        val shown = Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_phone_call)
            .setContentTitle(title)
            .setCategory(Notification.CATEGORY_CALL)
            .setUsesChronometer(true)
            .setOngoing(true)
            .setContentIntent(open?.let { PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE) })
            .build()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            startForeground(ID, shown, ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
        } else {
            startForeground(ID, shown)
        }
        if (awake == null) {
            val power = getSystemService(Context.POWER_SERVICE) as PowerManager
            awake = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "uxide:call").also { it.acquire(6 * 60 * 60 * 1000L) }
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        awake?.takeIf { it.isHeld }?.release()
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL = "uxide.call.running"
        private const val ID = 0x7ca11
        var title = ""
    }
}
