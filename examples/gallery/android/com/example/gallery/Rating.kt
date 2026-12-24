package com.example.gallery

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Color
import android.widget.FrameLayout
import android.widget.RatingBar
import dev.uxide.Bridge

/**
 * Five stars to tap: Android's own RatingBar. Uxide creates it by name,
 * calls `setValue` when the signal changes and hears about taps through
 * `Bridge.emit`.
 */
class Rating(context: Context) : FrameLayout(context) {
    private val stars = RatingBar(context).apply {
        numStars = 5
        stepSize = 1f
        progressTintList = ColorStateList.valueOf(Color.rgb(245, 197, 66))
        progressBackgroundTintList = ColorStateList.valueOf(Color.rgb(120, 113, 108))
        setOnRatingBarChangeListener { _, rating, fromUser ->
            if (fromUser) Bridge.emit(this@Rating, rating.toDouble())
        }
    }

    init {
        addView(stars, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
    }

    fun setValue(value: Double) {
        stars.rating = value.toFloat()
    }
}
