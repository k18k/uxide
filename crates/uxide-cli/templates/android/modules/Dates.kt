// For: dev.uxide.Dates
// The native half of crates/uxide/src/dates.rs.
package dev.uxide

import android.app.DatePickerDialog
import android.app.Dialog
import android.app.TimePickerDialog
import android.graphics.Color
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.Paint
import android.text.format.DateFormat
import android.view.View
import java.util.Locale
import kotlin.math.abs

/** The calendar and the clock of the system. */
class Dates {
    private val style
        get() = if (Bridge.dark) android.R.style.Theme_Material_Dialog_Alert else android.R.style.Theme_Material_Light_Dialog_Alert

    fun pickDate(call: Call) {
        val (year, month, day) = call.string("start").split("-").map { it.toInt() }
        var answer: String? = null
        val picked = DatePickerDialog.OnDateSetListener { _, y, m, d ->
            answer = String.format(Locale.US, "%04d-%02d-%02d", y, m + 1, d)
        }
        val dialog = DatePickerDialog(call.activity, style, picked, year, month - 1, day)
        // However it is closed, there is an answer.
        dialog.setOnDismissListener { call.reply(answer) }
        dialog.show()
        dress(dialog)
    }

    fun pickTime(call: Call) {
        val (hour, minute) = call.string("start").split(":").map { it.toInt() }
        var answer: String? = null
        val picked = TimePickerDialog.OnTimeSetListener { _, h, m -> answer = String.format(Locale.US, "%02d:%02d", h, m) }
        val dialog = TimePickerDialog(call.activity, style, picked, hour, minute, DateFormat.is24HourFormat(call.activity))
        dialog.setOnDismissListener { call.reply(answer) }
        dialog.show()
        dress(dialog)
    }

    /**
     * Gives a picker the accent of the app. It takes its colors from the theme
     * of the system, which cannot be told one at run time. So this turns the
     * colors on the screen: the accent of the theme becomes that of the app,
     * and everything from black to white stays.
     */
    private fun dress(dialog: Dialog) {
        val attributes = dialog.context.theme.obtainStyledAttributes(intArrayOf(android.R.attr.colorAccent))
        val usual = attributes.getColor(0, Color.CYAN)
        attributes.recycle()
        val turn = turn(usual, Bridge.palette.accent) ?: return
        val paint = Paint().apply { colorFilter = ColorMatrixColorFilter(turn) }
        dialog.window?.decorView?.setLayerType(View.LAYER_TYPE_HARDWARE, paint)
    }

    /** A matrix that makes one color another and keeps the greys; null if the first is a grey. */
    private fun turn(from: Int, to: Int): ColorMatrix? {
        // Three colors that say all: white, the color, and one across from both.
        fun base(color: Int): Array<FloatArray> {
            val (r, g, b) = floatArrayOf(Color.red(color) / 255f, Color.green(color) / 255f, Color.blue(color) / 255f)
            return arrayOf(floatArrayOf(1f, r, g - b), floatArrayOf(1f, g, b - r), floatArrayOf(1f, b, r - g))
        }
        val (a, b, c) = base(from)
        val whole = a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
        if (abs(whole) < 0.001f) return null
        val back = arrayOf(
            floatArrayOf(b[1] * c[2] - b[2] * c[1], a[2] * c[1] - a[1] * c[2], a[1] * b[2] - a[2] * b[1]),
            floatArrayOf(b[2] * c[0] - b[0] * c[2], a[0] * c[2] - a[2] * c[0], a[2] * b[0] - a[0] * b[2]),
            floatArrayOf(b[0] * c[1] - b[1] * c[0], a[1] * c[0] - a[0] * c[1], a[0] * b[1] - a[1] * b[0]),
        )
        val there = base(to)
        val rows = there.map { row -> FloatArray(3) { column -> (0..2).sumOf { (row[it] * back[it][column] / whole).toDouble() }.toFloat() } }
        return ColorMatrix(rows.flatMap { it.toList() + listOf(0f, 0f) }.toFloatArray() + floatArrayOf(0f, 0f, 0f, 1f, 0f))
    }
}
