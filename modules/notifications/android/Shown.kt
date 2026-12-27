// For: dev.uxide.Notifications dev.uxide.Push
// Shared by the native halves of ../mod.rs.
package dev.uxide

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.net.Uri
import android.os.Build

/** Notifications on the screen: those the app has planned, and those of a server. */
internal object Shown {
    /** Asks the user, unless they have answered before. */
    fun ask(call: Call, answered: (granted: Boolean) -> Unit) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return answered(true)
        val permission = Manifest.permission.POST_NOTIFICATIONS
        if (!Modules.lists(call.activity, permission)) {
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

    fun show(context: Context, id: String, title: String?, text: String?, link: String?) {
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
        link?.let { open.data = Uri.parse(it) }
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val notification = Notification.Builder(context, channel(context))
            .setSmallIcon(context.resources.getIdentifier("uxide_notification", "drawable", context.packageName))
            .setContentTitle(title)
            .setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setContentIntent(PendingIntent.getActivity(context, id.hashCode(), open, flags))
            .setAutoCancel(true)
            .build()
        context.getSystemService(NotificationManager::class.java).notify(id, 0, notification)
    }
}
