// For: dev.uxide.CameraVideo
// The native half of `CameraVideo` in ../mod.rs.
package dev.uxide

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.ImageFormat
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.view.Surface
import android.view.WindowManager
import kotlin.math.abs

class CameraVideo {
    private var running: Running? = null

    fun start(call: Call) = call.permissions(Manifest.permission.CAMERA) { granted ->
        if (granted) open(call) else call.fail("The app may not use the camera")
    }

    private fun open(call: Call) {
        running?.close()
        running = null
        val cameras = call.context.getSystemService(CameraManager::class.java)
        val side = if (call.bool("front")) CameraCharacteristics.LENS_FACING_FRONT else CameraCharacteristics.LENS_FACING_BACK
        try {
            fun facing(id: String) = cameras.getCameraCharacteristics(id).get(CameraCharacteristics.LENS_FACING)
            val ids = cameras.cameraIdList
            // Some tablets have only one.
            val id = ids.find { facing(it) == side } ?: ids.firstOrNull() ?: return call.fail("This device has no camera")
            running = Running(call.context, cameras, id, facing(id) ?: side, call).also { it.open() }
        } catch (error: CameraAccessException) {
            call.fail("The camera does not answer: ${error.message}")
        }
    }

    fun stop(call: Call) {
        running?.close()
        running = null
        call.reply()
    }

    private class Running(
        private val context: Context, private val cameras: CameraManager, private val id: String, private val side: Int,
        private var call: Call?,
    ) : CameraDevice.StateCallback() {
        private val thread = HandlerThread("uxide.camera").apply { start() }
        private val handler = Handler(thread.looper)
        private val traits = cameras.getCameraCharacteristics(id)
        private val reader: ImageReader
        private var camera: CameraDevice? = null
        private var isClosed = false

        init {
            val sizes = traits.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)!!.getOutputSizes(ImageFormat.YUV_420_888)
            // As near to 1280 by 720 as the camera has it.
            val size = sizes.minBy { abs(it.width - 1280) + abs(it.height - 720) }
            reader = ImageReader.newInstance(size.width, size.height, ImageFormat.YUV_420_888, 3)
            reader.setOnImageAvailableListener({ take() }, handler)
        }

        @SuppressLint("MissingPermission")
        fun open() = cameras.openCamera(id, this, handler)

        private fun answer(problem: String?) {
            val call = call ?: return
            this.call = null
            if (problem == null) call.reply() else call.fail(problem)
        }

        override fun onOpened(camera: CameraDevice) {
            if (isClosed) return camera.close()
            this.camera = camera
            val waiting = object : CameraCaptureSession.StateCallback() {
                override fun onConfigured(session: CameraCaptureSession) {
                    try {
                        val wish = camera.createCaptureRequest(CameraDevice.TEMPLATE_RECORD).apply { addTarget(reader.surface) }
                        session.setRepeatingRequest(wish.build(), null, handler)
                        answer(null)
                    } catch (_: IllegalStateException) {
                        // Closed meanwhile.
                    } catch (error: CameraAccessException) {
                        answer("The camera does not answer: ${error.message}")
                    }
                }

                override fun onConfigureFailed(session: CameraCaptureSession) = answer("The camera does not answer")
            }
            try {
                @Suppress("DEPRECATION")
                camera.createCaptureSession(listOf(reader.surface), waiting, handler)
            } catch (error: CameraAccessException) {
                answer("The camera does not answer: ${error.message}")
            }
        }

        override fun onDisconnected(camera: CameraDevice) {
            answer("Another app uses the camera")
            camera.close()
        }

        override fun onError(camera: CameraDevice, error: Int) {
            answer("The camera does not answer ($error)")
            camera.close()
        }

        private fun take() {
            val picture = try {
                reader.acquireLatestImage() ?: return
            } catch (_: IllegalStateException) {
                return
            }
            picture.use {
                val (y, u, v) = it.planes
                Bridge.nativeFrameTaken(
                    it.width, it.height, rotation(), it.timestamp,
                    y.buffer, y.rowStride, u.buffer, v.buffer, u.rowStride, u.pixelStride,
                )
            }
        }

        /** How far the picture has to be turned while the phone is held as it is. */
        private fun rotation(): Int {
            val built = traits.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 0
            @Suppress("DEPRECATION")
            val held = when (context.getSystemService(WindowManager::class.java).defaultDisplay.rotation) {
                Surface.ROTATION_90 -> 90
                Surface.ROTATION_180 -> 180
                Surface.ROTATION_270 -> 270
                else -> 0
            }
            return if (side == CameraCharacteristics.LENS_FACING_FRONT) (built + held) % 360 else (built - held + 360) % 360
        }

        fun close() {
            handler.post {
                isClosed = true
                camera?.close()
                reader.close()
                thread.quitSafely()
            }
        }
    }
}
