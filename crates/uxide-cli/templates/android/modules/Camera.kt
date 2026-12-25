// For: dev.uxide.Camera
// The native half of crates/uxide/src/device.rs.
package dev.uxide

import android.Manifest
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.database.Cursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.MediaStore
import java.io.File

/** Photos the user takes. */
class Camera {
    fun takePhoto(call: Call) {
        // An app that lists the permission needs it here; one that does not, needs nothing.
        if (Modules.lists(call.activity, Manifest.permission.CAMERA)) {
            call.permissions(Manifest.permission.CAMERA) { granted -> if (granted) camera(call) else call.reply(null) }
        } else {
            camera(call)
        }
    }

    private fun camera(call: Call) {
        val target = Uri.parse("content://${call.activity.packageName}.uxide.camera/photo.jpg")
        CameraFiles.file(call.activity).delete()
        val intent = Intent(MediaStore.ACTION_IMAGE_CAPTURE)
            .putExtra(MediaStore.EXTRA_OUTPUT, target)
            .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        try {
            call.open(intent) { code, _ ->
                if (code != Activity.RESULT_OK) call.reply(null)
                else Picking.work(call) { Picking.photo(call.activity, Uri.fromFile(CameraFiles.file(call.activity)), "photo.jpg") }
            }
        } catch (_: ActivityNotFoundException) {
            Photos().pickPhoto(call)
        }
    }
}

/** The one file the camera app may write to. */
class CameraFiles : ContentProvider() {
    override fun onCreate(): Boolean = true

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor =
        ParcelFileDescriptor.open(file(context!!), ParcelFileDescriptor.parseMode(mode))

    override fun getType(uri: Uri): String = "image/jpeg"
    override fun query(uri: Uri, a: Array<String>?, b: String?, c: Array<String>?, d: String?): Cursor? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun update(uri: Uri, values: ContentValues?, a: String?, b: Array<String>?): Int = 0
    override fun delete(uri: Uri, a: String?, b: Array<String>?): Int = 0

    companion object {
        fun file(context: Context) = File(context.cacheDir, "uxide-camera.jpg")
    }
}
