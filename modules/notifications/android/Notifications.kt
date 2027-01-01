// For: dev.uxide.Notifications dev.uxide.Buttons
// The native half of ../mod.rs.
package dev.uxide

import android.app.AlarmManager
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.SystemClock
import org.json.JSONObject

/** Notifications the app plans itself. */
class Notifications {
    fun ask(call: Call) = Shown.ask(call) { granted -> call.reply(granted) }

    fun show(call: Call) {
        val link = if (call.arguments.isNull("link")) null else call.string("link")
        show(call.context, call.string("id"), call.string("title"), call.string("text"), link, call.long("seconds"), null)
        call.reply()
    }

    fun cancel(call: Call) {
        val context = call.context
        val id = call.string("id")
        Planned.stop(context, id)
        context.getSystemService(NotificationManager::class.java).cancel(id, 0)
        call.reply()
    }

    internal companion object {
        /** At once, or in so many [seconds]. The [buttons] are JSON. */
        fun show(context: Context, id: String, title: String, text: String, link: String?, seconds: Long, buttons: String?) {
            val intent = Intent(context, NotificationReceiver::class.java)
                .putExtra("id", id).putExtra("title", title).putExtra("text", text)
            link?.let { intent.putExtra("link", it) }
            buttons?.let { intent.putExtra("buttons", it) }
            if (seconds <= 0) {
                Planned.forget(context, id)
                NotificationReceiver.show(context, intent)
            } else {
                Planned.keep(context, id, intent, System.currentTimeMillis() + seconds * 1000)
                Planned.start(context, id, intent, seconds * 1000)
            }
        }
    }
}

/** Notifications for later. The system forgets its alarms when the phone restarts, so they are written down too. */
private object Planned {
    private val parts = listOf("title", "text", "link", "buttons")

    private fun list(context: Context) = context.getSharedPreferences("uxide.notifications", Context.MODE_PRIVATE)

    private fun alarm(context: Context, id: String, intent: Intent, flags: Int): PendingIntent? =
        PendingIntent.getBroadcast(context, id.hashCode(), intent, flags or PendingIntent.FLAG_IMMUTABLE)

    fun keep(context: Context, id: String, intent: Intent, time: Long) {
        val note = JSONObject().put("time", time)
        for (name in parts) intent.getStringExtra(name)?.let { note.put(name, it) }
        list(context).edit().putString(id, note.toString()).apply()
    }

    fun forget(context: Context, id: String) = list(context).edit().remove(id).apply()

    fun start(context: Context, id: String, intent: Intent, milliseconds: Long) {
        // Not to the second: exact alarms need a permission of their own.
        context.getSystemService(AlarmManager::class.java).setAndAllowWhileIdle(
            AlarmManager.ELAPSED_REALTIME_WAKEUP,
            SystemClock.elapsedRealtime() + milliseconds,
            alarm(context, id, intent, PendingIntent.FLAG_UPDATE_CURRENT)!!,
        )
    }

    fun stop(context: Context, id: String) {
        forget(context, id)
        alarm(context, id, Intent(context, NotificationReceiver::class.java), PendingIntent.FLAG_NO_CREATE)?.let {
            context.getSystemService(AlarmManager::class.java).cancel(it)
            it.cancel()
        }
    }

    /** After a restart. What was due while the phone was off is shown at once. */
    fun startAgain(context: Context) {
        for ((id, note) in list(context).all) {
            val content = JSONObject(note as? String ?: continue)
            val intent = Intent(context, NotificationReceiver::class.java).putExtra("id", id)
            for (name in parts) if (content.has(name)) intent.putExtra(name, content.getString(name))
            start(context, id, intent, maxOf(0, content.getLong("time") - System.currentTimeMillis()))
        }
    }
}

/** Shows a notification when its time has come. */
class NotificationReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == Intent.ACTION_BOOT_COMPLETED) return Planned.startAgain(context)
        intent.getStringExtra("id")?.let { Planned.forget(context, it) }
        show(context, intent)
    }

    companion object {
        fun show(context: Context, content: Intent) {
            fun text(name: String) = content.getStringExtra(name)
            Shown.show(context, text("id") ?: "", text("title"), text("text"), text("link"), text("buttons"))
        }
    }
}
