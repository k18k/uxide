// For: dev.uxide.Crashes
// A part of the native half of crates/uxide/src/release.rs.
package dev.uxide

import java.io.File
import org.json.JSONObject

/** Writes down exceptions of Kotlin and Java code that nobody handles. */
class Crashes {
    fun watch(call: Call) {
        val file = File(call.string("file"))
        val about = call.string("about")
        // Android's own, which ends the app, or that of another library.
        val before = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, exception ->
            try {
                val report = JSONObject(about)
                    .put("message", exception.stackTraceToString())
                    .put("ended", true)
                    .put("time", System.currentTimeMillis())
                file.writeText(report.toString())
            } catch (_: Exception) {
            }
            before?.uncaughtException(thread, exception)
        }
        call.reply()
    }
}
