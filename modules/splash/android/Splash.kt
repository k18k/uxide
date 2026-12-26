// For: dev.uxide.Splash
package dev.uxide

import android.app.Activity
import android.view.ViewTreeObserver

/** The splash screen of the system stays until the app has drawn something, so this holds that back. */
class Splash {
    fun keep(call: Call) {
        call.reply()
        if (held == null) held = Hold(call.activity)
    }

    fun hide(call: Call) {
        call.reply()
        held?.end()
        held = null
    }

    private class Hold(activity: Activity) : ViewTreeObserver.OnPreDrawListener {
        private val window = activity.window.decorView

        init { window.viewTreeObserver.addOnPreDrawListener(this) }

        override fun onPreDraw() = false

        fun end() {
            window.viewTreeObserver.removeOnPreDrawListener(this)
            window.invalidate()
        }
    }

    private companion object {
        private var held: Hold? = null
    }
}
