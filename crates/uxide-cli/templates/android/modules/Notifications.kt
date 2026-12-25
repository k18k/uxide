// For: dev.uxide.Notifications
// The native half of crates/uxide/src/device.rs.
package dev.uxide

import android.Manifest
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.SystemClock

/** Notifications the app plans itself. */
class Notifications {
    fun ask(call: Call) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return call.reply(true)
        val permission = Manifest.permission.POST_NOTIFICATIONS
        if (!Modules.lists(call.activity, permission)) {
            return call.fail("add \"$permission\" to `permissions` under [android] in uxide.toml")
        }
        call.permissions(permission) { granted -> call.reply(granted) }
    }

    private fun later(context: Context, id: String, intent: Intent, flags: Int): PendingIntent? =
        PendingIntent.getBroadcast(context, id.hashCode(), intent, flags or PendingIntent.FLAG_IMMUTABLE)

    fun show(call: Call) {
        val context = call.activity.applicationContext
        val id = call.string("id")
        val intent = Intent(context, NotificationReceiver::class.java)
            .putExtra("id", id)
            .putExtra("title", call.string("title"))
            .putExtra("text", call.string("text"))
        if (!call.arguments.isNull("link")) intent.putExtra("link", call.string("link"))
        val seconds = call.long("seconds")
        if (seconds <= 0) {
            NotificationReceiver.show(context, intent)
        } else {
            val alarms = context.getSystemService(AlarmManager::class.java)
            val time = SystemClock.elapsedRealtime() + seconds * 1000
            // Not to the second: exact alarms need a permission of their own.
            alarms.setAndAllowWhileIdle(
                AlarmManager.ELAPSED_REALTIME_WAKEUP, time, later(context, id, intent, PendingIntent.FLAG_UPDATE_CURRENT)!!,
            )
        }
        call.reply()
    }

    fun cancel(call: Call) {
        val context = call.activity.applicationContext
        val id = call.string("id")
        later(context, id, Intent(context, NotificationReceiver::class.java), PendingIntent.FLAG_NO_CREATE)?.let {
            context.getSystemService(AlarmManager::class.java).cancel(it)
            it.cancel()
        }
        context.getSystemService(NotificationManager::class.java).cancel(id, 0)
        call.reply()
    }
}

/** Shows a notification when its time has come. */
class NotificationReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = show(context, intent)

    companion object {
        fun show(context: Context, content: Intent) {
            val manager = context.getSystemService(NotificationManager::class.java)
            val name = context.applicationInfo.loadLabel(context.packageManager)
            manager.createNotificationChannel(NotificationChannel("uxide", name, NotificationManager.IMPORTANCE_DEFAULT))
            val id = content.getStringExtra("id") ?: ""
            val open = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
            content.getStringExtra("link")?.let { open.data = Uri.parse(it) }
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            val notification = Notification.Builder(context, "uxide")
                .setSmallIcon(context.resources.getIdentifier("uxide_notification", "drawable", context.packageName))
                .setContentTitle(content.getStringExtra("title"))
                .setContentText(content.getStringExtra("text"))
                .setStyle(Notification.BigTextStyle().bigText(content.getStringExtra("text")))
                .setContentIntent(PendingIntent.getActivity(context, id.hashCode(), open, flags))
                .setAutoCancel(true)
                .build()
            manager.notify(id, 0, notification)
        }
    }
}
