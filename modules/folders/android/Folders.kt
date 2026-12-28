// For: dev.uxide.Folders
// The native half of ../mod.rs.
package dev.uxide

import android.app.Activity
import android.content.Intent
import android.database.ContentObserver
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.util.Base64
import java.io.IOException
import java.util.concurrent.Executors
import org.json.JSONArray

/** A folder that the user has chosen. Android keeps the right to it until they take it back. */
class Folders {
    private class Found(val id: String, val name: String, val size: Long, val changed: Long, val type: String)

    /** One call after another, away from the main thread: a folder may be in the cloud. */
    private val worker = Executors.newSingleThreadExecutor()

    private fun answer(call: Call, work: () -> Any?) = worker.execute {
        try {
            call.reply(work())
        } catch (_: SecurityException) {
            call.fail("The app may not use this folder any more")
        } catch (error: Exception) {
            call.fail(error.message ?: error.toString())
        }
    }

    fun pick(call: Call) = call.open(Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)) { code, data ->
        val folder = data?.data
        if (code != Activity.RESULT_OK || folder == null) return@open call.reply(null)
        answer(call) {
            val rights = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
            call.activity.contentResolver.takePersistableUriPermission(folder, rights)
            folder.toString()
        }
    }

    private fun tree(call: Call): Uri = Uri.parse(call.string("folder"))

    private fun children(tree: Uri): Uri =
        DocumentsContract.buildChildDocumentsUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))

    private fun document(tree: Uri, id: String): Uri = DocumentsContract.buildDocumentUriUsingTree(tree, id)

    private fun all(call: Call): List<Found> {
        val columns = arrayOf(
            Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_SIZE,
            Document.COLUMN_LAST_MODIFIED, Document.COLUMN_MIME_TYPE,
        )
        val rows = call.activity.contentResolver.query(children(tree(call)), columns, null, null, null)
            ?: throw IOException("The folder is not there")
        return rows.use {
            generateSequence { if (it.moveToNext()) it else null }
                .map { Found(it.getString(0), it.getString(1) ?: "", it.getLong(2), it.getLong(3), it.getString(4) ?: "") }
                .toList()
        }
    }

    /** A name that does not lead out of the folder. */
    private fun name(call: Call, argument: String = "name"): String {
        val name = call.string(argument)
        if (name.isEmpty() || name == "." || name == ".." || name.any { it == '/' || it.code == 0 }) {
            throw IOException("`$name` is not a file name")
        }
        return name
    }

    private fun find(call: Call, name: String): Uri? =
        all(call).find { it.name == name && it.type != Document.MIME_TYPE_DIR }?.let { document(tree(call), it.id) }

    private fun get(call: Call, name: String) = find(call, name) ?: throw IOException("There is no file `$name`")

    fun files(call: Call) = answer(call) {
        val ends = call.arguments.getJSONArray("ends").let { ends -> (0 until ends.length()).map(ends::getString) }
        val files = all(call).filter { file ->
            file.type != Document.MIME_TYPE_DIR && !file.name.startsWith(".") && (ends.isEmpty() || ends.any(file.name::endsWith))
        }
        JSONArray(files.map { JSONArray(listOf(it.name, it.size, it.changed)) })
    }

    fun read(call: Call) = answer(call) {
        val stream = call.activity.contentResolver.openInputStream(get(call, name(call)))
        Base64.encodeToString((stream ?: throw IOException("The file cannot be read")).use { it.readBytes() }, Base64.NO_WRAP)
    }

    fun write(call: Call) = answer(call) {
        val resolver = call.activity.contentResolver
        val tree = tree(call)
        val name = name(call)
        val contents = Base64.decode(call.string("contents"), Base64.DEFAULT)
        val parent = document(tree, DocumentsContract.getTreeDocumentId(tree))
        fun fill(file: Uri) {
            val stream = resolver.openOutputStream(file, "wt") ?: throw IOException("The file cannot be written")
            stream.use { it.write(contents) }
        }
        fun create(name: String) = DocumentsContract.createDocument(resolver, parent, "application/octet-stream", name)
            ?: throw IOException("The file cannot be made")
        val old = find(call, name)
        if (old == null) {
            fill(create(name))
            return@answer null
        }
        // Into another file first, so that the old one stays whole until the new one is.
        val new = create("$name.new")
        try {
            fill(new)
        } catch (error: Exception) {
            DocumentsContract.deleteDocument(resolver, new)
            throw error
        }
        try {
            DocumentsContract.deleteDocument(resolver, old)
            DocumentsContract.renameDocument(resolver, new, name)
        } catch (_: UnsupportedOperationException) {
            // A cloud that cannot rename keeps versions of its own.
            fill(find(call, name) ?: create(name))
            DocumentsContract.deleteDocument(resolver, new)
        }
        null
    }

    fun rename(call: Call) = answer(call) {
        val name = name(call)
        val new = name(call, "new_name")
        // Android would give it a number.
        if (!name.equals(new, ignoreCase = true) && all(call).any { it.name == new }) {
            throw IOException("There is a file `$new` already")
        }
        val resolver = call.activity.contentResolver
        var file = get(call, name)
        // With only other cases of the letters, the file itself would be in the way.
        if (name != new && name.equals(new, ignoreCase = true)) file = DocumentsContract.renameDocument(resolver, file, "$new.new") ?: file
        DocumentsContract.renameDocument(resolver, file, new)
        null
    }

    /** Android has no trash that every app reaches. */
    fun remove(call: Call) = answer(call) {
        DocumentsContract.deleteDocument(call.activity.contentResolver, get(call, name(call)))
        null
    }

    fun changes(call: Call) {
        val main = Handler(Looper.getMainLooper())
        val tell = Runnable { call.reply() }
        val observer = object : ContentObserver(main) {
            // Several changes at once are told once.
            override fun onChange(isOwn: Boolean) {
                main.removeCallbacks(tell)
                main.postDelayed(tell, 150)
            }
        }
        worker.execute {
            // The system looks at the folder for as long as somebody has it open.
            val columns = arrayOf(Document.COLUMN_DOCUMENT_ID)
            val rows = try {
                call.activity.contentResolver.query(children(tree(call)), columns, null, null, null)
            } catch (_: Exception) {
                null
            }
            rows?.registerContentObserver(observer)
            call.onCancel {
                main.removeCallbacks(tell)
                rows?.unregisterContentObserver(observer)
                rows?.close()
            }
        }
    }
}
