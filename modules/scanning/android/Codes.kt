// For: dev.uxide.Scanner
package dev.uxide

import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.LuminanceSource
import com.google.zxing.MultiFormatReader
import com.google.zxing.ReaderException
import com.google.zxing.common.BitArray
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.multi.qrcode.QRCodeMultiReader
import com.google.zxing.oned.MultiFormatOneDReader
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.sin

/** One code, with the names of `ScannedCode` in Rust. */
internal data class Code(val text: String, val kind: String)

/**
 * Finds a code in one picture of the camera after the other. It knows nothing of
 * Android, so scripts/scanning.sh can try it without a phone.
 */
internal class Codes(kinds: Collection<String>) {
    private val formats = kinds.mapNotNull(KINDS::get)
    private val areas = formats.filter(AREAS::contains)
    private val bars = formats - areas.toSet()
    private val areaReader = MultiFormatReader()
    private val barHints = mapOf(DecodeHintType.POSSIBLE_FORMATS to bars)
    private val barReader = MultiFormatOneDReader(barHints)
    private var count = 0
    private var last: Code? = null

    /** `light` is the brightness of each point, row by row. */
    fun read(light: ByteArray, width: Int, height: Int): Code? {
        val picture = Light(light, width, height)
        // One of the angles between the straight ones, each in its turn.
        val between = BETWEEN[++count % BETWEEN.size]
        // White on black is rare, and so are several QR codes side by side, whose corners
        // the usual reader mixes up. So these take turns.
        area(picture, areas, isInverted = count % 3 == 0)?.let { return it }
        if (count % 3 == 1 && BarcodeFormat.QR_CODE in areas) oneOfSeveral(picture)?.let { return it }
        if (bars.isNotEmpty()) {
            val code = line(picture, 0.0) ?: line(picture, 90.0) ?: line(picture, between)
            // What looks like bars in one picture hardly does in the next one too.
            if (code != null && code == last) return code
            if (code != null) last = code
        }
        // These are found in four directions, if they are nearly straight: ten degrees
        // further with each picture, in leaps, until it fits.
        val leap = count * 4 % 9 * 10.0
        return if (areas.isEmpty() || leap == 0.0) null else area(picture.turned(leap), areas)
    }

    private fun area(picture: LuminanceSource, wanted: List<BarcodeFormat>, isInverted: Boolean = false): Code? {
        if (wanted.isEmpty()) return null
        val hints = HashMap<DecodeHintType, Any>()
        hints[DecodeHintType.POSSIBLE_FORMATS] = wanted
        hints[DecodeHintType.TRY_HARDER] = true
        if (isInverted) hints[DecodeHintType.ALSO_INVERTED] = true
        return try {
            val found = areaReader.decode(BinaryBitmap(HybridBinarizer(picture)), hints)
            NAMES[found.barcodeFormat]?.let { Code(found.text, it) }
        } catch (_: ReaderException) {
            null
        }
    }

    private fun oneOfSeveral(picture: LuminanceSource): Code? = try {
        QRCodeMultiReader().decodeMultiple(BinaryBitmap(HybridBinarizer(picture))).firstOrNull()?.let { Code(it.text, "qr") }
    } catch (_: ReaderException) {
        null
    }

    /**
     * Looks for bars along lines through the picture, from the middle outwards. The
     * library reads one row of points, in which a thin bar that is a little out of
     * focus is lost. A line from `Light` is smoother, and several have to agree.
     */
    private fun line(picture: Light, degrees: Double): Code? {
        val votes = HashMap<Code, Int>()
        val middle = picture.lines(degrees) / 2
        for (step in 0..2 * middle) {
            val row = picture.line(degrees, if (step % 2 == 0) middle + step / 2 else middle - step / 2 - 1) ?: continue
            for (isTurned in listOf(false, true)) {
                if (isTurned) row.reverse()
                val code = try {
                    val found = barReader.decodeRow(step, row, barHints)
                    NAMES[found.barcodeFormat]?.let { Code(found.text, it) }
                } catch (_: ReaderException) {
                    null
                } ?: continue
                val own = (votes[code] ?: 0) + 1
                if (own == VOTES) return code
                votes[code] = own
            }
        }
        return null
    }

    companion object {
        /**
         * The names of the kinds in Rust. The twelve digits of a UPC-A come as an EAN-13
         * with a 0 before them, as on an iPhone, because UPC-A is not among them.
         */
        val KINDS = mapOf(
            "qr" to BarcodeFormat.QR_CODE, "ean13" to BarcodeFormat.EAN_13, "ean8" to BarcodeFormat.EAN_8,
            "code128" to BarcodeFormat.CODE_128, "code39" to BarcodeFormat.CODE_39, "code93" to BarcodeFormat.CODE_93,
            "itf" to BarcodeFormat.ITF, "upce" to BarcodeFormat.UPC_E, "codabar" to BarcodeFormat.CODABAR,
            "datamatrix" to BarcodeFormat.DATA_MATRIX, "pdf417" to BarcodeFormat.PDF_417, "aztec" to BarcodeFormat.AZTEC,
        )
        private val NAMES = KINDS.entries.associate { (name, format) -> format to name }
        private val AREAS =
            setOf(BarcodeFormat.QR_CODE, BarcodeFormat.DATA_MATRIX, BarcodeFormat.AZTEC, BarcodeFormat.PDF_417)
        private val BETWEEN = doubleArrayOf(22.5, 112.5, 45.0, 135.0, 67.5, 157.5)
        private const val VOTES = 3
    }
}

/** The brightness of a picture. */
private class Light(private val points: ByteArray, width: Int, height: Int) : LuminanceSource(width, height) {
    override fun getMatrix() = points

    override fun getRow(y: Int, row: ByteArray?): ByteArray {
        val own = if (row != null && row.size >= width) row else ByteArray(width)
        points.copyInto(own, 0, y * width, (y + 1) * width)
        return own
    }

    private fun wide(sin: Double, cos: Double) = ceil(abs(width * cos) + abs(height * sin) - 0.001).toInt()
    private fun high(sin: Double, cos: Double) = wide(cos, sin)

    /** The same picture turned around its middle, with white in the new corners. */
    fun turned(degrees: Double): Light {
        val sin = sin(Math.toRadians(degrees))
        val cos = cos(Math.toRadians(degrees))
        val wide = wide(sin, cos)
        val high = high(sin, cos)
        val turned = ByteArray(wide * high)
        for (y in 0 until high) {
            walk(sin, cos, wide, y + 0.5, 1.0) { at, light -> turned[y * wide + at] = light.toByte() }
        }
        return Light(turned, wide, high)
    }

    /** How many lines there are across the picture at this angle. */
    fun lines(degrees: Double) = high(sin(Math.toRadians(degrees)), cos(Math.toRadians(degrees))) / APART

    /**
     * What is dark along one of the lines, in steps of half a point. It is the average
     * of some lines beside each other. Null if there is nothing but one color.
     */
    fun line(degrees: Double, number: Int): BitArray? {
        if (number < 0 || number >= lines(degrees)) return null
        val sin = sin(Math.toRadians(degrees))
        val cos = cos(Math.toRadians(degrees))
        val wide = wide(sin, cos)
        val sums = IntArray(2 * wide)
        for (beside in 0 until BESIDE) {
            walk(sin, cos, wide, number * APART + APART / 2.0 + beside - (BESIDE - 1) / 2.0, 0.5) { at, light -> sums[at] += light }
        }
        return dark(sums)
    }

    private fun light(at: Int) = points[at].toInt() and 255

    /**
     * Goes along one row of the turned picture. Between two points of this one the
     * brightness is something of both; outside it is white.
     */
    private inline fun walk(sin: Double, cos: Double, wide: Int, y: Double, step: Double, tell: (Int, Int) -> Unit) {
        val right = step / 2 - wide / 2.0
        val down = y - high(sin, cos) / 2.0
        // In parts of 65,536, from the middles of the points.
        var fromX = ((right * cos + down * sin + width / 2.0 - 0.5) * 65536).toInt()
        var fromY = ((down * cos - right * sin + height / 2.0 - 0.5) * 65536).toInt()
        val stepX = (cos * step * 65536).toInt()
        val stepY = (-sin * step * 65536).toInt()
        for (at in 0 until (wide / step).toInt()) {
            val x = fromX shr 16
            val line = fromY shr 16
            if (x < 0 || line < 0 || x >= width - 1 || line >= height - 1) tell(at, 255) else {
                val beside = fromX shr 8 and 255
                val below = fromY shr 8 and 255
                val first = line * width + x
                val upper = light(first) * (256 - beside) + light(first + 1) * beside
                val lower = light(first + width) * (256 - beside) + light(first + width + 1) * beside
                tell(at, upper * (256 - below) + lower * below shr 16)
            }
            fromX += stepX
            fromY += stepY
        }
    }

    /** Dark is what is nearer to the darkest than to the lightest around it, so a shadow does not matter. */
    private fun dark(line: IntArray): BitArray? {
        val blocks = line.size / BLOCK
        val low = IntArray(blocks) { block -> (0 until BLOCK).minOf { line[block * BLOCK + it] } }
        val high = IntArray(blocks) { block -> (0 until BLOCK).maxOf { line[block * BLOCK + it] } }
        val dark = BitArray(line.size)
        var limit = (low.min() + high.max()) / 2
        var hasContrast = false
        for (block in 0 until blocks) {
            val near = maxOf(0, block - 2)..minOf(blocks - 1, block + 2)
            val lowest = near.minOf { low[it] }
            val highest = near.maxOf { high[it] }
            // The inside of a wide bar or of the paper goes on as what it was.
            if (highest - lowest > CONTRAST * BESIDE) {
                limit = (lowest + highest) / 2
                hasContrast = true
            }
            for (at in block * BLOCK until (block + 1) * BLOCK) if (line[at] < limit) dark.set(at)
        }
        return if (hasContrast) dark else null
    }

    private companion object {
        const val APART = 8
        const val BESIDE = 4
        const val BLOCK = 32
        const val CONTRAST = 24
    }
}
