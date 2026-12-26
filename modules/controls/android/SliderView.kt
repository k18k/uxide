// For: dev.uxide.SliderView
package dev.uxide

import android.content.Context
import android.widget.SeekBar
import org.json.JSONObject
import kotlin.math.roundToInt

class SliderView(context: Context) : SeekBar(context), SeekBar.OnSeekBarChangeListener {
    private var least = 0.0
    private var most = 1.0
    private var isMoving = false

    init {
        val space = context.points(12.0)
        setPadding(context.points(16.0), space, context.points(16.0), space)
        setOnSeekBarChangeListener(this)
    }

    fun setData(json: String) {
        val data = JSONObject(json)
        val step = data.getDouble("step")
        least = data.getDouble("min")
        most = data.getDouble("max")
        // It counts in whole numbers.
        max = if (step > 0) ((most - least) / step).roundToInt().coerceAtLeast(1) else 1000
        val look = Look(data)
        progressTintList = look.accents()
        thumbTintList = look.accents()
        progressBackgroundTintList = look.track()
        allow(data)
        if (!isMoving) progress = if (most > least) ((data.getDouble("value") - least) / (most - least) * max).roundToInt() else 0
    }

    private fun tell(name: String) = Bridge.emit(this, "{\"$name\":${least + (most - least) * progress / max}}")

    override fun onProgressChanged(bar: SeekBar, progress: Int, byUser: Boolean) {
        // With a keyboard or a screen reader nobody lets go.
        if (byUser) tell(if (isMoving) "value" else "released")
    }

    override fun onStartTrackingTouch(bar: SeekBar) {
        isMoving = true
        // A list around it would scroll.
        parent?.requestDisallowInterceptTouchEvent(true)
    }

    override fun onStopTrackingTouch(bar: SeekBar) {
        isMoving = false
        tell("released")
    }
}
