// Tries modules/scanning/android/Codes.kt with pictures of codes: straight and
// turned, small and slightly blurred, darker on one side. Run scripts/scanning.sh.
package dev.uxide

import com.google.zxing.BarcodeFormat
import com.google.zxing.MultiFormatWriter
import com.google.zxing.common.BitMatrix
import kotlin.math.cos
import kotlin.math.sin
import kotlin.random.Random
import kotlin.system.exitProcess

private const val WIDTH = 1280
private const val HEIGHT = 720

/** What a camera would see: the code in the middle of a grey table, with some noise. */
private fun picture(code: BitMatrix, module: Double, degrees: Double, blur: Int, noise: Int = 8, inverted: Boolean = false): ByteArray {
    val (sin, cos) = sin(Math.toRadians(degrees)) to cos(Math.toRadians(degrees))
    val random = Random(7)
    val sharp = IntArray(WIDTH * HEIGHT) { at ->
        val (right, down) = at % WIDTH - WIDTH / 2.0 to at / WIDTH - HEIGHT / 2.0
        val x = (right * cos + down * sin) / module + code.width / 2.0
        val y = (down * cos - right * sin) / module + code.height / 2.0
        val margin = 10
        val isPaper = x > -margin && y > -margin && x < code.width + margin && y < code.height + margin
        val isDark = x >= 0 && y >= 0 && x < code.width && y < code.height && code.get(x.toInt(), y.toInt())
        // The light comes from the left.
        val light = 1.0 - 0.35 * (at % WIDTH) / WIDTH
        val color = if (!isPaper) 120 else if (isDark != inverted) 45 else 215
        (color * light).toInt() + random.nextInt(-noise, noise + 1)
    }
    val across = blurred(sharp, blur, 1, WIDTH)
    val both = blurred(across, blur, WIDTH, HEIGHT)
    return ByteArray(both.size) { both[it].coerceIn(0, 255).toByte() }
}

/** Each point becomes the average of those beside it, `radius` to each side. */
private fun blurred(points: IntArray, radius: Int, step: Int, length: Int): IntArray {
    if (radius == 0) return points
    return IntArray(points.size) { at ->
        val place = at / step % length
        val near = maxOf(-radius, -place)..minOf(radius, length - 1 - place)
        near.sumOf { points[at + it * step] } / near.count()
    }
}

/** How many pictures it takes to read the code, or null after a second and a half of them. */
private fun frames(codes: Codes, light: ByteArray, text: String, kind: String): Int? = (1..15).firstOrNull {
    val code = codes.read(light, WIDTH, HEIGHT)
    if (code != null) check(code.text == text && code.kind == kind) { "read ${code.kind} ${code.text} instead of $kind $text" }
    code != null
}

private var failures = 0

private fun expect(what: String, isTrue: Boolean) {
    if (!isTrue) {
        failures++
        println("FAILED: $what")
    }
}

/** `module` is how wide the thinnest line is, in points of the picture. */
private class Sample(val kind: String, val format: BarcodeFormat, val text: String, val high: Int, val module: Double, val read: String = text)

fun main() {
    val samples = listOf(
        Sample("qr", BarcodeFormat.QR_CODE, "https://example.com/tickets/A-17?seat=łódź", 1, 5.0),
        Sample("ean13", BarcodeFormat.EAN_13, "9783161484100", 50, 3.0),
        Sample("code128", BarcodeFormat.CODE_128, "UXIDE-2026-0042", 50, 2.5),
        Sample("ean8", BarcodeFormat.EAN_8, "96385074", 40, 3.0),
        Sample("ean13", BarcodeFormat.UPC_A, "036000291452", 50, 3.0, "0036000291452"),
        Sample("upce", BarcodeFormat.UPC_E, "04252614", 40, 3.0),
        Sample("code39", BarcodeFormat.CODE_39, "UXIDE 42", 50, 2.5),
        Sample("code93", BarcodeFormat.CODE_93, "UXIDE 42", 50, 2.5),
        Sample("itf", BarcodeFormat.ITF, "15400141288763", 50, 2.5),
        Sample("codabar", BarcodeFormat.CODABAR, "A40156B", 50, 3.0, "40156"),
        Sample("datamatrix", BarcodeFormat.DATA_MATRIX, "Uxide 0042", 1, 6.0),
        Sample("pdf417", BarcodeFormat.PDF_417, "Boarding pass 0042", 1, 2.0),
        Sample("aztec", BarcodeFormat.AZTEC, "Train ticket 0042", 1, 6.0),
    )
    // What the writer needs for the usual size: lines one point wide, and no margin.
    fun code(sample: Sample) = MultiFormatWriter().encode(
        sample.text, sample.format, 1, sample.high,
        mapOf(com.google.zxing.EncodeHintType.MARGIN to 0, com.google.zxing.EncodeHintType.CHARACTER_SET to "UTF-8")
            .filterKeys { sample.format == BarcodeFormat.QR_CODE || it == com.google.zxing.EncodeHintType.MARGIN },
    )
    val started = System.nanoTime()
    var looked = 0
    for (sample in samples) {
        val matrix = code(sample)
        for (degrees in listOf(0.0, 7.0, 30.0, 45.0, 90.0, 100.0, 180.0, 215.0, 270.0)) {
            for (blur in 0..1) {
                val light = picture(matrix, sample.module, degrees, blur)
                val result = runCatching { frames(Codes(Codes.KINDS.keys), light, sample.read, sample.kind) }
                looked += result.getOrNull() ?: 15
                val why = result.exceptionOrNull()?.message ?: "not read"
                expect("${sample.kind} turned by $degrees, blur $blur: $why", result.getOrNull() != null)
            }
        }
    }
    println("${(System.nanoTime() - started) / 1_000_000 / looked} ms for each picture")

    val qr = picture(code(samples[0]), 5.0, 0.0, 0)
    expect("another kind is passed over", frames(Codes(listOf("ean13", "ean8")), qr, "", "") == null)
    val white = picture(code(samples[0]), 5.0, 0.0, 0, inverted = true)
    expect("white on black is read", frames(Codes(listOf("qr")), white, samples[0].text, "qr") != null)
    val three = ByteArray(WIDTH * HEIGHT) { at -> qr[at / WIDTH * WIDTH + (at % WIDTH + WIDTH / 2 - 200) % 400 + WIDTH / 2 - 200] }
    expect("one of several side by side is read", frames(Codes(listOf("qr")), three, samples[0].text, "qr") != null)
    val empty = Codes(Codes.KINDS.keys)
    val random = Random(1)
    val shadows = (1..60).mapNotNull { round ->
        // Stripes, noise and patches: a carpet, a shelf, a sweater.
        val (a, b, c) = Triple(random.nextInt(3, 40), random.nextInt(3, 40), random.nextInt(1, 90))
        empty.read(ByteArray(WIDTH * HEIGHT) { at ->
            val (x, y) = at % WIDTH to at / WIDTH
            (60 + (x / a % 2) * 70 + (if (round % 2 == 0) y / b % 2 else (x + y) / b % 2) * 50 + random.nextInt(c)).toByte()
        }, WIDTH, HEIGHT)
    }
    expect("nothing is read where nothing is: ${shadows.map { "${it.kind} ${it.text}" }}", shadows.isEmpty())

    println(if (failures == 0) "All codes read." else "$failures failed.")
    if (failures > 0) exitProcess(1)
}
