// For: dev.uxide.Transfers
// The native half of crates/uxide/src/network.rs.
package dev.uxide

import android.net.Uri
import android.os.SystemClock
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import org.json.JSONObject

/** Downloads into a file and uploads from one, without holding it in memory. */
class Transfers {
    private class Cancelled : Exception()

    private fun run(call: Call, work: (HttpURLConnection, stopped: () -> Boolean) -> Map<String, Any?>) {
        val connection = try {
            URL(call.string("url")).openConnection() as HttpURLConnection
        } catch (_: Exception) {
            return call.reply(mapOf("error" to "Not a valid address: ${call.string("url")}"))
        }
        val isStopped = AtomicBoolean()
        call.onCancel { isStopped.set(true) }
        Thread {
            val answer = try {
                connection.requestMethod = call.string("method")
                // The cache is for pictures.
                connection.useCaches = false
                connection.connectTimeout = 30_000
                connection.readTimeout = 60_000
                val headers = call.arguments.getJSONArray("headers")
                for (index in 0 until headers.length()) {
                    headers.getJSONArray(index).let { connection.setRequestProperty(it.getString(0), it.getString(1)) }
                }
                work(connection, isStopped::get)
            } catch (_: Cancelled) {
                null
            } catch (error: Exception) {
                mapOf("error" to (error.message ?: error.toString()))
            } finally {
                connection.disconnect()
            }
            if (answer != null && !isStopped.get()) call.reply(answer)
        }.start()
    }

    /** Tells how far it is, ten times a second, which is enough for a progress bar. */
    private class Report(private val call: Call, private val total: Long, private val stopped: () -> Boolean) {
        private var bytes = 0L
        private var last = 0L

        fun add(count: Int) {
            if (stopped()) throw Cancelled()
            bytes += count
            val now = SystemClock.elapsedRealtime()
            if (now - last < 100 && bytes != total) return
            last = now
            call.reply(mapOf("bytes" to bytes, "total" to if (total > 0) total else null))
        }
    }

    fun download(call: Call) = run(call) { connection, stopped ->
        val status = connection.responseCode
        if (status !in 200..299) return@run mapOf("status" to status, "body" to "")
        val folder = File(call.activity.cacheDir, "uxide/${UUID.randomUUID()}").apply { mkdirs() }
        val file = File(folder, call.string("name"))
        try {
            val report = Report(call, connection.contentLengthLong, stopped)
            connection.inputStream.use { input -> file.outputStream().use { copy(input, it, report) } }
        } catch (error: Exception) {
            folder.deleteRecursively()
            throw error
        }
        val answer = JSONObject()
            .put("url", Uri.fromFile(file).toString())
            .put("name", file.name)
            .put("mime", connection.contentType?.substringBefore(';')?.trim() ?: "")
            .put("size", file.length())
        mapOf("file" to answer)
    }

    fun upload(call: Call) = run(call) { connection, stopped ->
        val source = Uri.parse(call.string("file"))
        val file = File(source.path ?: "")
        if (source.scheme != "file" || !file.isFile) return@run mapOf("error" to "The file is not there any more")
        connection.doOutput = true
        connection.setFixedLengthStreamingMode(file.length())
        val report = Report(call, file.length(), stopped)
        file.inputStream().use { input -> connection.outputStream.use { copy(input, it, report) } }
        val status = connection.responseCode
        val body = (if (status < 400) connection.inputStream else connection.errorStream)?.use { it.readBytes() }
        val headers = connection.headerFields.entries.filter { it.key != null }.flatMap { (name, values) -> values.map { listOf(name, it) } }
        mapOf("status" to status, "body" to String(body ?: ByteArray(0)), "headers" to headers)
    }

    private fun copy(input: java.io.InputStream, output: java.io.OutputStream, report: Report) {
        val part = ByteArray(64 * 1024)
        while (true) {
            val count = input.read(part)
            if (count < 0) return
            output.write(part, 0, count)
            report.add(count)
        }
    }
}
