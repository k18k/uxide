package dev.uxide

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Handler
import android.os.Looper
import android.view.View
import org.json.JSONArray
import org.json.JSONObject

/**
 * One call from Rust to a function of a native module.
 *
 * Read the arguments by their names, then answer once with [reply] or [fail].
 * A function that returns `Events` in Rust may reply many times, and gets
 * [onCancel] when nobody listens any more. Any thread will do.
 */
class Call internal constructor(
    /** Of the app, for what needs no screen. */
    val context: Context,
    private val screen: Activity?,
    private val id: Long,
    val arguments: JSONObject,
) {
    /** The screen of the app. A message of a server can start the app without one; the call fails then. */
    val activity: Activity get() = screen ?: error("this needs the app on the screen")

    private var cancelled: (() -> Unit)? = null

    /** Whether nobody listens any more. */
    internal var isOver = false
        private set

    fun string(name: String): String = arguments.optString(name)
    fun int(name: String): Int = arguments.optInt(name)
    fun long(name: String): Long = arguments.optLong(name)
    fun double(name: String): Double = arguments.optDouble(name, 0.0)
    fun bool(name: String): Boolean = arguments.optBoolean(name)

    /** The view of an element, given as an `ElementRef`; null once it is gone. */
    fun view(name: String): View? = arguments.optJSONObject(name)?.let { Bridge.element(it.optLong("\$element")) }

    /** Answers with a text, a number, a boolean, a list, a map, a JSON value or nothing. */
    fun reply(value: Any? = null) = send(JSONObject().put("Ok", plain(value)))

    fun fail(message: String) = send(JSONObject().put("Err", message))

    /** Runs when Rust stops listening: stop sensors, close connections. */
    fun onCancel(stop: () -> Unit) {
        // It may have ended while the user was asked for a permission.
        if (isOver) stop() else cancelled = stop
    }

    internal fun cancel() {
        isOver = true
        cancelled?.invoke()
        cancelled = null
    }

    /** Opens another activity and hands over what it returned. */
    fun open(intent: Intent, result: (code: Int, data: Intent?) -> Unit) = Modules.open(activity, intent, result)

    /** Asks the user for permissions, unless the app has them. They must be in the manifest too. */
    fun permissions(vararg names: String, result: (granted: Boolean) -> Unit) = Modules.permissions(activity, names, result)

    private fun plain(value: Any?): Any = when (value) {
        null, Unit -> JSONObject.NULL
        is Map<*, *> -> JSONObject().also { json -> value.forEach { (key, item) -> json.put(key.toString(), plain(item)) } }
        is Iterable<*> -> JSONArray().also { json -> value.forEach { json.put(plain(it)) } }
        is Boolean, is Number, is String, is JSONObject, is JSONArray -> value
        else -> value.toString()
    }

    private fun send(answer: JSONObject) {
        val text = answer.toString()
        if (Looper.myLooper() == Looper.getMainLooper()) Bridge.nativeEvent(id, text, 0.0)
        else Handler(Looper.getMainLooper()).post { Bridge.nativeEvent(id, text, 0.0) }
    }
}

/** Finds the module a call from Rust is for: a class with functions like `fun unlock(call: Call)`. */
internal object Modules {
    /** Whether the app's manifest lists a permission. */
    fun lists(context: Context, permission: String): Boolean =
        context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS)
            .requestedPermissions?.contains(permission) == true

    /** Takes a link that a module waits for; the app does not see it then. */
    var catchLink: ((String) -> Boolean)? = null

    private val modules = HashMap<String, Any>()
    private val running = HashMap<Long, Call>()
    private val results = HashMap<Int, (Int, Intent?) -> Unit>()
    private val permissions = HashMap<Int, (Boolean) -> Unit>()
    private var lastRequest = 0x4b00

    fun call(context: Context, screen: Activity?, request: String, id: Long) {
        val (name, function, arguments) = request.split("\n", limit = 3)
        val call = Call(context, screen, id, JSONObject(arguments))
        running[id] = call
        try {
            val module = modules.getOrPut(name) { Class.forName(name).getDeclaredConstructor().newInstance() }
            module.javaClass.getMethod(function, Call::class.java).invoke(module, call)
        } catch (_: ClassNotFoundException) {
            // One that is built on a library of others is only in an app that called it when it was built.
            call.fail(
                if (name.startsWith("dev.uxide.")) "the app did not use this when it was built: stop `uxide run` and start it again"
                else "there is no Kotlin class `$name`. Its file belongs in the android folder.",
            )
        } catch (_: NoSuchMethodException) {
            call.fail("the Kotlin class `$name` has no `fun $function(call: Call)`")
        } catch (error: java.lang.reflect.InvocationTargetException) {
            call.fail(error.targetException.toString())
        } catch (error: Exception) {
            call.fail(error.toString())
        }
    }

    fun cancel(id: Long) {
        running.remove(id)?.cancel()
    }

    @Suppress("DEPRECATION")
    fun open(activity: Activity, intent: Intent, result: (Int, Intent?) -> Unit) {
        val request = ++lastRequest
        results[request] = result
        activity.startActivityForResult(intent, request)
    }

    fun permissions(activity: Activity, names: Array<out String>, result: (Boolean) -> Unit) {
        if (names.all { activity.checkSelfPermission(it) == PackageManager.PERMISSION_GRANTED }) return result(true)
        // `Permission::access` tells a "no" from a question that was never asked.
        activity.getSharedPreferences("uxide.asked", Context.MODE_PRIVATE).edit().also { asked ->
            names.forEach { asked.putBoolean(it, true) }
        }.apply()
        val request = ++lastRequest
        permissions[request] = result
        activity.requestPermissions(names, request)
    }

    fun onResult(request: Int, code: Int, data: Intent?) {
        results.remove(request)?.invoke(code, data)
    }

    fun onPermissions(request: Int, granted: IntArray) {
        permissions.remove(request)?.invoke(granted.isNotEmpty() && granted.all { it == PackageManager.PERMISSION_GRANTED })
    }
}
