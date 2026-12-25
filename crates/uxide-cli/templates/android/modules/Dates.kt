// For: dev.uxide.Dates
// The native half of crates/uxide/src/dates.rs.
package dev.uxide

import android.app.DatePickerDialog
import android.app.TimePickerDialog
import android.text.format.DateFormat
import java.util.Locale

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
    }

    fun pickTime(call: Call) {
        val (hour, minute) = call.string("start").split(":").map { it.toInt() }
        var answer: String? = null
        val picked = TimePickerDialog.OnTimeSetListener { _, h, m -> answer = String.format(Locale.US, "%02d:%02d", h, m) }
        val dialog = TimePickerDialog(call.activity, style, picked, hour, minute, DateFormat.is24HourFormat(call.activity))
        dialog.setOnDismissListener { call.reply(answer) }
        dialog.show()
    }
}
