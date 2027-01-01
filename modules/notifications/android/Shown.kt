// For: dev.uxide.Notifications dev.uxide.Push dev.uxide.Badge dev.uxide.Buttons
// Shared by the native halves of ../mod.rs.
package dev.uxide

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.RemoteInput
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import org.json.JSONArray
import org.json.JSONObject

/** Notifications on the screen: those the app has planned, and those of a server. */
internal object Shown {
    /** Asks the user, unless they have answered before. */
    fun ask(call: Call, answered: (granted: Boolean) -> Unit) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return answered(true)
        val permission = Manifest.permission.POST_NOTIFICATIONS
        if (!Modules.lists(call.context, permission)) {
            return call.fail("add \"$permission\" to `permissions` under [android] in uxide.toml")
        }
        call.permissions(permission) { granted -> answered(granted) }
    }

    /** Under this name the user finds them in the settings. */
    fun channel(context: Context): String {
        val name = context.applicationInfo.loadLabel(context.packageManager)
        val channel = NotificationChannel("uxide", name, NotificationManager.IMPORTANCE_DEFAULT)
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        return channel.id
    }

    private fun notes(context: Context) = context.getSharedPreferences("uxide.badge", Context.MODE_PRIVATE)

    /** The number for the icon. Android has none of its own: a launcher adds up those of the notifications. */
    fun count(context: Context, count: Int) {
        notes(context).edit().putInt("count", count).apply()
        number(context, null)
    }

    /**
     * Gives the newest notification what is missing to the number of the app, since each of the others counts as one.
     * [coming] is the id of one that is about to be shown, and then the newest; its number is returned.
     */
    private fun number(context: Context, coming: String?): Int {
        val manager = context.getSystemService(NotificationManager::class.java)
        val count = notes(context).getInt("count", 0)
        // Without a number from the app all of them stay as they are.
        if (count == 0 && coming != null) return 0
        val others = manager.activeNotifications
            .filter { it.notification.channelId == "uxide" && (coming == null || it.tag != coming) }
            // The system makes one of its own that holds several together.
            .filter { it.notification.flags and Notification.FLAG_GROUP_SUMMARY == 0 }
            .sortedByDescending { it.notification.`when` }
        val left = maxOf(count - others.size + if (coming == null) 1 else 0, 1)
        for ((place, shown) in others.withIndex()) {
            val number = if (place == 0 && coming == null) left else 1
            if (maxOf(shown.notification.number, 1) == number) continue
            val same = Notification.Builder.recoverBuilder(context, shown.notification)
            manager.notify(shown.tag, shown.id, same.setNumber(number).setOnlyAlertOnce(true).build())
        }
        return left
    }

    /** What a press does: [ButtonReceiver] hears of it, which is only in an app with buttons. */
    private fun button(context: Context, id: String, link: String?, button: JSONObject): Notification.Action {
        val (name, label) = button.getString("id") to button.getString("label")
        val press = Intent().setClassName(context, "dev.uxide.ButtonReceiver")
            .putExtra("id", id).putExtra("button", name).putExtra("link", link)
        val isReply = button.getBoolean("is_reply")
        // Android writes the text of the user into it.
        val mutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or if (isReply) mutable else PendingIntent.FLAG_IMMUTABLE
        val pending = PendingIntent.getBroadcast(context, "$id\n$name".hashCode(), press, flags)
        val action = Notification.Action.Builder(null, label, pending)
        if (isReply) action.addRemoteInput(RemoteInput.Builder("text").setLabel(label).build())
        return action.build()
    }

    /** The [buttons] are JSON, as the Rust half writes them. */
    fun show(context: Context, id: String, title: String?, text: String?, link: String?, buttons: String? = null) {
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
        link?.let { open.data = Uri.parse(it) }
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val builder = Notification.Builder(context, channel(context))
            .setSmallIcon(context.resources.getIdentifier("uxide_notification", "drawable", context.packageName))
            .setContentTitle(title)
            .setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setContentIntent(PendingIntent.getActivity(context, id.hashCode(), open, flags))
            .setAutoCancel(true)
            .setNumber(number(context, id))
        val all = JSONArray(buttons ?: "[]")
        for (place in 0 until all.length()) builder.addAction(button(context, id, link, all.getJSONObject(place)))
        context.getSystemService(NotificationManager::class.java).notify(id, 0, builder.build())
    }
}
