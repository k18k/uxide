// For: dev.uxide.Access
// The native half of crates/uxide/src/permissions.rs.
package dev.uxide

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build

/** What the user has allowed the app. */
class Access {
    fun access(call: Call) {
        val listed = call.arguments.getJSONArray("permissions")
        // Older systems have no permission for these, and allow them.
        val names = (0 until listed.length()).map(listed::getString).mapNotNull {
            when {
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU -> it
                it == "android.permission.POST_NOTIFICATIONS" -> null
                it == "android.permission.READ_MEDIA_IMAGES" -> "android.permission.READ_EXTERNAL_STORAGE"
                else -> it
            }
        }
        if (!call.bool("ask") || names.isEmpty()) return call.reply(status(call, names))
        asked(call).edit().putBoolean(names[0], true).apply()
        call.permissions(*names.toTypedArray()) { call.reply(status(call, names)) }
    }

    private fun asked(call: Call) = call.activity.getSharedPreferences("uxide.asked", Context.MODE_PRIVATE)

    private fun status(call: Call, names: List<String>): String = when {
        // For the place, a rough one is an answer too.
        names.isEmpty() || names.any { call.activity.checkSelfPermission(it) == PackageManager.PERMISSION_GRANTED } -> "granted"
        // Android does not tell a "no" from a question that was never asked.
        asked(call).getBoolean(names[0], false) -> "denied"
        else -> "notAsked"
    }
}
