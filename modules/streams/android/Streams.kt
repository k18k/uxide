// For: dev.uxide.Streams
// The native half of ../mod.rs.
package dev.uxide

import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.atomic.AtomicBoolean

/** Answers that go on and on, handed over as they arrive. */
class Streams {
    fun open(call: Call) {
        val connection = try {
            URL(call.string("url")).openConnection() as HttpURLConnection
        } catch (_: Exception) {
            return call.reply(mapOf("closed" to "not a valid address: ${call.string("url")}"))
        }
        val isStopped = AtomicBoolean()
        call.onCancel {
            isStopped.set(true)
            // Ends the read that is waiting. It may use the network, so not on this thread.
            Thread { connection.disconnect() }.start()
        }
        Thread {
            val end = try {
                connection.useCaches = false
                connection.connectTimeout = 30_000
                // The server says something at least every 15 seconds.
                connection.readTimeout = 45_000
                // A compressed stream would arrive late, in large parts.
                connection.setRequestProperty("Accept-Encoding", "identity")
                val headers = call.arguments.getJSONArray("headers")
                for (index in 0 until headers.length()) {
                    headers.getJSONArray(index).let { connection.setRequestProperty(it.getString(0), it.getString(1)) }
                }
                // Without the size, Android keeps the body and may send it again by itself.
                val body = call.string("body").toByteArray()
                connection.requestMethod = "POST"
                connection.instanceFollowRedirects = false
                connection.doOutput = true
                connection.setFixedLengthStreamingMode(body.size)
                connection.outputStream.use { it.write(body) }
                val status = connection.responseCode
                if (status == 200) {
                    if (!isStopped.get()) call.reply(mapOf("open" to true))
                    read(connection) { if (!isStopped.get()) call.reply(mapOf("text" to it)) }
                    mapOf("closed" to "ended by the server")
                } else {
                    val answer = (if (status < 400) connection.inputStream else connection.errorStream)?.use { it.readBytes() }
                    mapOf("refused" to status, "body" to String(answer ?: ByteArray(0)))
                }
            } catch (error: Exception) {
                mapOf("closed" to (error.message ?: error.toString()))
            } finally {
                connection.disconnect()
            }
            if (!isStopped.get()) call.reply(end)
        }.start()
    }

    /** Whole lines, since a part can end in the middle of a letter. */
    private fun read(connection: HttpURLConnection, tell: (String) -> Unit) {
        val rest = ByteArrayOutputStream()
        val part = ByteArray(16 * 1024)
        connection.inputStream.use { input ->
            while (true) {
                val count = input.read(part)
                if (count < 0) return
                val end = part.lastIndexOf('\n'.code.toByte(), count)
                if (end < 0) {
                    rest.write(part, 0, count)
                    continue
                }
                rest.write(part, 0, end + 1)
                tell(rest.toString("UTF-8"))
                rest.reset()
                rest.write(part, end + 1, count - end - 1)
            }
        }
    }

    private fun ByteArray.lastIndexOf(byte: Byte, count: Int): Int {
        for (index in count - 1 downTo 0) if (this[index] == byte) return index
        return -1
    }
}
