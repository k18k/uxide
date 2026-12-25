// For: dev.uxide.Database
// The native half of crates/uxide/src/database.rs.
package dev.uxide

import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteCursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteProgram
import android.util.Base64
import java.util.Locale
import java.util.concurrent.Executors
import org.json.JSONArray
import org.json.JSONObject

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
            is JSONObject -> statement.bindBlob(index + 1, Base64.decode(value.getString(BYTES), Base64.DEFAULT))
            else -> statement.bindString(index + 1, value.toString())
        }
    }

    private fun column(cursor: Cursor, index: Int): Any = when (cursor.getType(index)) {
        Cursor.FIELD_TYPE_NULL -> JSONObject.NULL
        Cursor.FIELD_TYPE_INTEGER -> cursor.getLong(index)
        Cursor.FIELD_TYPE_FLOAT -> cursor.getDouble(index)
        Cursor.FIELD_TYPE_BLOB -> {
            // An empty one is null here.
            val bytes = cursor.getBlob(index) ?: ByteArray(0)
            JSONObject().put(BYTES, Base64.encodeToString(bytes, Base64.NO_WRAP))
        }
        else -> cursor.getString(index)
    }

    private companion object {
        /** The same as in crates/uxide/src/bytes.rs. */
        const val BYTES = "\$bytes"
    }
}
