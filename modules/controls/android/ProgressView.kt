// For: dev.uxide.ProgressView
package dev.uxide

import android.content.Context
import android.widget.ProgressBar
import org.json.JSONObject
import kotlin.math.roundToInt

class ProgressView(context: Context) : ProgressBar(context, null, android.R.attr.progressBarStyleHorizontal) {
    init {
        max = 1000
    }

    fun setData(json: String) {
        val data = JSONObject(json)
        val look = Look(data)
        isIndeterminate = data.isNull("value")
        if (!isIndeterminate) setProgress((data.getDouble("value") * max).roundToInt(), isShown)
        progressTintList = look.accents()
        indeterminateTintList = look.accents()
        progressBackgroundTintList = look.track()
    }
}
