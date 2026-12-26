// For: dev.uxide.RadioGroupView
package dev.uxide

import android.content.Context
import android.widget.RadioButton
import android.widget.RadioGroup
import org.json.JSONObject

class RadioGroupView(context: Context) : RadioGroup(context) {
    fun setData(json: String) {
        val data = JSONObject(json)
        val (look, titles, picked) = Triple(Look(data), data.titles(), data.picked())
        if (childCount != titles.size) {
            removeAllViews()
            for (index in titles.indices) addView(button(index), LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }
        titles.forEachIndexed { index, title ->
            (getChildAt(index) as RadioButton).apply {
                text = title
                setTextColor(look.text)
                buttonTintList = look.switched()
                isEnabled = !data.getBoolean("disabled")
            }
        }
        if (picked == null) clearCheck() else check(getChildAt(picked).id)
        allow(data)
    }

    private fun button(index: Int) = RadioButton(context).apply {
        id = generateViewId()
        usualText()
        minimumHeight = context.points(48.0)
        setPaddingRelative(context.points(8.0), 0, 0, 0)
        setOnClickListener { Bridge.emit(this@RadioGroupView, "{\"picked\":$index}") }
    }
}
