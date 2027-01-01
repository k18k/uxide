// For: dev.uxide.Ringing
// The native half of ../mod.rs.
package dev.uxide

import android.app.Activity
import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Person
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONObject

/** Calls that ring. */
class Ringing {
    fun ring(call: Call) {
        ring(call.context, call.arguments.getJSONObject("ring"))
        call.reply()
    }

    /** Android has no screen of its own for a call that the user starts. The notification is from `CallSound`. */
    fun call(call: Call) = call.reply()

    fun connected(call: Call) = call.reply()

    /** Only iOS has one of its own for calls. */
    fun tokens(call: Call) = Unit

    fun stop(call: Call) {
        stop(call.context, call.string("id"))
        call.reply()
    }

    /** Android has no screen of its own for an answered call. */
    fun mute(call: Call) = call.reply()

    companion object {
        private const val CHANNEL = "uxide.calls"
        /** The screens of calls that ring, by their ids. */
        internal val screens = HashMap<String, RingingActivity>()

        private fun manager(context: Context) = context.getSystemService(NotificationManager::class.java)

        private fun channel(context: Context) {
            val name = context.applicationInfo.loadLabel(context.packageManager)
            val channel = NotificationChannel(CHANNEL, "$name ☎", NotificationManager.IMPORTANCE_HIGH)
            val use = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build()
            channel.setSound(RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE), use)
            channel.enableVibration(true)
            channel.vibrationPattern = longArrayOf(0, 1000, 1000)
            channel.lockscreenVisibility = Notification.VISIBILITY_PUBLIC
            manager(context).createNotificationChannel(channel)
        }

        @JvmStatic
        fun ring(context: Context, ring: JSONObject) {
            val id = ring.getString("id")
            if (manager(context).activeNotifications.any { it.tag == id && it.notification.channelId == CHANNEL }) return
            channel(context)
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            fun screen(action: String) = PendingIntent.getActivity(
                context, (id + action).hashCode(), RingingActivity.intent(context, ring).setAction(action), flags,
            )
            val decline = PendingIntent.getBroadcast(
                context, id.hashCode(), Intent(context, RingingReceiver::class.java).putExtra("id", id), flags,
            )
            val name = ring.getString("name")
            val builder = Notification.Builder(context, CHANNEL)
                .setSmallIcon(context.resources.getIdentifier("uxide_notification", "drawable", context.packageName))
                .setContentTitle(name)
                .setContentText(ring.getString("text"))
                .setCategory(Notification.CATEGORY_CALL)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setOngoing(true)
                .setTimeoutAfter(ring.getLong("seconds") * 1000)
                .setContentIntent(screen("show"))
                .setFullScreenIntent(screen("show"), true)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                val person = Person.Builder().setName(name).setImportant(true).build()
                builder.setStyle(Notification.CallStyle.forIncomingCall(person, decline, screen("answer")).setIsVideo(ring.getBoolean("is_video")))
            } else {
                builder.addAction(Notification.Action.Builder(null, "✕", decline).build())
                builder.addAction(Notification.Action.Builder(null, "✓", screen("answer")).build())
            }
            builder.addExtras(Bundle().apply { putString(CHANNEL, ring.toString()) })
            // The sound begins again until somebody does something.
            val notification = builder.build().apply { this.flags = this.flags or Notification.FLAG_INSISTENT }
            manager(context).notify(id, 1, notification)
            tell(context, id, "rings") {}
        }

        /** What a test does to the call that rings. Says whether there is one. */
        @JvmStatic
        fun press(context: Context, what: String): Boolean {
            val shown = manager(context).activeNotifications.firstOrNull { it.notification.channelId == CHANNEL } ?: return false
            val ring = JSONObject(shown.notification.extras.getString(CHANNEL) ?: return false)
            when (what) {
                "answer" -> context.startActivity(RingingActivity.intent(context, ring).setAction(what))
                "end" -> say(context, ring.getString("id"), false) {}
                else -> return false
            }
            return true
        }

        internal fun stop(context: Context, id: String) {
            manager(context).cancel(id, 1)
            screens.remove(id)?.finish()
        }

        internal fun say(context: Context, id: String, isAnswered: Boolean, done: () -> Unit) {
            stop(context, id)
            tell(context, id, if (isAnswered) "answered" else "declined", done)
        }

        private fun tell(context: Context, id: String, what: String, done: () -> Unit) =
            Bridge.wakeFor(context, "call", JSONObject().put("id", id).put("what", what)) { done() }
    }
}

/** "Decline" in the notification. */
class RingingReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val pending = goAsync()
        Ringing.say(context.applicationContext, intent.getStringExtra("id") ?: "", false) { pending.finish() }
    }
}

/** The call over the whole screen, also while the phone is locked. */
class RingingActivity : Activity() {
    private var ring: JSONObject? = null
    private val main = Handler(Looper.getMainLooper())

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
            setShowWhenLocked(true)
            setTurnScreenOn(true)
        } else {
            @Suppress("DEPRECATION")
            window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON)
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        take(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        take(intent)
    }

    private fun take(intent: Intent) {
        val ring = JSONObject(intent.getStringExtra("ring") ?: return finish())
        this.ring = ring
        if (intent.action == "answer") return answer(ring)
        Ringing.screens[ring.getString("id")] = this
        show(ring)
        main.removeCallbacksAndMessages(null)
        main.postDelayed(::finish, ring.getLong("seconds") * 1000)
    }

    override fun onDestroy() {
        main.removeCallbacksAndMessages(null)
        ring?.getString("id")?.let { if (Ringing.screens[it] === this) Ringing.screens.remove(it) }
        super.onDestroy()
    }

    private fun answer(ring: JSONObject) {
        // This screen stays until the phone is unlocked.
        Ringing.screens.remove(ring.getString("id"))
        Ringing.say(applicationContext, ring.getString("id"), true) {}
        val open = packageManager.getLaunchIntentForPackage(packageName)?.setData(Uri.parse(ring.getString("link")))
        fun go() {
            startActivity(open)
            finish()
        }
        val keyguard = getSystemService(KeyguardManager::class.java)
        if (!keyguard.isKeyguardLocked) return go()
        keyguard.requestDismissKeyguard(this, object : KeyguardManager.KeyguardDismissCallback() {
            override fun onDismissSucceeded() = go()
            override fun onDismissError() = go()
            override fun onDismissCancelled() = finish()
        })
    }

    private fun show(ring: JSONObject) {
        fun px(points: Int) = (points * resources.displayMetrics.density).toInt()
        fun words(value: String, size: Float, color: Int) = TextView(this).apply {
            text = value
            textSize = size
            setTextColor(color)
            gravity = Gravity.CENTER
        }
        fun button(name: String, color: Int, turned: Float, run: () -> Unit) = ImageView(this).apply {
            setImageResource(resources.getIdentifier("uxide_call", "drawable", packageName))
            scaleType = ImageView.ScaleType.CENTER
            rotation = turned
            background = GradientDrawable().apply { shape = GradientDrawable.OVAL; setColor(color) }
            contentDescription = name
            setOnClickListener { run() }
        }
        val decline = button("Decline", Color.rgb(0xE5, 0x39, 0x35), 135f) {
            Ringing.say(applicationContext, ring.getString("id"), false) {}
        }
        val answer = button("Answer", Color.rgb(0x2E, 0xB8, 0x5C), 0f) { answer(ring) }
        val buttons = LinearLayout(this).apply {
            gravity = Gravity.CENTER
            for (button in listOf(decline, answer)) {
                addView(button, LinearLayout.LayoutParams(px(72), px(72)).apply { setMargins(px(44), 0, px(44), 0) })
            }
        }
        setContentView(LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            setBackgroundColor(Color.rgb(0x16, 0x16, 0x1A))
            setPadding(px(24), px(120), px(24), px(96))
            addView(words(ring.getString("name"), 34f, Color.WHITE))
            addView(words(ring.getString("text"), 17f, Color.rgb(0xB5, 0xB5, 0xBC)).apply { setPadding(0, px(8), 0, 0) })
            addView(View(this@RingingActivity), LinearLayout.LayoutParams(1, 0, 1f))
            addView(buttons)
        })
    }

    companion object {
        fun intent(context: Context, ring: JSONObject): Intent = Intent(context, RingingActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).putExtra("ring", ring.toString())
    }
}
