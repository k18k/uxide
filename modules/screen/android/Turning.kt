// For: dev.uxide.Turning
package dev.uxide

import android.content.pm.ActivityInfo

class Turning {
    /** What the manifest says. */
    private var usual: Int? = null

    fun lock(call: Call) {
        val activity = call.activity
        val before = usual ?: activity.requestedOrientation.also { usual = it }
        activity.requestedOrientation = when (call.string("orientation")) {
            "Portrait" -> ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            "Landscape" -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            else -> before
        }
        call.reply()
    }
}
