package dev.uxide.kitchensink

import android.content.Context
import android.widget.NumberPicker
import dev.uxide.Bridge

/** A number from 0 to 5. Uxide calls `setValue` when the signal changes, and hears of taps through `Bridge.emit`. */
class Steps(context: Context) : NumberPicker(context) {
    init {
        minValue = 0
        maxValue = 5
        setOnValueChangedListener { _, _, new -> Bridge.emit(this, new.toDouble()) }
    }

    fun setValue(value: Double) {
        super.setValue(value.toInt())
    }
}
