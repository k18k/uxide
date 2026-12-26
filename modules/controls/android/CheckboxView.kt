// For: dev.uxide.CheckboxView
package dev.uxide

import android.content.Context
import android.widget.CheckBox
import org.json.JSONObject

class CheckboxView(context: Context) : CheckBox(context) {
    init {
        usualText()
        minimumHeight = context.points(48.0)
        setPaddingRelative(context.points(8.0), 0, 0, 0)
        setOnClickListener { Bridge.emit(this, "{\"checked\":$isChecked}") }
    }

    fun setData(json: String) {
        val data = JSONObject(json)
        val look = Look(data)
        text = data.getString("title")
        isChecked = data.getBoolean("checked")
        setTextColor(look.text)
        buttonTintList = look.switched()
        allow(data)
    }
}
