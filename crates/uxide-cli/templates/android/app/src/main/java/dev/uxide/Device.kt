package dev.uxide

import android.Manifest
import android.app.Activity
import android.app.AlarmManager
import android.app.DatePickerDialog
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.TimePickerDialog
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.database.Cursor
import android.database.MatrixCursor
import android.database.sqlite.SQLiteCursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteProgram
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.os.Build
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.text.format.DateFormat
import android.util.Base64
import java.io.File
import java.security.KeyStore
import java.util.Locale
import java.util.UUID
import java.util.concurrent.Executors
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlin.math.max
import org.json.JSONArray
import org.json.JSONObject

// The native half of crates/uxide/src/device.rs, written like the modules of an app.

/** Whether the app's manifest lists a permission. */
private fun lists(context: Context, permission: String): Boolean =
    context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS)
        .requestedPermissions?.contains(permission) == true

/** Secrets in the app's preferences, encrypted with a key that never leaves the Keystore. */
class Secrets {
    private fun preferences(call: Call) = call.activity.getSharedPreferences("uxide.secrets", Context.MODE_PRIVATE)

    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey("uxide", null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        val purposes = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        generator.init(
            KeyGenParameterSpec.Builder("uxide", purposes)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    fun get(call: Call) {
        val saved = preferences(call).getString(call.string("key"), null) ?: return call.reply(null)
        val value = try {
            val bytes = Base64.decode(saved, Base64.NO_WRAP)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, bytes, 0, 12))
            String(cipher.doFinal(bytes, 12, bytes.size - 12))
        } catch (_: java.security.GeneralSecurityException) {
            // Restored from a backup onto another device: the key is not there.
            null
        }
        call.reply(value)
    }

    fun set(call: Call) {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val bytes = cipher.iv + cipher.doFinal(call.string("value").toByteArray())
        preferences(call).edit().putString(call.string("key"), Base64.encodeToString(bytes, Base64.NO_WRAP)).apply()
        call.reply()
    }

    fun remove(call: Call) {
        preferences(call).edit().remove(call.string("key")).apply()
        call.reply()
    }
}

/** Notifications the app plans itself. */
class Notifications {
    fun ask(call: Call) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return call.reply(true)
        val permission = Manifest.permission.POST_NOTIFICATIONS
        if (!lists(call.activity, permission)) {
            return call.fail("add \"$permission\" to `permissions` under [android] in uxide.toml")
        }
        call.permissions(permission) { granted -> call.reply(granted) }
    }

    private fun later(context: Context, id: String, intent: Intent, flags: Int): PendingIntent? =
        PendingIntent.getBroadcast(context, id.hashCode(), intent, flags or PendingIntent.FLAG_IMMUTABLE)

    fun show(call: Call) {
        val context = call.activity.applicationContext
        val id = call.string("id")
        val intent = Intent(context, NotificationReceiver::class.java)
            .putExtra("id", id)
            .putExtra("title", call.string("title"))
            .putExtra("text", call.string("text"))
        if (!call.arguments.isNull("link")) intent.putExtra("link", call.string("link"))
        val seconds = call.long("seconds")
        if (seconds <= 0) {
            NotificationReceiver.show(context, intent)
        } else {
            val alarms = context.getSystemService(AlarmManager::class.java)
            val time = SystemClock.elapsedRealtime() + seconds * 1000
            // Not to the second: exact alarms need a permission of their own.
            alarms.setAndAllowWhileIdle(
                AlarmManager.ELAPSED_REALTIME_WAKEUP, time, later(context, id, intent, PendingIntent.FLAG_UPDATE_CURRENT)!!,
            )
        }
        call.reply()
    }

    fun cancel(call: Call) {
        val context = call.activity.applicationContext
        val id = call.string("id")
        later(context, id, Intent(context, NotificationReceiver::class.java), PendingIntent.FLAG_NO_CREATE)?.let {
            context.getSystemService(AlarmManager::class.java).cancel(it)
            it.cancel()
        }
        context.getSystemService(NotificationManager::class.java).cancel(id, 0)
        call.reply()
    }
}

/** Shows a notification when its time has come. */
class NotificationReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = show(context, intent)

    companion object {
        fun show(context: Context, content: Intent) {
            val manager = context.getSystemService(NotificationManager::class.java)
            val name = context.applicationInfo.loadLabel(context.packageManager)
            manager.createNotificationChannel(NotificationChannel("uxide", name, NotificationManager.IMPORTANCE_DEFAULT))
            val id = content.getStringExtra("id") ?: ""
            val open = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
            content.getStringExtra("link")?.let { open.data = Uri.parse(it) }
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            val notification = Notification.Builder(context, "uxide")
                .setSmallIcon(context.resources.getIdentifier("uxide_notification", "drawable", context.packageName))
                .setContentTitle(content.getStringExtra("title"))
                .setContentText(content.getStringExtra("text"))
                .setStyle(Notification.BigTextStyle().bigText(content.getStringExtra("text")))
                .setContentIntent(PendingIntent.getActivity(context, id.hashCode(), open, flags))
                .setAutoCancel(true)
                .build()
            manager.notify(id, 0, notification)
        }
    }
}

/** Photos and files the user picks, copied into the app's cache. */
class Files {
    fun pickPhoto(call: Call) {
        val intent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            Intent(MediaStore.ACTION_PICK_IMAGES).setType("image/*")
        } else {
            Intent(Intent.ACTION_GET_CONTENT).setType("image/*").addCategory(Intent.CATEGORY_OPENABLE)
        }
        call.open(intent) { code, data ->
            val uri = data?.data
            if (code != Activity.RESULT_OK || uri == null) call.reply(null)
            else work(call) { photo(call.activity, uri, nameOf(call.activity, uri)) }
        }
    }

    fun takePhoto(call: Call) {
        // An app that lists the permission needs it here; one that does not, needs nothing.
        if (lists(call.activity, Manifest.permission.CAMERA)) {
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
                else work(call) { photo(call.activity, Uri.fromFile(CameraFiles.file(call.activity)), "photo.jpg") }
            }
        } catch (_: ActivityNotFoundException) {
            pickPhoto(call)
        }
    }

    fun pickFile(call: Call) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE)
        call.open(intent) { code, data ->
            val uri = data?.data
            if (code != Activity.RESULT_OK || uri == null) return@open call.reply(null)
            work(call) {
                val resolver = call.activity.contentResolver
                val file = fresh(call.activity, "")
                resolver.openInputStream(uri)!!.use { input -> file.outputStream().use { input.copyTo(it) } }
                answer(file, nameOf(call.activity, uri), resolver.getType(uri) ?: "application/octet-stream")
            }
        }
    }

    /** Runs off the main thread; copying a file can take a while. */
    private fun work(call: Call, run: () -> Map<String, Any>) = Thread {
        try {
            call.reply(run())
        } catch (error: Throwable) {
            call.fail(error.message ?: error.toString())
        }
    }.start()

    private fun fresh(context: Context, ending: String): File {
        val folder = File(context.cacheDir, "uxide").apply { mkdirs() }
        return File(folder, UUID.randomUUID().toString() + ending)
    }

    private fun answer(file: File, name: String, mime: String): Map<String, Any> =
        mapOf("url" to "file://" + file.path, "name" to name, "mime" to mime, "size" to file.length())

    private fun nameOf(context: Context, uri: Uri): String =
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        } ?: "file"

    /** Writes the photo as an upright JPEG that is not larger than needed. */
    private fun photo(context: Context, uri: Uri, name: String): Map<String, Any> {
        val open = { context.contentResolver.openInputStream(uri)!! }
        val turn = open().use { ExifInterface(it) }
            .getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        open().use { BitmapFactory.decodeStream(it, null, bounds) }
        val longest = max(bounds.outWidth, bounds.outHeight)
        val options = BitmapFactory.Options()
        // Halves the size while reading, as long as enough is left.
        while (longest / (options.inSampleSize.coerceAtLeast(1) * 2) >= 2560) {
            options.inSampleSize = options.inSampleSize.coerceAtLeast(1) * 2
        }
        val read = open().use { BitmapFactory.decodeStream(it, null, options) } ?: error("the photo could not be read")
        val matrix = Matrix()
        val shrink = minOf(1f, 2560f / max(read.width, read.height))
        matrix.postScale(shrink, shrink)
        when (turn) {
            ExifInterface.ORIENTATION_ROTATE_90 -> matrix.postRotate(90f)
            ExifInterface.ORIENTATION_ROTATE_180 -> matrix.postRotate(180f)
            ExifInterface.ORIENTATION_ROTATE_270 -> matrix.postRotate(270f)
            ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> matrix.postScale(-1f, 1f)
        }
        val upright = Bitmap.createBitmap(read, 0, 0, read.width, read.height, matrix, true)
        val file = fresh(context, ".jpg")
        file.outputStream().use { upright.compress(Bitmap.CompressFormat.JPEG, 85, it) }
        return answer(file, name.substringBeforeLast('.') + ".jpg", "image/jpeg")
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

/** The calendar and the clock of the system. */
class Dates {
    private val style
        get() = if (Bridge.dark) android.R.style.Theme_Material_Dialog_Alert else android.R.style.Theme_Material_Light_Dialog_Alert

    fun pickDate(call: Call) {
        val (year, month, day) = call.string("start").split("-").map { it.toInt() }
        var answer: String? = null
        val picked = DatePickerDialog.OnDateSetListener { _, y, m, d ->
            answer = String.format(Locale.US, "%04d-%02d-%02d", y, m + 1, d)
        }
        val dialog = DatePickerDialog(call.activity, style, picked, year, month - 1, day)
        // However it is closed, there is an answer.
        dialog.setOnDismissListener { call.reply(answer) }
        dialog.show()
    }

    fun pickTime(call: Call) {
        val (hour, minute) = call.string("start").split(":").map { it.toInt() }
        var answer: String? = null
        val picked = TimePickerDialog.OnTimeSetListener { _, h, m -> answer = String.format(Locale.US, "%02d:%02d", h, m) }
        val dialog = TimePickerDialog(call.activity, style, picked, hour, minute, DateFormat.is24HourFormat(call.activity))
        dialog.setOnDismissListener { call.reply(answer) }
        dialog.show()
    }
}

/** SQLite databases in the app's own folder. */
class Database {
    private val open = HashMap<String, SQLiteDatabase>()

    /** One call after another, away from the main thread. */
    private val worker = Executors.newSingleThreadExecutor()

    fun run(call: Call) = worker.execute {
        try {
            val file = call.string("file")
            require(file.isNotEmpty() && '/' !in file) { "`$file` is not a file name" }
            val database = open.getOrPut(file) {
                call.activity.applicationContext.openOrCreateDatabase(file, Context.MODE_PRIVATE, null)
            }
            val steps = call.arguments.getJSONArray("steps")
            val answers = JSONArray()
            database.beginTransaction()
            try {
                for (index in 0 until steps.length()) answers.put(run(steps.getJSONObject(index), database))
                database.setTransactionSuccessful()
            } finally {
                database.endTransaction()
            }
            call.reply(answers)
        } catch (error: Exception) {
            call.fail(error.message ?: error.toString())
        }
    }

    private fun run(step: JSONObject, database: SQLiteDatabase): JSONArray {
        val sql = step.getString("sql")
        val values = step.getJSONArray("values")
        val rows = JSONArray()
        val first = sql.trimStart().takeWhile { it.isLetter() }.uppercase(Locale.ROOT)
        val returns = first in setOf("SELECT", "WITH", "PRAGMA", "VALUES", "EXPLAIN") ||
            Regex("\\bRETURNING\\b", RegexOption.IGNORE_CASE).containsMatchIn(sql)
        if (!returns) {
            database.compileStatement(sql).use { bind(it, values); it.execute() }
            return rows
        }
        // Android's own way takes only texts, and '5' is not 5 in a comparison.
        val factory = SQLiteDatabase.CursorFactory { _, driver, table, query ->
            bind(query, values)
            SQLiteCursor(driver, table, query)
        }
        database.rawQueryWithFactory(factory, sql, null, "").use { cursor ->
            while (cursor.moveToNext()) {
                rows.put(JSONArray().also { row -> repeat(cursor.columnCount) { row.put(column(cursor, it)) } })
            }
        }
        return rows
    }

    private fun bind(statement: SQLiteProgram, values: JSONArray) {
        for (index in 0 until values.length()) when (val value = values.get(index)) {
            JSONObject.NULL -> statement.bindNull(index + 1)
            is Int, is Long -> statement.bindLong(index + 1, (value as Number).toLong())
            is Number -> statement.bindDouble(index + 1, value.toDouble())
            else -> statement.bindString(index + 1, value.toString())
        }
    }

    private fun column(cursor: Cursor, index: Int): Any = when (cursor.getType(index)) {
        Cursor.FIELD_TYPE_NULL -> JSONObject.NULL
        Cursor.FIELD_TYPE_INTEGER -> cursor.getLong(index)
        Cursor.FIELD_TYPE_FLOAT -> cursor.getDouble(index)
        Cursor.FIELD_TYPE_BLOB -> String(cursor.getBlob(index))
        else -> cursor.getString(index)
    }
}
