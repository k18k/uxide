// For: dev.uxide.EncryptedDatabase
// The native half of ../encrypted.rs.
package dev.uxide

import android.database.Cursor
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.security.KeyStore
import java.security.SecureRandom
import java.util.concurrent.Executors
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import net.zetetic.database.DatabaseErrorHandler
import net.zetetic.database.sqlcipher.SQLiteCursor
import net.zetetic.database.sqlcipher.SQLiteDatabase
import net.zetetic.database.sqlcipher.SQLiteNotADatabaseException
import net.zetetic.database.sqlcipher.SQLiteProgram

/**
 * Databases that SQLCipher encrypts, each with a key of its own. The key is made
 * here and never leaves this file. It is kept beside the database, encrypted
 * with another one that never leaves the Keystore.
 */
class EncryptedDatabase {
    private class Problem(message: String) : Exception(message)

    private val open = HashMap<String, Encrypted>()

    /**
     * One call after another, away from the main thread, so that two of them at
     * the first start do not make two keys.
     */
    private val worker = Executors.newSingleThreadExecutor()

    private fun answer(call: Call, work: () -> Any?) = worker.execute {
        try {
            call.reply(work())
        } catch (error: Exception) {
            call.fail(error.message ?: error.toString())
        }
    }

    fun run(call: Call) = answer(call) {
        val file = call.string("file")
        val database = open.getOrPut(file) {
            val place = place(call, file)
            Encrypted(unlock(place, place, file, isNew = !place.exists()))
        }
        database.run(call.arguments.getJSONArray("steps"))
    }

    fun isLost(call: Call) = answer(call) {
        val place = place(call, call.string("file"))
        place.exists() && savedKey(place)?.also { it.fill(0) } == null
    }

    fun delete(call: Call) = answer(call) {
        val file = call.string("file")
        val place = place(call, file)
        open.remove(file)?.close()
        remove(beside(place, "new"))
        remove(place)
        remove(beside(place, "from"))
        // Last: without the file it opens nothing, and the file without it is lost.
        AtomicFile(beside(place, "key")).delete()
        null
    }

    fun encryptFrom(call: Call) = answer(call) {
        val file = call.string("file")
        val plain = call.string("plain")
        Sqlite.check(plain)
        encrypt(place(call, file), file, call.activity.getDatabasePath(plain), plain)
        null
    }

    // Files

    /**
     * A folder that Android never puts into a backup, with the keys in it: on
     * another phone nobody could read them, since their key stays in the Keystore.
     */
    private fun place(call: Call, file: String): File {
        Sqlite.check(file)
        val folder = File(call.activity.applicationContext.noBackupFilesDir, "uxide.encrypted")
        if (!folder.isDirectory && !folder.mkdirs()) throw IOException("could not create the folder for `$file`")
        return File(folder, file)
    }

    private fun beside(place: File, end: String) = File(place.path + "." + end)

    /** Removes a file, and a database with what SQLite has put beside it. */
    private fun remove(place: File) {
        if (place.exists()) SQLiteDatabase.deleteDatabase(place)
        if (place.exists()) throw IOException("could not delete `${place.name}`")
    }

    /** Opens `at` with the key of `place`, and makes the key for a new one only. */
    private fun unlock(at: File, place: File, file: String, isNew: Boolean): SQLiteDatabase {
        val key = savedKey(place) ?: if (isNew) newKey(place) else {
            throw Problem("the key of `$file` is not on this device any more, so the file cannot be read")
        }
        // Written like this, SQLCipher takes the key as it is, and not as a password.
        val raw = ByteArray(67)
        raw[0] = 'x'.code.toByte()
        raw[1] = '\''.code.toByte()
        key.forEachIndexed { index, byte ->
            raw[2 + 2 * index] = DIGITS[byte.toInt() shr 4 and 15].code.toByte()
            raw[3 + 2 * index] = DIGITS[byte.toInt() and 15].code.toByte()
        }
        raw[66] = '\''.code.toByte()
        key.fill(0)
        System.loadLibrary("sqlcipher")
        // The usual handler may delete a file that it cannot read.
        val keep = DatabaseErrorHandler { _, _ -> }
        try {
            // The first look into the file, which shows whether the key is right, is a part of this.
            return SQLiteDatabase.openDatabase(at.path, raw, null, SQLiteDatabase.CREATE_IF_NECESSARY, keep, null)
        } catch (_: SQLiteNotADatabaseException) {
            throw Problem("`$file` cannot be read with its key: it is damaged, or was made with another key")
        }
    }

    // A database that was not encrypted

    /**
     * The new file gets its name only when it is complete, and the old one goes
     * only after that. A note beside it says so, in case the app is closed in between.
     */
    private fun encrypt(place: File, file: String, source: File, plain: String) {
        val note = beside(place, "from")
        if (place.exists()) {
            if (note.exists() && note.readText() == plain) {
                remove(source)
                remove(note)
            } else if (source.exists()) {
                throw Problem("`$file` is there already, so `$plain` was not moved into it")
            }
            return
        }
        if (!source.exists()) return
        if (plain in Sqlite.plain) throw Problem("`$plain` is open: encrypt it before the first call of `Database` for it")
        val new = beside(place, "new")
        remove(new)
        val database = unlock(new, place, file, isNew = true)
        try {
            copy(source, database)
        } catch (error: Exception) {
            database.close()
            remove(new)
            throw error
        }
        database.close()
        FileOutputStream(new, true).use { it.fd.sync() }
        FileOutputStream(note).use { it.write(plain.toByteArray()); it.fd.sync() }
        if (!new.renameTo(place)) throw IOException("could not rename the new `$file`")
        remove(source)
        remove(note)
    }

    private fun copy(source: File, database: SQLiteDatabase) {
        fun first(sql: String) = database.rawQuery(sql, null as Array<String>?).use { if (it.moveToFirst()) it.getString(0) else null }
        database.execSQL("ATTACH DATABASE ? AS plain KEY ''", arrayOf<Any>(source.path))
        first("SELECT sqlcipher_export('main', 'plain')")
        // These are not in a table, so they are not copied.
        for (name in listOf("user_version", "application_id")) first("PRAGMA main.$name = ${first("PRAGMA plain.$name")}")
        fun count(of: String) = first("SELECT count(*) FROM $of.sqlite_master WHERE name NOT LIKE 'sqlite\\_%' ESCAPE '\\'")
        if (count("main") != count("plain") || first("PRAGMA main.quick_check") != "ok") {
            throw Problem("the copy is not complete, so the database stays as it was")
        }
        database.execSQL("DETACH DATABASE plain")
    }

    // Keys

    private fun keystore() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    /** Encrypts the others. Not the one of `Secrets`, whose values Rust can read. */
    private fun wrapping(): SecretKey {
        (keystore().getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        generator.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    /**
     * The key, or null if there is none that works. A Keystore that does not
     * answer is an error and not the same.
     */
    private fun savedKey(place: File): ByteArray? {
        val saved = AtomicFile(beside(place, "key"))
        if (!saved.baseFile.exists()) return null
        val bytes = saved.readFully()
        val wrapping = keystore().getKey(ALIAS, null) as? SecretKey ?: return null
        if (bytes.size != 12 + 32 + 16) return null
        return try {
            Cipher.getInstance(AES).apply { init(Cipher.DECRYPT_MODE, wrapping, GCMParameterSpec(128, bytes, 0, 12)) }
                .doFinal(bytes, 12, bytes.size - 12)
        } catch (_: AEADBadTagException) {
            null
        } catch (_: KeyPermanentlyInvalidatedException) {
            null
        }
    }

    private fun newKey(place: File): ByteArray {
        val key = ByteArray(32).also(SecureRandom()::nextBytes)
        val cipher = Cipher.getInstance(AES).apply { init(Cipher.ENCRYPT_MODE, wrapping()) }
        val bytes = cipher.iv + cipher.doFinal(key)
        // On the disk before the database is there: a file without a key would be lost.
        val saved = AtomicFile(beside(place, "key"))
        val stream = saved.startWrite()
        try {
            stream.write(bytes)
            saved.finishWrite(stream)
        } catch (error: IOException) {
            saved.failWrite(stream)
            throw error
        }
        return key
    }

    /** SQLCipher, which has the functions of Android's SQLite. */
    private class Encrypted(private val database: SQLiteDatabase) : Sqlite() {
        fun close() = database.close()

        override fun begin() = database.beginTransaction()

        override fun end(isDone: Boolean) {
            if (isDone) database.setTransactionSuccessful()
            database.endTransaction()
        }

        override fun execute(sql: String, values: List<Any?>) =
            database.compileStatement(sql).use { bind(it, values); it.execute() }

        override fun query(sql: String, values: List<Any?>): Cursor {
            val factory = SQLiteDatabase.CursorFactory { _, driver, table, query ->
                bind(query, values)
                SQLiteCursor(driver, table, query)
            }
            return database.rawQueryWithFactory(factory, sql, null, "")
        }

        private fun bind(statement: SQLiteProgram, values: List<Any?>) = values.forEachIndexed { index, value ->
            when (value) {
                null -> statement.bindNull(index + 1)
                is Long -> statement.bindLong(index + 1, value)
                is Double -> statement.bindDouble(index + 1, value)
                is ByteArray -> statement.bindBlob(index + 1, value)
                else -> statement.bindString(index + 1, value.toString())
            }
        }
    }

    private companion object {
        const val ALIAS = "uxide.encrypted"
        const val AES = "AES/GCM/NoPadding"
        const val DIGITS = "0123456789abcdef"
    }
}
