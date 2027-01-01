// For: dev.uxide.Buttons dev.uxide.Pressing
// The native half of `Notification` with buttons, and of `Notifications::on_button`, in ../mod.rs.
package dev.uxide

import android.app.Notification
import android.app.NotificationManager
import android.app.RemoteInput
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import org.json.JSONObject

class Buttons {
    fun show(call: Call) {
        val notification = call.arguments.getJSONObject("notification")
        Notifications.show(
            call.context, notification.getString("id"), notification.getString("title"), notification.getString("text"),
            notification.getString("link").ifEmpty { null }, notification.getLong("seconds"),
            notification.getJSONArray("buttons").toString(),
        )
        call.reply()
    }
}

class Pressing {
    /** Only there for the name: an app that calls it has this file. */
    fun ready(call: Call) = call.reply()
}

/** Somebody has pressed a button. [Shown] finds it by its name. */
class ButtonReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext
        val id = intent.getStringExtra("id") ?: return
        val text = RemoteInput.getResultsFromIntent(intent)?.getCharSequence("text")?.toString() ?: ""
        val pressed = JSONObject().put("id", id).put("button", intent.getStringExtra("button"))
            .put("text", text).put("link", intent.getStringExtra("link") ?: "")
        val pending = goAsync()
        // First, as on iOS: the app may show another one with the same id, such as "Not sent".
        takeAway(app, id, text.isNotEmpty()) {
            Bridge.wakeFor(app, "button", pressed) { pending.finish() }
        }
    }

    private fun takeAway(context: Context, id: String, hasText: Boolean, then: () -> Unit) {
        val manager = context.getSystemService(NotificationManager::class.java)
        val shown = manager.activeNotifications.find { it.tag == id && it.id == 0 }
        if (!hasText || shown == null) {
            manager.cancel(id, 0)
            return then()
        }
        // After a text Android keeps it until the app shows what has become of that, and takes a moment for it.
        val answered = Notification.Builder.recoverBuilder(context, shown.notification).setOnlyAlertOnce(true)
        manager.notify(id, 0, answered.setActions().build())
        Handler(Looper.getMainLooper()).postDelayed({
            manager.cancel(id, 0)
            then()
        }, 300)
    }
}
