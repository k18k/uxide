package modules

import android.annotation.SuppressLint
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.MotionEvent
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.TextView
import dev.uxide.Call
import kotlin.math.abs

/** A small button at the edge of the screen, over the app. It can be moved out of the way. */
class Handle {
    @SuppressLint("ClickableViewAccessibility", "SetTextI18n")
    fun show(call: Call) {
        val activity = call.activity
        val size = (40 * activity.resources.displayMetrics.density).toInt()
        val button = TextView(activity).apply {
            text = "✕"
            contentDescription = "Leave the preview"
            gravity = Gravity.CENTER
            setTextColor(Color.WHITE)
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(Color.argb(115, 0, 0, 0))
            }
            elevation = size.toFloat()
            setOnClickListener { call.reply() }
        }
        val slop = ViewConfiguration.get(activity).scaledTouchSlop
        var from = floatArrayOf(0f, 0f, 0f, 0f)
        var isMoving = false
        button.setOnTouchListener { view, event ->
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    from = floatArrayOf(event.rawX, event.rawY, view.translationX, view.translationY)
                    isMoving = false
                }
                MotionEvent.ACTION_MOVE -> {
                    val (x, y) = Pair(event.rawX - from[0], event.rawY - from[1])
                    isMoving = isMoving || abs(x) > slop || abs(y) > slop
                    if (isMoving) {
                        view.translationX = from[2] + x
                        view.translationY = from[3] + y
                    }
                }
                MotionEvent.ACTION_UP -> if (!isMoving) view.performClick()
            }
            true
        }
        val place = FrameLayout.LayoutParams(size, size, Gravity.END or Gravity.CENTER_VERTICAL)
        (activity.window.decorView as ViewGroup).addView(button, place)
        call.onCancel { (button.parent as? ViewGroup)?.removeView(button) }
    }
}
