// For: dev.uxide.Database
// The native half of ../mod.rs.
package dev.uxide

import android.content.Context
import android.database.Cursor
import android.database.DatabaseErrorHandler
import android.database.sqlite.SQLiteCursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteProgram
import java.util.concurrent.Executors

/** SQLite databases in the app's own folder. */
class Database {
    private val open = HashMap<String, Sqlite>()

    /** Android's own one deletes a damaged file. The app hears of it instead, and the file stays. */
    private val keep = DatabaseErrorHandler { }

    /** One call after another, away from the main thread. */
    private val worker = Executors.newSingleThreadExecutor()

    fun run(call: Call) = worker.execute {
        try {
            val file = call.string("file")
            Sqlite.check(file)
            val database = open.getOrPut(file) {
                Sqlite.plain.add(file)
                System(call.activity.applicationContext.openOrCreateDatabase(file, Context.MODE_PRIVATE, null, keep))
            }
            call.reply(database.run(call.arguments.getJSONArray("steps")))
        } catch (error: Exception) {
            call.fail(error.message ?: error.toString())
        }
    }

    /** The SQLite that Android has built in. */
    private class System(private val database: SQLiteDatabase) : Sqlite() {
        override fun begin() = database.beginTransaction()

        override fun end(isDone: Boolean) {
            if (isDone) database.setTransactionSuccessful()
            database.endTransaction()
        }

        override fun execute(sql: String, values: List<Any?>) =
            database.compileStatement(sql).use { bind(it, values); it.execute() }

        override fun query(sql: String, values: List<Any?>): Cursor {
            // Android's own way takes only texts, and '5' is not 5 in a comparison.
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
}
