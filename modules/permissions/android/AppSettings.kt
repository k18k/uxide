// For: dev.uxide.AppSettings
package dev.uxide

import android.content.Intent
import android.net.Uri
import android.provider.Settings

class AppSettings {
    fun open(call: Call) {
        val page = Uri.parse("package:${call.activity.packageName}")
        call.activity.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, page))
        call.reply()
    }
}
