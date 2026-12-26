// For: dev.uxide.Awake
package dev.uxide

import android.view.WindowManager

class Awake {
    fun keep(call: Call) {
        val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
        if (call.bool("on")) call.activity.window.addFlags(flag) else call.activity.window.clearFlags(flag)
        call.reply()
    }
}
