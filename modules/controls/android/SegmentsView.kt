// For: dev.uxide.SegmentsView
package dev.uxide

import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONObject

/** Android has it only in a library. */
class SegmentsView(context: Context) : LinearLayout(context) {
    init {
        val edge = context.points(2.0)
        setPadding(edge, edge, edge, edge)
    }

    fun setData(json: String) {
        val data = JSONObject(json)
        val (look, titles, picked) = Triple(Look(data), data.titles(), data.picked())
        background = shape(look.surface, 10.0)
        if (childCount != titles.size) {
            removeAllViews()
            for (index in titles.indices) addView(segment(index), LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
        }
        titles.forEachIndexed { index, title ->
            (getChildAt(index) as TextView).apply {
                text = title
                isSelected = index == picked
                setTextColor(if (isSelected) look.onAccent else look.text)
                background = if (isSelected) shape(look.accent, 8.0) else null
                isEnabled = !data.getBoolean("disabled")
            }
        }
        allow(data)
    }

    private fun shape(color: Int, radius: Double) = GradientDrawable().apply {
        setColor(color)
        cornerRadius = context.points(radius).toFloat()
    }

    private fun segment(index: Int) = object : TextView(context) {
        override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
            super.onInitializeAccessibilityNodeInfo(info)
            info.className = "android.widget.RadioButton"
            info.isCheckable = true
            info.isChecked = isSelected
        }
    }.apply {
        setTextSize(android.util.TypedValue.COMPLEX_UNIT_SP, 15f)
        gravity = Gravity.CENTER
        isSingleLine = true
        ellipsize = TextUtils.TruncateAt.END
        minimumHeight = context.points(44.0)
        val beside = context.points(6.0)
        setPadding(beside, 0, beside, 0)
        setOnClickListener { Bridge.emit(this@SegmentsView, "{\"picked\":$index}") }
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_YES
    }
}
