// For: dev.uxide.Database dev.uxide.EncryptedDatabase
// A part of the native half of ../mod.rs: running statements.
package dev.uxide

import android.database.Cursor
import android.util.Base64
import java.util.Locale
import org.json.JSONArray
import org.json.JSONObject

/** An open database, of Android's SQLite or of SQLCipher: they have the same functions, but no type in common. */
internal abstract class Sqlite {
    protected abstract fun begin()
    protected abstract fun end(isDone: Boolean)
    protected abstract fun execute(sql: String, values: List<Any?>)
    protected abstract fun query(sql: String, values: List<Any?>): Cursor

    /** Runs the statements in one transaction, and returns the rows of each. */
    fun run(steps: JSONArray): JSONArray {
        val answers = JSONArray()
        var isDone = false
        begin()
        try {
            for (index in 0 until steps.length()) answers.put(run(steps.getJSONObject(index)))
            isDone = true
        } finally {
            end(isDone)
        }
        return answers
    }

    private fun run(step: JSONObject): JSONArray {
        val sql = step.getString("sql")
        val values = step.getJSONArray("values").let { all -> (0 until all.length()).map { value(all.get(it)) } }
        val rows = JSONArray()
        val first = sql.trimStart().takeWhile { it.isLetter() }.uppercase(Locale.ROOT)
        val returns = first in setOf("SELECT", "WITH", "PRAGMA", "VALUES", "EXPLAIN") ||
            Regex("\\bRETURNING\\b", RegexOption.IGNORE_CASE).containsMatchIn(sql)
        if (!returns) {
            execute(sql, values)
            return rows
        }
        query(sql, values).use { cursor ->
            while (cursor.moveToNext()) {
                rows.put(JSONArray().also { row -> repeat(cursor.columnCount) { row.put(column(cursor, it)) } })
            }
        }
        return rows
    }

    /** Null, a Long, a Double, a ByteArray or a String. */
    private fun value(sent: Any): Any? = when (sent) {
        JSONObject.NULL -> null
        is Int, is Long -> (sent as Number).toLong()
        is Number -> sent.toDouble()
        is JSONObject -> Base64.decode(sent.getString(BYTES), Base64.DEFAULT)
        else -> sent.toString()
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

    companion object {
        /** The same as in crates/uxide/src/bytes.rs. */
        private const val BYTES = "\$bytes"

        /** The files that `Database` has open: they cannot be moved then. */
        val plain: MutableSet<String> = java.util.Collections.synchronizedSet(HashSet())

        fun check(file: String) = require(file.isNotEmpty() && '/' !in file) { "`$file` is not a file name" }
    }
}
