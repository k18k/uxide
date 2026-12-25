package dev.uxide

import android.net.Uri
import android.os.SystemClock
import android.security.NetworkSecurityPolicy
import android.util.Base64
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.EOFException
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.net.URL
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory
import org.json.JSONObject

// The Android half of crates/uxide/src/network.rs.

/** WebSockets, which stay open until Rust stops listening. */
class Sockets {
    private val open = HashMap<Int, WebSocket>()

    fun connect(call: Call) {
        val id = call.int("id")
        open.remove(id)?.close()
        val socket = WebSocket(Uri.parse(call.string("url"))) { event, value -> call.reply(mapOf(event to value)) }
        open[id] = socket
        call.onCancel {
            socket.close()
            if (open[id] === socket) open.remove(id)
        }
        socket.start()
    }

    fun send(call: Call) {
        open[call.int("id")]?.send(call.string("text"))
        call.reply()
    }
}

/**
 * The client side of RFC 6455, for texts. Android has none of its own, and a
 * library would be the only one Uxide needs. It does not use a proxy.
 */
private class WebSocket(private val address: Uri, private val tell: (event: String, value: Any) -> Unit) {
    private class Frame(val isLast: Boolean, val kind: Int, val data: ByteArray)

    /** Sends one thing after another, since a frame must not be torn apart. */
    private val writer = Executors.newSingleThreadScheduledExecutor()
    private val random = SecureRandom()

    @Volatile private var socket: Socket? = null
    @Volatile private var isClosed = false
    @Volatile private var lastSign = 0L

    fun start() = Thread {
        val reason = try {
            read(connect())
            "closed by the server"
        } catch (error: Exception) {
            error.message ?: error.toString()
        }
        if (!isClosed) {
            close()
            tell("closed", reason)
        }
    }.start()

    private fun connect(): DataInputStream {
        val host = address.host ?: throw IOException("not the address of a WebSocket: $address")
        val isSecure = address.scheme == "wss"
        if (!isSecure && address.scheme != "ws") throw IOException("not the address of a WebSocket: $address")
        // What the system refuses for http:// is refused here too.
        if (!isSecure && !NetworkSecurityPolicy.getInstance().isCleartextTrafficPermitted(host)) {
            throw IOException("ws:// is not encrypted, which Android does not allow for $host. Use wss://")
        }
        val port = if (address.port > 0) address.port else if (isSecure) 443 else 80
        val plain = reach(host.removeSurrounding("[", "]"), port)
        socket = plain
        // Closed while it was connecting.
        if (isClosed) throw IOException("closed")
        val line = if (isSecure) secure(plain, host, port) else plain
        socket = line

        val key = Base64.encodeToString(ByteArray(16).also { random.nextBytes(it) }, Base64.NO_WRAP)
        val path = (address.encodedPath?.ifEmpty { "/" } ?: "/") + (address.encodedQuery?.let { "?$it" } ?: "")
        val hostWithPort = if (port == if (isSecure) 443 else 80) host else "$host:$port"
        val request = "GET $path HTTP/1.1\r\nHost: $hostWithPort\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" +
            "Sec-WebSocket-Key: $key\r\nSec-WebSocket-Version: 13\r\n\r\n"
        line.getOutputStream().write(request.toByteArray())
        line.soTimeout = TIMEOUT
        val input = DataInputStream(BufferedInputStream(line.getInputStream()))
        val status = headerLine(input)
        if (status.split(" ").getOrNull(1) != "101") throw IOException("the server answered: $status")
        var accepted = ""
        while (true) {
            val header = headerLine(input)
            if (header.isEmpty()) break
            val (name, value) = header.split(":", limit = 2).let { it[0] to it.getOrElse(1) { "" } }
            if (name.trim().equals("Sec-WebSocket-Accept", ignoreCase = true)) accepted = value.trim()
        }
        val expected = MessageDigest.getInstance("SHA-1").digest((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").toByteArray())
        if (accepted != Base64.encodeToString(expected, Base64.NO_WRAP)) throw IOException("the server is not a WebSocket server")
        line.soTimeout = 0

        lastSign = SystemClock.elapsedRealtime()
        writer.scheduleWithFixedDelay({
            // The server answers a ping at once, unless it is gone.
            if (SystemClock.elapsedRealtime() - lastSign > 2 * HEARTBEAT) socket?.close() else write(PING, ByteArray(0))
        }, HEARTBEAT, HEARTBEAT, TimeUnit.MILLISECONDS)
        if (!isClosed) tell("open", true)
        return input
    }

    /** Tries every address of the host: one of them may not work in this network. */
    private fun reach(host: String, port: Int): Socket {
        var failure: IOException? = null
        for (place in InetAddress.getAllByName(host)) {
            val attempt = Socket()
            try {
                attempt.connect(InetSocketAddress(place, port), TIMEOUT)
                attempt.tcpNoDelay = true
                return attempt
            } catch (error: IOException) {
                attempt.close()
                failure = error
            }
        }
        throw failure ?: IOException("$host was not found")
    }

    private fun secure(plain: Socket, host: String, port: Int): SSLSocket {
        val factory = SSLSocketFactory.getDefault() as SSLSocketFactory
        val secure = factory.createSocket(plain, host, port, true) as SSLSocket
        // Without this any valid certificate would do, whoever it belongs to.
        secure.sslParameters = secure.sslParameters.apply { endpointIdentificationAlgorithm = "HTTPS" }
        secure.soTimeout = TIMEOUT
        secure.startHandshake()
        return secure
    }

    private fun headerLine(input: DataInputStream): String {
        val line = ByteArrayOutputStream()
        while (true) {
            val next = input.read()
            if (next < 0) throw EOFException("the server closed the connection")
            if (next == '\n'.code) return line.toString("UTF-8").trimEnd('\r')
            line.write(next)
            if (line.size() > 16 * 1024) throw IOException("the server sent something that is not HTTP")
        }
    }

    /** Hands over every message until the connection ends. */
    private fun read(input: DataInputStream) {
        val message = ByteArrayOutputStream()
        var isText = false
        while (!isClosed) {
            val frame = frame(input)
            lastSign = SystemClock.elapsedRealtime()
            when (frame.kind) {
                CLOSE -> return
                PING -> later { write(PONG, frame.data) }
                PONG -> {}
                CONTINUED, TEXT, BINARY -> {
                    if (frame.kind != CONTINUED) {
                        message.reset()
                        isText = frame.kind == TEXT
                    }
                    if (message.size() + frame.data.size > LARGEST) throw IOException("the server sent a message that is too large")
                    message.write(frame.data)
                    // Bytes have no way to Rust.
                    if (frame.isLast && isText && !isClosed) tell("text", message.toString("UTF-8"))
                }
                else -> throw IOException("the server sent an unknown kind of frame")
            }
        }
    }

    private fun frame(input: DataInputStream): Frame {
        val first = input.readUnsignedByte()
        val second = input.readUnsignedByte()
        if (first and 0x70 != 0 || second and 0x80 != 0) throw IOException("the server does not follow the protocol")
        val length = when (val short = second and 0x7F) {
            126 -> input.readUnsignedShort().toLong()
            127 -> input.readLong()
            else -> short.toLong()
        }
        if (length < 0 || length > LARGEST) throw IOException("the server sent a message that is too large")
        val data = ByteArray(length.toInt())
        input.readFully(data)
        return Frame(first and 0x80 != 0, first and 0x0F, data)
    }

    fun send(text: String) = later { write(TEXT, text.toByteArray()) }

    private fun later(run: () -> Unit) {
        try {
            writer.execute(run)
        } catch (_: RejectedExecutionException) {
            // It was closed in the meantime.
        }
    }

    /** Only on the writer's thread. A client has to mix every frame with random bytes. */
    private fun write(kind: Int, data: ByteArray) {
        val frame = ByteArrayOutputStream(data.size + 14)
        frame.write(0x80 or kind)
        when {
            data.size < 126 -> frame.write(0x80 or data.size)
            data.size < 65536 -> {
                frame.write(0x80 or 126)
                frame.write(data.size shr 8)
                frame.write(data.size)
            }
            else -> {
                frame.write(0x80 or 127)
                for (shift in 56 downTo 0 step 8) frame.write((data.size.toLong() shr shift).toInt())
            }
        }
        val mask = ByteArray(4).also { random.nextBytes(it) }
        frame.write(mask)
        for (index in data.indices) frame.write(data[index].toInt() xor mask[index and 3].toInt())
        try {
            socket?.getOutputStream()?.apply { write(frame.toByteArray()); flush() }
        } catch (_: IOException) {
            // The reading side notices and reports it.
            socket?.close()
        }
    }

    fun close() {
        if (isClosed) return
        isClosed = true
        later {
            // 1000: done, nothing went wrong.
            write(CLOSE, byteArrayOf(3, 0xE8.toByte()))
            socket?.close()
        }
        writer.shutdown()
    }

    private companion object {
        const val CONTINUED = 0
        const val TEXT = 1
        const val BINARY = 2
        const val CLOSE = 8
        const val PING = 9
        const val PONG = 10
        const val LARGEST = 16 * 1024 * 1024
        const val TIMEOUT = 15_000
        const val HEARTBEAT = 25_000L
    }
}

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
        mapOf("status" to status, "body" to String(body ?: ByteArray(0)))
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
