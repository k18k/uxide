// For: dev.uxide.Formats
// The native half of ../mod.rs.
package dev.uxide

import android.icu.number.Notation
import android.icu.number.NumberFormatter
import android.icu.number.Precision
import android.icu.text.CompactDecimalFormat
import android.icu.text.DateFormat
import android.icu.text.NumberFormat
import android.icu.text.RelativeDateTimeFormatter
import android.icu.text.RelativeDateTimeFormatter.AbsoluteUnit
import android.icu.text.RelativeDateTimeFormatter.Direction
import android.icu.text.RelativeDateTimeFormatter.RelativeUnit
import android.icu.text.SimpleDateFormat
import android.icu.util.Currency
import android.icu.util.TimeZone
import android.icu.util.ULocale
import android.os.Build
import java.util.Date
import java.util.Locale
import org.json.JSONObject

class Formats {
    /** Making one takes long, and a list needs the same for every row. */
    private val numbers = HashMap<String, NumberFormat>()
    private val dates = HashMap<String, DateFormat>()

    fun write(call: Call) {
        val what = call.arguments.getJSONObject("what")
        val locale = ULocale.forLanguageTag(what.getString("locale"))
        call.reply(
            when (what.getString("kind")) {
                "date" -> date(what, locale)
                "time" -> time(call, what, locale)
                "ago" -> ago(what.getInt("value"), what.getString("unit"), locale)
                "compact" -> compact(what.getDouble("value"), what.optString("currency"), locale)
                else -> number(what, locale)
            },
        )
    }

    private fun number(what: JSONObject, locale: ULocale): String {
        val (kind, currency, places) = Triple(what.getString("kind"), what.optString("currency"), what.optInt("places", -1))
        val format = numbers.getOrPut("$kind $locale $currency $places") {
            when (kind) {
                "percent" -> NumberFormat.getPercentInstance(locale)
                "currency" -> NumberFormat.getCurrencyInstance(locale).also { it.currency = Currency.getInstance(currency) }
                else -> NumberFormat.getNumberInstance(locale).also {
                    it.maximumFractionDigits = if (places < 0) 3 else places
                    it.minimumFractionDigits = if (places < 0) 0 else places
                }
            }
        }
        return format.format(what.getDouble("value"))
    }

    private fun compact(value: Double, currency: String, locale: ULocale): String {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val format = NumberFormatter.withLocale(locale).notation(Notation.compactShort())
            if (currency.isEmpty()) return format.format(value).toString()
            return format.unit(Currency.getInstance(currency)).precision(Precision.maxSignificantDigits(3)).format(value).toString()
        }
        val short = CompactDecimalFormat.getInstance(locale, CompactDecimalFormat.CompactStyle.SHORT).format(value)
        return if (currency.isEmpty()) short else "$short ${Currency.getInstance(currency).getSymbol(locale)}"
    }

    private fun ago(value: Int, unit: String, locale: ULocale): String {
        val format = RelativeDateTimeFormatter.getInstance(locale)
        // "Yesterday" and "now", but "1 week ago": the last week is another one.
        val named = when {
            unit == "second" && value == 0 -> format.format(Direction.PLAIN, AbsoluteUnit.NOW)
            unit != "day" -> null
            value == -2 -> format.format(Direction.LAST_2, AbsoluteUnit.DAY)
            value == -1 -> format.format(Direction.LAST, AbsoluteUnit.DAY)
            value == 0 -> format.format(Direction.THIS, AbsoluteUnit.DAY)
            value == 1 -> format.format(Direction.NEXT, AbsoluteUnit.DAY)
            value == 2 -> format.format(Direction.NEXT_2, AbsoluteUnit.DAY)
            else -> null
        }
        if (!named.isNullOrEmpty()) return named
        val units = mapOf(
            "second" to RelativeUnit.SECONDS, "minute" to RelativeUnit.MINUTES, "hour" to RelativeUnit.HOURS,
            "day" to RelativeUnit.DAYS, "week" to RelativeUnit.WEEKS, "month" to RelativeUnit.MONTHS,
        )
        val direction = if (value < 0) Direction.LAST else Direction.NEXT
        return format.format(Math.abs(value).toDouble(), direction, units[unit] ?: RelativeUnit.YEARS)
    }

    private fun read(text: String, pattern: String): Date =
        SimpleDateFormat(pattern, Locale.US).also { it.timeZone = TimeZone.GMT_ZONE }.parse(text)

    private fun date(what: JSONObject, locale: ULocale): String {
        val fields = what.getString("fields")
        val format = dates.getOrPut("$locale $fields") {
            val format = if (fields == "short") DateFormat.getDateInstance(DateFormat.SHORT, locale)
            else DateFormat.getInstanceForSkeleton(fields, locale)
            format.also { it.timeZone = TimeZone.GMT_ZONE }
        }
        return format.format(read(what.getString("date"), "yyyy-MM-dd"))
    }

    private fun time(call: Call, what: JSONObject, locale: ULocale): String {
        // The user chooses between 12 and 24 hours in the settings.
        val fields = if (android.text.format.DateFormat.is24HourFormat(call.activity)) "Hm" else "hm"
        val format = dates.getOrPut("$locale $fields") {
            DateFormat.getInstanceForSkeleton(fields, locale).also { it.timeZone = TimeZone.GMT_ZONE }
        }
        return format.format(read(what.getString("time"), "HH:mm"))
    }
}
