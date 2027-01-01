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
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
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
        if (on) choose(sound, "speaker")
        else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) sound.clearCommunicationDevice()
        else old(sound, null)
        call.reply()
        changed(sound)
    }

    fun choose(call: Call) {
        val sound = call.context.getSystemService(AudioManager::class.java)
        choose(sound, call.string("id"))
        call.reply()
        changed(sound)
    }

    private fun choose(sound: AudioManager, id: String) {
        val device = devices(sound).find { id(it) == id } ?: return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) sound.setCommunicationDevice(device) else old(sound, device)
    }

    /** Before Android 12 there were only two switches, and a cable comes before the ear by itself. */
    @Suppress("DEPRECATION")
    private fun old(sound: AudioManager, device: AudioDeviceInfo?) {
        val isBluetooth = device != null && kind(device) == "Bluetooth"
        sound.isSpeakerphoneOn = device != null && kind(device) == "Speaker"
        if (isBluetooth) sound.startBluetoothSco() else sound.stopBluetoothSco()
        sound.isBluetoothScoOn = isBluetooth
    }

    private val listeners = LinkedHashSet<Call>()
    private var stopWatching: (() -> Unit)? = null

    fun outputs(call: Call) {
        val context = call.context
        val sound = context.getSystemService(AudioManager::class.java)
        if (listeners.isEmpty()) watch(context, sound)
        listeners += call
        call.onCancel {
            listeners -= call
            if (listeners.isEmpty()) {
                stopWatching?.invoke()
                stopWatching = null
            }
        }
        call.reply(known(sound))
    }

    private fun watch(context: Context, sound: AudioManager) {
        val devices = object : AudioDeviceCallback() {
            override fun onAudioDevicesAdded(added: Array<out AudioDeviceInfo>?) = changed(sound)
            override fun onAudioDevicesRemoved(removed: Array<out AudioDeviceInfo>?) = changed(sound)
        }
        sound.registerAudioDeviceCallback(devices, Handler(Looper.getMainLooper()))
        var stop = { sound.unregisterAudioDeviceCallback(devices) }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val chosen = AudioManager.OnCommunicationDeviceChangedListener { changed(sound) }
            sound.addOnCommunicationDeviceChangedListener(context.mainExecutor, chosen)
            val before = stop
            stop = {
                before()
                sound.removeOnCommunicationDeviceChangedListener(chosen)
            }
        }
        stopWatching = stop
    }

    private fun changed(sound: AudioManager) {
        val known = known(sound)
        for (call in listeners.toList()) call.reply(known)
    }

    private fun devices(sound: AudioManager): List<AudioDeviceInfo> {
        val all = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) sound.availableCommunicationDevices
        else sound.getDevices(AudioManager.GET_DEVICES_OUTPUTS).toList()
        return all.filter { kind(it) != null }.distinctBy(::id)
    }

    private fun known(sound: AudioManager): Map<String, Any> {
        val all = devices(sound)
        @Suppress("DEPRECATION")
        val now = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) sound.communicationDevice else {
            val kinds = when {
                sound.isSpeakerphoneOn -> listOf("Speaker")
                sound.isBluetoothScoOn -> listOf("Bluetooth")
                else -> listOf("Wired", "Ear", "Speaker")
            }
            kinds.firstNotNullOfOrNull { wanted -> all.find { kind(it) == wanted } }
        }
        val written = all.map {
            val isOwn = kind(it) == "Ear" || kind(it) == "Speaker"
            // The own ones are called like the phone.
            mapOf("id" to id(it), "kind" to kind(it), "name" to if (isOwn) "" else it.productName.toString())
        }
        return mapOf("all" to written, "now" to (now?.let(::id) ?: ""))
    }

    private fun id(device: AudioDeviceInfo) = when (val kind = kind(device)) {
        "Ear", "Speaker" -> kind.lowercase()
        else -> device.id.toString()
    }

    private fun kind(device: AudioDeviceInfo) = when (device.type) {
        AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> "Ear"
        AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> "Speaker"
        AudioDeviceInfo.TYPE_WIRED_HEADSET, AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_USB_HEADSET,
        AudioDeviceInfo.TYPE_USB_DEVICE -> "Wired"
        AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_BLE_HEADSET, AudioDeviceInfo.TYPE_HEARING_AID -> "Bluetooth"
        // Such as the one for music of the same headphones.
        else -> null
    }

    fun stop(call: Call) {
        val context = call.context
        val sound = context.getSystemService(AudioManager::class.java)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) sound.clearCommunicationDevice()
        else old(sound, null)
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
