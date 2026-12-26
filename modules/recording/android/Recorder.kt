// For: dev.uxide.Recorder
package dev.uxide

import android.Manifest
import android.media.MediaRecorder
import android.os.Build
import java.io.File
import java.util.UUID

class Recorder {
    private var recorder: MediaRecorder? = null
    private var file: File? = null
    private var isAsking = false

    fun start(call: Call) {
        if (recorder != null || isAsking) return call.fail("A recording is running already")
        isAsking = true
        call.permissions(Manifest.permission.RECORD_AUDIO) { granted ->
            isAsking = false
            if (granted) begin(call) else call.fail("The app may not use the microphone")
        }
    }

    private fun begin(call: Call) {
        val context = call.activity
        val folder = File(context.cacheDir, "uxide").apply { mkdirs() }
        val file = File(folder, UUID.randomUUID().toString() + ".m4a")
        @Suppress("DEPRECATION")
        val recorder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) MediaRecorder(context) else MediaRecorder()
        try {
            recorder.setAudioSource(MediaRecorder.AudioSource.MIC)
            recorder.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
            recorder.setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
            recorder.setAudioSamplingRate(44100)
            recorder.setAudioEncodingBitRate(96000)
            recorder.setOutputFile(file.path)
            recorder.prepare()
            recorder.start()
        } catch (error: Exception) {
            recorder.release()
            return call.fail("The microphone does not answer: ${error.message}")
        }
        this.recorder = recorder
        this.file = file
        call.reply()
    }

    fun stop(call: Call) {
        val (recorder, file) = (recorder to file).also { recorder = null }
        if (recorder == null || file == null) return call.fail("Nothing is being recorded")
        try {
            recorder.stop()
        } catch (_: RuntimeException) {
            // Stopped before anything was heard.
            recorder.release()
            file.delete()
            return if (call.bool("keep")) call.fail("The recording was too short") else call.reply()
        }
        recorder.release()
        if (!call.bool("keep")) {
            file.delete()
            return call.reply()
        }
        call.reply(mapOf("url" to "file://" + file.path, "name" to "recording.m4a", "mime" to "audio/mp4", "size" to file.length()))
    }
}
