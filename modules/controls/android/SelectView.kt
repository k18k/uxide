// For: dev.uxide.SelectView
package dev.uxide

import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.text.TextUtils
import android.view.Gravity
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.TextView
import org.json.JSONObject

class SelectView(context: Context) : TextView(context) {
    private var titles = emptyList<String>()
    private var picked: Int? = null
    private val arrow = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = context.points(2.0).toFloat()
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }

    init {
        usualText()
        isSingleLine = true
        ellipsize = TextUtils.TruncateAt.END
        gravity = Gravity.CENTER_VERTICAL or Gravity.START
        minimumHeight = context.points(48.0)
        setPaddingRelative(context.points(14.0), context.points(10.0), context.points(40.0), context.points(10.0))
        setOnClickListener {
            PopupList.show(this, titles.mapIndexed { index, title -> PopupList.Entry(title, index == picked) }) {
                Bridge.emit(this, "{\"picked\":$it}")
            }
        }
    }

    fun setData(json: String) {
        val data = JSONObject(json)
        val look = Look(data)
        titles = data.titles()
        picked = data.picked()
        text = picked?.let(titles::getOrNull) ?: data.getString("placeholder")
        setTextColor(if (picked == null) look.secondary else look.text)
        arrow.color = look.secondary
        background = GradientDrawable().apply {
            setColor(look.surface)
            setStroke(context.points(1.0), look.separator)
            cornerRadius = context.points(8.0).toFloat()
        }
        allow(data)
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        val half = context.points(5.0).toFloat()
        val middle = if (layoutDirection == LAYOUT_DIRECTION_RTL) context.points(22.0).toFloat() else (width - context.points(22.0)).toFloat()
        val (x, y) = middle + scrollX to height / 2f
        canvas.drawPath(Path().apply {
            moveTo(x - half, y - half / 2)
            lineTo(x, y + half / 2)
            lineTo(x + half, y - half / 2)
        }, arrow)
    }

    override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(info)
        info.className = "android.widget.Spinner"
    }
}
