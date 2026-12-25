// For: dev.uxide.Files
// The native half of crates/uxide/src/device.rs.
package dev.uxide

import android.app.Activity
import android.content.Intent

/** Files the user picks, copied into the app's cache. */
class Files {
    fun pickFile(call: Call) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE)
        call.open(intent) { code, data ->
            val uri = data?.data
            if (code != Activity.RESULT_OK || uri == null) return@open call.reply(null)
            Picking.work(call) {
                val resolver = call.activity.contentResolver
                val file = Picking.fresh(call.activity, "")
                resolver.openInputStream(uri)!!.use { input -> file.outputStream().use { input.copyTo(it) } }
                Picking.answer(file, Picking.nameOf(call.activity, uri), resolver.getType(uri) ?: "application/octet-stream")
            }
        }
    }
}
