package com.example.kovardemo

import android.content.Context
import android.widget.SeekBar
import dev.kovar.Bridge

/**
 * The Android side of the app's `Slider` element. Kovar creates it by class
 * name, calls `setValue` when the signal changes, and receives what the user
 * picks through `Bridge.emit`. The value is the position from 0 to 1.
 */
class Slider(context: Context) : SeekBar(context) {
    init {
        max = 10_000
        setOnSeekBarChangeListener(object : OnSeekBarChangeListener {
            override fun onProgressChanged(bar: SeekBar, progress: Int, fromUser: Boolean) {
                if (fromUser) Bridge.emit(this@Slider, progress / 10_000.0)
            }

            override fun onStartTrackingTouch(bar: SeekBar) {}
            override fun onStopTrackingTouch(bar: SeekBar) {}
        })
    }

    fun setValue(value: Double) {
        progress = (value * 10_000).toInt()
    }
}
