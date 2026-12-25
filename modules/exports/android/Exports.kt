// For: dev.uxide.Exports
// The native half of crates/uxide/src/device.rs.
package dev.uxide

import android.app.Activity
import android.content.ClipData
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.util.Base64
import java.io.File
import java.util.Locale
import java.util.UUID

/** Files the app hands out. */
class Exports {
    private fun bytes(call: Call) = Base64.decode(call.string("data"), Base64.DEFAULT)

    /** The file that Rust names by its address. */
    private fun source(call: Call): File {
        val file = File(Uri.parse(call.string("url")).path ?: "")
        if (!file.isFile) throw java.io.FileNotFoundException("${call.string("name")} is not there any more")
        return file
    }

    fun share(call: Call) = share(call) { it.writeBytes(bytes(call)) }

    fun shareFile(call: Call) = share(call) { source(call).copyTo(it) }

    fun save(call: Call) = save(call) { it.write(bytes(call)) }

    fun saveFile(call: Call) = save(call) { output -> source(call).inputStream().use { it.copyTo(output) } }

    /** Writes the file off the main thread, since it may be large, and then opens the dialog. */
    private fun share(call: Call, write: (File) -> Unit) = Thread {
        try {
            val folder = File(SharedFiles.folder(call.activity), UUID.randomUUID().toString()).apply { mkdirs() }
            val file = File(folder, call.string("name")).also(write)
            call.activity.runOnUiThread { open(call, file) }
        } catch (error: Exception) {
            call.fail(error.message ?: error.toString())
        }
    }.start()

    private fun open(call: Call, file: File) {
        val address = SharedFiles.address(call.activity, file)
        val send = Intent(Intent.ACTION_SEND)
            .setType(call.string("mime").ifEmpty { "application/octet-stream" })
            .putExtra(Intent.EXTRA_STREAM, address)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        // The preview in the share dialog may read the file only through this.
        send.clipData = ClipData.newRawUri(file.name, address)
        call.activity.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
        call.reply()
    }

    private fun save(call: Call, write: (java.io.OutputStream) -> Unit) {
        val create = Intent(Intent.ACTION_CREATE_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType(call.string("mime").ifEmpty { "application/octet-stream" })
            .putExtra(Intent.EXTRA_TITLE, call.string("name"))
        call.open(create) { code, data ->
            val target = data?.data
            if (code != Activity.RESULT_OK || target == null) return@open call.reply(false)
            Thread {
                try {
                    call.activity.contentResolver.openOutputStream(target, "wt")!!.use(write)
                    call.reply(true)
                } catch (error: Exception) {
                    call.fail(error.message ?: error.toString())
                }
            }.start()
        }
    }
}

/** Lets the app the user shares a file with read that file, and nothing else. */
class SharedFiles : ContentProvider() {
    override fun onCreate(): Boolean {
        // What was shared before this start is not needed any more.
        folder(context!!).deleteRecursively()
        return true
    }

    private fun file(uri: Uri): File {
        val folder = folder(context!!).canonicalFile
        val file = File(folder, uri.path ?: "").canonicalFile
        if (!file.startsWith(folder) || !file.isFile) throw java.io.FileNotFoundException(uri.toString())
        return file
    }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor =
        ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.MODE_READ_ONLY)

    override fun getType(uri: Uri): String =
        android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(file(uri).extension.lowercase(Locale.ROOT))
            ?: "application/octet-stream"

    /** The name and the size, which the other app shows. */
    override fun query(uri: Uri, wanted: Array<String>?, b: String?, c: Array<String>?, d: String?): Cursor {
        val file = file(uri)
        val columns = wanted ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        return MatrixCursor(columns).apply {
            addRow(columns.map {
                when (it) {
                    OpenableColumns.DISPLAY_NAME -> file.name
                    OpenableColumns.SIZE -> file.length()
                    else -> null
                }
            })
        }
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun update(uri: Uri, values: ContentValues?, a: String?, b: Array<String>?): Int = 0
    override fun delete(uri: Uri, a: String?, b: Array<String>?): Int = 0

    companion object {
        fun folder(context: Context) = File(context.cacheDir, "uxide-shared")

        fun address(context: Context, file: File): Uri = Uri.Builder()
            .scheme("content")
            .authority("${context.packageName}.uxide.shared")
            .appendPath(file.parentFile!!.name)
            .appendPath(file.name)
            .build()
    }
}
