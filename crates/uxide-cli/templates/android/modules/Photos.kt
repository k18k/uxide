// For: dev.uxide.Photos dev.uxide.Camera
// The native half of crates/uxide/src/device.rs.
package dev.uxide

import android.app.Activity
import android.content.Intent
import android.os.Build
import android.provider.MediaStore

/** Photos the user picks, copied into the app's cache. */
class Photos {
    fun pickPhoto(call: Call) {
        val intent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            Intent(MediaStore.ACTION_PICK_IMAGES).setType("image/*")
        } else {
            Intent(Intent.ACTION_GET_CONTENT).setType("image/*").addCategory(Intent.CATEGORY_OPENABLE)
        }
        call.open(intent) { code, data ->
            val uri = data?.data
            if (code != Activity.RESULT_OK || uri == null) call.reply(null)
            else Picking.work(call) { Picking.photo(call.activity, uri, Picking.nameOf(call.activity, uri)) }
        }
    }
}
