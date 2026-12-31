// For: dev.uxide.VideoFrames
// The native half of the element `VideoFrames` in ../mod.rs.
package dev.uxide

import android.content.Context
import android.graphics.SurfaceTexture
import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.EGLContext
import android.opengl.EGLDisplay
import android.opengl.EGLSurface
import android.opengl.GLES20
import android.view.TextureView
import org.json.JSONObject
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.concurrent.thread

/** Draws the frames on a thread of its own. */
class VideoFrames(context: Context) : TextureView(context), TextureView.SurfaceTextureListener {
    private class Wanted(val feed: Int, val isMirrored: Boolean, val isWhole: Boolean)

    @Volatile private var wanted = Wanted(0, false, false)
    @Volatile private var wide = 0
    @Volatile private var high = 0
    private var painter: Painter? = null

    init {
        isOpaque = false
        surfaceTextureListener = this
    }

    fun setData(json: String) {
        val data = JSONObject(json)
        wanted = Wanted(data.getInt("feed"), data.getBoolean("mirrored"), data.getBoolean("whole"))
    }

    override fun onSurfaceTextureAvailable(surface: SurfaceTexture, width: Int, height: Int) {
        wide = width
        high = height
        painter = Painter(surface).also { it.start() }
    }

    override fun onSurfaceTextureSizeChanged(surface: SurfaceTexture, width: Int, height: Int) {
        wide = width
        high = height
    }

    override fun onSurfaceTextureUpdated(surface: SurfaceTexture) = Unit

    override fun onSurfaceTextureDestroyed(surface: SurfaceTexture): Boolean {
        painter?.isRunning = false
        painter = null
        // The thread gives it back once it has stopped.
        return false
    }

    private inner class Painter(private val surface: SurfaceTexture) {
        @Volatile var isRunning = true

        private var display: EGLDisplay = EGL14.EGL_NO_DISPLAY
        private var context: EGLContext = EGL14.EGL_NO_CONTEXT
        private var screen: EGLSurface = EGL14.EGL_NO_SURFACE
        private val found = IntArray(4)
        private var y: ByteBuffer = ByteBuffer.allocateDirect(0)
        private var uv: ByteBuffer = ByteBuffer.allocateDirect(0)
        private val corners = floats(8)
        private val places = floats(8)

        fun start() = thread(name = "uxide.frames") {
            if (open()) while (isRunning) {
                paint()
                // As often as most cameras take one, twice over.
                Thread.sleep(16)
            }
            close()
        }

        private fun floats(count: Int) = ByteBuffer.allocateDirect(count * 4).order(ByteOrder.nativeOrder()).asFloatBuffer()

        private fun open(): Boolean {
            display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
            val version = IntArray(2)
            if (!EGL14.eglInitialize(display, version, 0, version, 1)) return false
            val wish = intArrayOf(
                EGL14.EGL_RED_SIZE, 8, EGL14.EGL_GREEN_SIZE, 8, EGL14.EGL_BLUE_SIZE, 8, EGL14.EGL_ALPHA_SIZE, 8,
                EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT, EGL14.EGL_NONE,
            )
            val configs = arrayOfNulls<EGLConfig>(1)
            val count = IntArray(1)
            if (!EGL14.eglChooseConfig(display, wish, 0, configs, 0, 1, count, 0) || count[0] == 0) return false
            val second = intArrayOf(EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE)
            context = EGL14.eglCreateContext(display, configs[0], EGL14.EGL_NO_CONTEXT, second, 0)
            screen = EGL14.eglCreateWindowSurface(display, configs[0], surface, intArrayOf(EGL14.EGL_NONE), 0)
            if (screen == EGL14.EGL_NO_SURFACE || !EGL14.eglMakeCurrent(display, screen, screen, context)) return false
            val program = GLES20.glCreateProgram()
            for ((kind, text) in listOf(GLES20.GL_VERTEX_SHADER to CORNERS, GLES20.GL_FRAGMENT_SHADER to COLORS)) {
                val shader = GLES20.glCreateShader(kind)
                GLES20.glShaderSource(shader, text)
                GLES20.glCompileShader(shader)
                GLES20.glAttachShader(program, shader)
            }
            GLES20.glBindAttribLocation(program, 0, "corner")
            GLES20.glBindAttribLocation(program, 1, "place")
            GLES20.glLinkProgram(program)
            GLES20.glUseProgram(program)
            val textures = IntArray(2)
            GLES20.glGenTextures(2, textures, 0)
            for (index in 0..1) {
                GLES20.glActiveTexture(GLES20.GL_TEXTURE0 + index)
                GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, textures[index])
                for (side in listOf(GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_TEXTURE_MAG_FILTER)) {
                    GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, side, GLES20.GL_LINEAR)
                }
                for (side in listOf(GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_TEXTURE_WRAP_T)) {
                    GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, side, GLES20.GL_CLAMP_TO_EDGE)
                }
                GLES20.glUniform1i(GLES20.glGetUniformLocation(program, if (index == 0) "light" else "color"), index)
            }
            GLES20.glPixelStorei(GLES20.GL_UNPACK_ALIGNMENT, 1)
            return true
        }

        /** What the picture on the screen was made for. */
        private var shown: Any? = null

        private fun paint() {
            val wanted = wanted
            val looks = listOf(wanted.feed, wanted.isMirrored, wanted.isWhole, wide, high)
            val isNew = Bridge.nativeFrameNewer(wanted.feed, if (shown == looks) found[0] else 0, found)
            if (!isNew) return
            shown = looks
            GLES20.glViewport(0, 0, wide, high)
            GLES20.glClearColor(0f, 0f, 0f, 0f)
            GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT)
            val (_, width, height, rotation) = found
            if (width > 0) {
                val (colorWidth, colorHeight) = (width + 1) / 2 to (height + 1) / 2
                if (y.capacity() != width * height || uv.capacity() != colorWidth * colorHeight * 2) {
                    y = ByteBuffer.allocateDirect(width * height)
                    uv = ByteBuffer.allocateDirect(colorWidth * colorHeight * 2)
                }
                if (!Bridge.nativeFrameWrite(wanted.feed, width, height, y, uv)) {
                    // Another frame has come meanwhile: the next look finds it.
                    shown = null
                    return
                }
                load(0, GLES20.GL_LUMINANCE, width, height, y)
                load(1, GLES20.GL_LUMINANCE_ALPHA, colorWidth, colorHeight, uv)
                place(wanted, width, height, rotation)
                GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)
            }
            EGL14.eglSwapBuffers(display, screen)
        }

        private fun load(texture: Int, format: Int, width: Int, height: Int, bytes: ByteBuffer) {
            GLES20.glActiveTexture(GLES20.GL_TEXTURE0 + texture)
            GLES20.glTexImage2D(
                GLES20.GL_TEXTURE_2D, 0, format, width, height, 0, format, GLES20.GL_UNSIGNED_BYTE, bytes.position(0),
            )
        }

        private fun place(wanted: Wanted, width: Int, height: Int, rotation: Int) {
            val isTurned = rotation % 180 != 0
            val own = if (isTurned) height.toFloat() / width else width.toFloat() / height
            val space = wide.toFloat() / high
            // Beyond 1 the picture loses its edges, below it leaves bars.
            var across = 1f
            var down = 1f
            if ((own > space) == wanted.isWhole) down = space / own else across = own / space
            val side = if (wanted.isMirrored) -across else across
            corners.position(0)
            corners.put(floatArrayOf(-side, down, side, down, -side, -down, side, -down)).position(0)
            // The corners of the picture from the top left to the right, and then below.
            val turned = when (rotation) {
                90 -> floatArrayOf(0f, 1f, 0f, 0f, 1f, 1f, 1f, 0f)
                180 -> floatArrayOf(1f, 1f, 0f, 1f, 1f, 0f, 0f, 0f)
                270 -> floatArrayOf(1f, 0f, 1f, 1f, 0f, 0f, 0f, 1f)
                else -> floatArrayOf(0f, 0f, 1f, 0f, 0f, 1f, 1f, 1f)
            }
            places.position(0)
            places.put(turned).position(0)
            for ((index, values) in listOf(corners, places).withIndex()) {
                GLES20.glEnableVertexAttribArray(index)
                GLES20.glVertexAttribPointer(index, 2, GLES20.GL_FLOAT, false, 0, values)
            }
        }

        private fun close() {
            EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT)
            if (screen != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(display, screen)
            if (context != EGL14.EGL_NO_CONTEXT) EGL14.eglDestroyContext(display, context)
            surface.release()
        }
    }

    private companion object {
        const val CORNERS = """
            attribute vec2 corner;
            attribute vec2 place;
            varying vec2 at;
            void main() {
                gl_Position = vec4(corner, 0.0, 1.0);
                at = place;
            }
        """
        /** From the brightness and the two colors of BT.601, as calls have them. */
        const val COLORS = """
            precision mediump float;
            varying vec2 at;
            uniform sampler2D light;
            uniform sampler2D color;
            void main() {
                float y = 1.164 * (texture2D(light, at).r - 0.0625);
                vec2 uv = texture2D(color, at).ra - vec2(0.5);
                gl_FragColor = vec4(y + 1.596 * uv.y, y - 0.391 * uv.x - 0.813 * uv.y, y + 2.018 * uv.x, 1.0);
            }
        """
    }
}
