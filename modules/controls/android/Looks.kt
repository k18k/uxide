// For: dev.uxide.SliderView dev.uxide.SelectView dev.uxide.SegmentsView dev.uxide.RadioGroupView dev.uxide.CheckboxView dev.uxide.ProgressView
package dev.uxide

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Color
import android.util.TypedValue
import android.view.View
import android.widget.TextView
import org.json.JSONObject

/** The colors of the theme for a control, as Rust sends them with its data. */
internal class Look(data: JSONObject) {
    private val colors = data.getJSONObject("colors")
    val accent = color("accent")
    val onAccent = color("onAccent")
    val text = color("text")
    val secondary = color("secondary")
    val surface = color("surface")
    val separator = color("separator")

    private fun color(name: String) = colors.getLong(name).toInt()

    /** For something that is on or off: the box of a checkbox. */
    fun switched() = ColorStateList(arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()), intArrayOf(accent, secondary))

    fun track() = ColorStateList.valueOf(faded(secondary, 0.35))
    fun accents() = ColorStateList.valueOf(accent)

    private fun faded(color: Int, by: Double) =
        Color.argb((Color.alpha(color) * by).toInt(), Color.red(color), Color.green(color), Color.blue(color))
}

internal fun Context.points(points: Double) = (points * resources.displayMetrics.density).toInt()

internal fun TextView.usualText() = setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)

/** Whether it can be used now, also to the eye. */
internal fun View.allow(data: JSONObject) {
    isEnabled = !data.getBoolean("disabled")
    alpha = if (isEnabled) 1f else 0.4f
}

internal fun JSONObject.titles() = getJSONArray("titles").let { all -> List(all.length()) { all.getString(it) } }

/** The position of what is chosen, or null. */
internal fun JSONObject.picked() = if (isNull("picked")) null else getInt("picked")
