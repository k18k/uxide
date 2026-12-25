package dev.uxide

import android.Manifest
import android.app.Activity
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.database.Cursor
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
import android.util.Base64
import java.io.File
import java.security.KeyStore
import java.util.UUID
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlin.math.max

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
