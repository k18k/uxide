// For: dev.uxide.Scanner
// The native half of ../mod.rs.
package dev.uxide

import android.Manifest
import android.annotation.SuppressLint
import android.app.Dialog
import android.content.Context
import android.graphics.Color
import android.graphics.ImageFormat
import android.graphics.drawable.GradientDrawable
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.CaptureRequest
import android.media.Image
import android.media.ImageReader
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.util.Size
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.TextView
import kotlin.math.abs

class Scanner {
    fun scan(call: Call) = open(call, Codes.KINDS.keys)

    fun scanOnly(call: Call) {
        val listed = call.arguments.getJSONArray("kinds")
        val kinds = (0 until listed.length()).map(listed::getString)
        val unknown = kinds.firstOrNull { it !in Codes.KINDS }
        if (unknown != null) call.fail("there is no kind of code called `$unknown`") else open(call, kinds)
    }

    private fun open(call: Call, kinds: Collection<String>) = call.permissions(Manifest.permission.CAMERA) { granted ->
        if (!granted) return@permissions call.fail("The app may not use the camera")
        val manager = call.activity.getSystemService(CameraManager::class.java)
        val camera = try {
            Lens.find(manager)
        } catch (_: CameraAccessException) {
            null
        }
        if (camera == null) call.fail("This device has no camera") else Scanning(call, manager, camera, kinds).show()
    }
}

/** The camera on the whole screen, until it has read a code or the user closes it. */
private class Scanning(private val call: Call, manager: CameraManager, lens: Lens, kinds: Collection<String>) :
    Dialog(call.activity, android.R.style.Theme_Material_NoActionBar) {
    private var isOver = false
    private val viewfinder = Viewfinder(
        context, manager, lens, Codes(kinds),
        found = { code -> finish { call.reply(mapOf("text" to code.text, "kind" to code.kind)) } },
        failed = { reason -> finish { call.fail(reason) } },
    )

    init {
        val scale = context.resources.displayMetrics.density
        fun points(size: Int) = (size * scale).toInt()
        val hint = TextView(context).apply {
            text = call.string("hint")
            textSize = 17f
            gravity = Gravity.CENTER
            setTextColor(Color.WHITE)
            setShadowLayer(3 * scale, 0f, scale, Color.BLACK)
        }
        val close = TextView(context).apply {
            text = "✕"
            textSize = 18f
            gravity = Gravity.CENTER
            setTextColor(Color.WHITE)
            contentDescription = "Close"
            background = GradientDrawable().apply { shape = GradientDrawable.OVAL; setColor(0x88000000.toInt()) }
            setOnClickListener { cancel() }
        }
        // The picture goes to the edges, and what lies on it stays clear of them.
        val front = FrameLayout(context).apply {
            addView(close, FrameLayout.LayoutParams(points(48), points(48), Gravity.TOP or Gravity.END).apply {
                setMargins(points(16), points(12), points(16), 0)
            })
            val wide = ViewGroup.LayoutParams.MATCH_PARENT
            val place = Gravity.BOTTOM
            addView(hint, FrameLayout.LayoutParams(wide, ViewGroup.LayoutParams.WRAP_CONTENT, place).apply {
                setMargins(points(24), 0, points(24), points(32))
            })
            setOnApplyWindowInsetsListener { view, insets ->
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    val safe = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                    view.setPadding(safe.left, safe.top, safe.right, safe.bottom)
                } else {
                    @Suppress("DEPRECATION")
                    view.setPadding(
                        insets.systemWindowInsetLeft, insets.systemWindowInsetTop,
                        insets.systemWindowInsetRight, insets.systemWindowInsetBottom,
                    )
                }
                insets
            }
        }
        setContentView(FrameLayout(context).apply {
            keepScreenOn = true
            setBackgroundColor(Color.BLACK)
            addView(viewfinder)
            addView(front)
        })
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) window?.setDecorFitsSystemWindows(false)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window?.attributes?.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
        }
        @Suppress("DEPRECATION") // Android 15 does it by itself.
        window?.run {
            statusBarColor = Color.TRANSPARENT
            navigationBarColor = Color.TRANSPARENT
        }
        // The button, and Android's way back.
        setOnCancelListener { finish { call.reply(null) } }
    }

    /** Answers once: a second code may be on its way already. */
    private fun finish(answer: () -> Unit) {
        if (isOver) return
        isOver = true
        viewfinder.end()
        dismiss()
        answer()
    }
}

/** A camera of the device, and the sizes of picture it is asked for. */
private class Lens(val id: String, val turned: Int, val preview: Size, val picture: Size, val focuses: Boolean) {
    companion object {
        /** The one at the back, or else any. */
        fun find(manager: CameraManager): Lens? {
            val all = manager.cameraIdList.map { it to manager.getCameraCharacteristics(it) }
            val back = all.filter { (_, about) ->
                about.get(CameraCharacteristics.LENS_FACING) == CameraCharacteristics.LENS_FACING_BACK
            }
            return (back + all).firstNotNullOfOrNull { (id, about) -> lens(id, about) }
        }

        private fun lens(id: String, about: CameraCharacteristics): Lens? {
            val sizes = about.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP) ?: return null
            // Every camera can do both at once up to this size.
            fun usual(all: Array<Size>?) = all.orEmpty().filter { it.width <= 1920 && it.height <= 1080 }
            // Enough for the thin lines of a barcode, and small enough to look at many a second.
            val picture = usual(sizes.getOutputSizes(ImageFormat.YUV_420_888))
                .minByOrNull { abs(it.width * it.height - 1280 * 720) } ?: return null
            val previews = usual(sizes.getOutputSizes(SurfaceHolder::class.java))
            fun shape(size: Size) = size.width.toFloat() / size.height
            val alike = previews.filter { abs(shape(it) - shape(picture)) < 0.02f }
            val preview = alike.ifEmpty { previews }.maxByOrNull { it.width * it.height } ?: return null
            val focus = about.get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES)
            return Lens(
                id, about.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 90, preview, picture,
                focus?.contains(CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE) == true,
            )
        }
    }
}

/**
 * Shows what the camera sees and looks for codes in it. The camera runs only while
 * there is a surface to draw on: the system takes it away when the user leaves the
 * app, and gives a new one when they come back.
 */
@SuppressLint("ViewConstructor")
private class Viewfinder(
    context: Context, private val manager: CameraManager, private val lens: Lens, private val codes: Codes,
    private val found: (Code) -> Unit, private val failed: (String) -> Unit,
) : ViewGroup(context), SurfaceHolder.Callback {
    private val picture = SurfaceView(context)

    /** Everything about the camera happens here, and the search for codes too. */
    private val thread = HandlerThread("uxide-scanner").apply { start() }
    private val worker = Handler(thread.looper)

    // Only `worker` touches these.
    private var surface: Surface? = null
    private var camera: CameraDevice? = null
    private var pictures: ImageReader? = null
    private var isOpening = false
    private var light = ByteArray(0)

    init {
        // The system turns the picture as the phone is held, but leaves its shape to us.
        picture.holder.setFixedSize(lens.preview.width, lens.preview.height)
        picture.holder.addCallback(this)
        addView(picture)
    }

    /** Fills the space, and loses what does not fit. */
    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        val (width, height) = right - left to bottom - top
        @Suppress("DEPRECATION")
        val held = (context.getSystemService(Context.WINDOW_SERVICE) as WindowManager).defaultDisplay.rotation * 90
        val isAcross = (lens.turned - held) % 180 == 0
        val (wide, high) = if (isAcross) lens.preview.width to lens.preview.height else lens.preview.height to lens.preview.width
        val scale = maxOf(width.toFloat() / wide, height.toFloat() / high)
        val (x, y) = (wide * scale / 2).toInt() to (high * scale / 2).toInt()
        picture.measure(
            MeasureSpec.makeMeasureSpec(2 * x, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(2 * y, MeasureSpec.EXACTLY),
        )
        picture.layout(width / 2 - x, height / 2 - y, width / 2 + x, height / 2 + y)
    }

    override fun surfaceCreated(holder: SurfaceHolder) = Unit

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        val next = holder.surface
        worker.post {
            surface = next
            open()
        }
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        worker.post {
            surface = null
            close()
        }
    }

    /** Another app may have had the camera, on the other half of the screen. */
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) worker.post { open() }
    }

    fun end() {
        worker.post {
            surface = null
            close()
            thread.quitSafely()
        }
    }

    @SuppressLint("MissingPermission")
    private fun open() {
        if (surface == null || camera != null || isOpening) return
        isOpening = true
        attempt { manager.openCamera(lens.id, opened, worker) }
    }

    private fun close() {
        // It ends the session too.
        camera?.close()
        camera = null
        pictures?.close()
        pictures = null
    }

    private val opened = object : CameraDevice.StateCallback() {
        override fun onOpened(device: CameraDevice) {
            isOpening = false
            camera = device
            if (surface == null) close() else watch(device)
        }

        override fun onDisconnected(device: CameraDevice) {
            isOpening = false
            camera = device
            close()
        }

        override fun onError(device: CameraDevice, error: Int) {
            onDisconnected(device)
            if (surface != null) fail("$error")
        }
    }

    private fun watch(device: CameraDevice) = attempt {
        val reader = ImageReader.newInstance(lens.picture.width, lens.picture.height, ImageFormat.YUV_420_888, 2)
        pictures = reader
        // While one is looked at, others pass by.
        reader.setOnImageAvailableListener({ it.acquireLatestImage()?.use(::look) }, worker)
        val targets = listOf(surface ?: return@attempt, reader.surface)
        @Suppress("DEPRECATION") // The other way came with Android 9.
        device.createCaptureSession(targets, object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(session: CameraCaptureSession) = attempt {
                if (camera !== device) return@attempt
                val request = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW)
                targets.forEach(request::addTarget)
                if (lens.focuses) {
                    request.set(CaptureRequest.CONTROL_AF_MODE, CameraMetadata.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
                }
                session.setRepeatingRequest(request.build(), null, null)
            }

            override fun onConfigureFailed(session: CameraCaptureSession) {
                if (camera === device && surface != null) fail("it has no such picture")
            }
        }, worker)
    }

    private fun look(image: Image) {
        // A code that was seen while the screen closes is not wanted any more.
        if (surface == null) return
        val (width, height) = image.width to image.height
        val plane = image.planes[0]
        if (light.size != width * height) light = ByteArray(width * height)
        for (y in 0 until height) {
            plane.buffer.position(y * plane.rowStride)
            plane.buffer.get(light, y * width, width)
        }
        val code = codes.read(light, width, height) ?: return
        surface = null
        post {
            @Suppress("DEPRECATION")
            performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY, HapticFeedbackConstants.FLAG_IGNORE_VIEW_SETTING)
            found(code)
        }
    }

    /** The camera can go away at any moment, and says so with one of these. */
    private fun attempt(run: () -> Unit) = try {
        run()
    } catch (error: Exception) {
        isOpening = false
        close()
        // Without a surface the user has left, and it opens again when they are back.
        if (surface?.isValid == true) fail("${error.message}") else Unit
    }

    private fun fail(reason: String) {
        post { failed("The camera does not answer: $reason") }
    }
}
