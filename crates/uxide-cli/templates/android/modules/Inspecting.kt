// For: dev.uxide.Inspecting
// A part of the native half of crates/uxide/src/inspect.rs, for debug builds.
package dev.uxide

import android.annotation.SuppressLint
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.inspector.WindowInspector
import android.widget.FrameLayout

class Inspecting {
    /** The window on top: the screen, or a sheet over it. */
    private fun top(call: Call): ViewGroup {
        val windows = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) WindowInspector.getGlobalWindowViews() else listOf()
        return windows.lastOrNull { it is ViewGroup && it.isShown } as? ViewGroup ?: call.activity.window.decorView as ViewGroup
    }

    @SuppressLint("ClickableViewAccessibility")
    fun pick(call: Call) {
        val window = top(call)
        // Lies over everything and takes one touch.
        val glass = View(window.context)
        glass.setBackgroundColor(Color.argb(40, 0, 122, 255))
        glass.setOnTouchListener { _, event ->
            if (event.action == MotionEvent.ACTION_UP) {
                window.removeView(glass)
                val (x, y) = event.rawX to event.rawY
                val place = IntArray(2)
                val found = Bridge.elements().filter { (_, view) ->
                    view.getLocationOnScreen(place)
                    view.rootView === window && view.isShown &&
                        x >= place[0] && y >= place[1] && x < place[0] + view.width && y < place[1] + view.height
                }
                // Of two that are the same size the later one is inside.
                val sorted = found.entries.sortedWith(compareBy({ it.value.width.toLong() * it.value.height }, { it.key }))
                sorted.firstOrNull()?.let { show(it.value) }
                call.reply(sorted.map { it.key })
            }
            true
        }
        window.addView(glass, FrameLayout.LayoutParams(-1, -1))
    }

    private fun show(view: View) {
        val frame = GradientDrawable().apply {
            setStroke((2 * view.resources.displayMetrics.density).toInt(), Color.rgb(255, 45, 85))
            setBounds(0, 0, view.width, view.height)
        }
        view.overlay.add(frame)
        view.postDelayed({ view.overlay.remove(frame) }, 1400)
    }

    fun mark(call: Call) {
        Bridge.element(call.long("id"))?.let(::show)
        call.reply()
    }
}
