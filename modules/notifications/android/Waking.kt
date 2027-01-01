// For: dev.uxide.Waking
// The native half of `Notifications::on_wake` in ../mod.rs.
package dev.uxide

import android.content.Context
import android.os.Handler
import android.os.Looper
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.json.JSONObject

/** Lets the app look at a message before anybody sees it. [PushService] finds it by its name. */
class Waking : (Context, JSONObject) -> JSONObject? {
    /** Only there for the name: an app that calls it has this file. */
    fun ready(call: Call) = call.reply()

    /** Waits for the answer, on the thread of Firebase, which keeps the app awake for so long. */
    override fun invoke(context: Context, message: JSONObject): JSONObject? {
        val waiting = CountDownLatch(1)
        val main = Handler(Looper.getMainLooper())
        var answer: JSONObject? = null
        main.post {
            Bridge.wakeFor(context, "push", message) {
                answer = it
                // The module for calls is only in an app that uses it.
                it.optJSONObject("ring")?.let { ring ->
                    Class.forName("dev.uxide.Ringing").getMethod("ring", Context::class.java, JSONObject::class.java)
                        .invoke(null, context, ring)
                }
                waiting.countDown()
            }
        }
        // Firebase gives 20 seconds.
        waiting.await(18, TimeUnit.SECONDS)
        return answer
    }
}
