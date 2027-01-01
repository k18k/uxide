// For: dev.uxide.Push
// The native half of `Notifications::register` in ../mod.rs, built on Firebase Cloud Messaging.
package dev.uxide

import android.app.ActivityManager
import android.content.Context
import android.os.Handler
import android.os.Looper
import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.installations.FirebaseInstallations
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import org.json.JSONObject

/** Messages that a server sends through Google. */
class Push {
    fun register(call: Call) {
        val context = call.context
        if (!start(context)) {
            return call.fail(
                "the app has no google-services.json: name the file of your Firebase project with `google_services` " +
                    "under [android] in uxide.toml",
            )
        }
        Shown.ask(call) { granted ->
            if (!granted) return@ask call.fail("the user does not allow notifications")
            // Firebase shows some messages itself, and only in a channel that is there.
            Shown.channel(context)
            remember(context, true)
            // From now on it may look after the token by itself, also at the next start.
            // Not on the main thread: when it has a token already, it waits there for the network.
            Thread {
                val problem = runCatching { FirebaseMessaging.getInstance().isAutoInitEnabled = true }.exceptionOrNull()
                Handler(Looper.getMainLooper()).post {
                    if (problem == null) find({ token -> call.reply(written(token)) }, call::fail)
                    else call.fail("Firebase gives no token: $problem")
                }
            }.start()
        }
    }

    fun unregister(call: Call) {
        val context = call.context
        remember(context, false)
        last = null
        if (!start(context)) return call.reply()
        val messaging = FirebaseMessaging.getInstance()
        messaging.isAutoInitEnabled = false
        messaging.unregister().addOnCompleteListener { done ->
            if (done.isSuccessful) call.reply() else call.fail(reason(done.exception))
        }
    }

    fun tokens(call: Call) {
        tokenListeners += call
        call.onCancel { tokenListeners -= call }
        val context = call.context
        val known = last
        if (known != null) return call.reply(written(known))
        // Without a network there is none now; Firebase tries again and tells the service.
        if (isRegistered(context) && start(context)) find({}, {})
    }

    fun messages(call: Call) {
        messageListeners += call
        call.onCancel { messageListeners -= call }
    }

    fun quiet(call: Call) {
        isQuiet = true
        call.reply()
    }

    private fun find(found: (String) -> Unit, failed: (String) -> Unit) {
        FirebaseMessaging.getInstance().register().addOnCompleteListener { registered ->
            if (!registered.isSuccessful) return@addOnCompleteListener failed(reason(registered.exception))
            FirebaseInstallations.getInstance().id.addOnCompleteListener { id ->
                if (!id.isSuccessful) return@addOnCompleteListener failed(reason(id.exception))
                came(id.result)
                found(id.result)
            }
        }
    }

    private fun reason(error: Exception?) = "Firebase gives no token: ${error?.message ?: "it does not say why"}"

    internal companion object {
        private var last: String? = null
        private val tokenListeners = LinkedHashSet<Call>()
        private val messageListeners = LinkedHashSet<Call>()

        /** Whether somebody has said that the message being handed over is not shown. */
        private var isQuiet = false

        private fun notes(context: Context) = context.getSharedPreferences("uxide.push", Context.MODE_PRIVATE)
        private fun isRegistered(context: Context) = notes(context).getBoolean("registered", false)
        private fun remember(context: Context, isRegistered: Boolean) =
            notes(context).edit().putBoolean("registered", isRegistered).apply()

        private fun written(token: String) = mapOf("service" to "fcm", "token" to token)

        /**
         * Starts Firebase with the values that `uxide` has taken from google-services.json. By itself it would start
         * with the app, before anybody has agreed to anything. Returns whether there are such values.
         */
        fun start(context: Context): Boolean {
            if (FirebaseApp.getApps(context).isNotEmpty()) return true
            val options = FirebaseOptions.fromResource(context) ?: return false
            FirebaseApp.initializeApp(context, options)
            return true
        }

        /** On the main thread, as everything here. */
        fun came(token: String) {
            if (token == last) return
            last = token
            for (call in tokenListeners.toList()) call.reply(written(token))
        }

        /** Hands a message to the app, which is in front, and returns whether it is shown. */
        fun isShown(message: Map<String, Any?>): Boolean {
            isQuiet = false
            // Rust has heard of it, and may have called `quiet`, when `reply` returns: this is the main thread.
            for (call in messageListeners.toList()) call.reply(message)
            return !isQuiet
        }
    }
}

/** Called by Firebase, also when the app is closed; the code in Rust does not run then. */
class PushService : FirebaseMessagingService() {
    private val main = Handler(Looper.getMainLooper())

    override fun onCreate() {
        super.onCreate()
        Push.start(applicationContext)
    }

    override fun onRegistered(installationId: String) {
        main.post { Push.came(installationId) }
    }

    /**
     * Firebase shows a message with a `notification` itself while the app is behind, and a tap then starts the app with
     * the values of `data`. Here come those for an app in front, and those that have only `data`.
     */
    override fun onMessageReceived(message: RemoteMessage) {
        val (notification, data) = message.notification to message.data
        val title = notification?.title ?: data["title"]
        val text = notification?.body ?: data["body"]
        val link = data["link"]
        val id = notification?.tag ?: message.messageId ?: System.currentTimeMillis().toString()
        val show = { if (title != null || text != null) Shown.show(applicationContext, id, title, text, link) }
        if (!isInFront()) {
            val waking = try {
                @Suppress("UNCHECKED_CAST")
                Class.forName("dev.uxide.Waking").getDeclaredConstructor().newInstance() as (Context, JSONObject) -> JSONObject?
            } catch (_: ClassNotFoundException) {
                return show()
            }
            val sent = JSONObject().put("title", title).put("text", text).put("link", link)
                .put("data", JSONObject((data - listOf("link", "title", "body")) as Map<*, *>))
            // No answer in time: better what the server has said than nothing.
            val answer = waking(applicationContext, sent) ?: return show()
            return when (answer.optString("do")) {
                "quiet", "ring" -> Unit
                "show" -> answer.getJSONObject("notification").let {
                    Shown.show(
                        applicationContext, it.getString("id"), it.getString("title"), it.getString("text"),
                        it.getString("link").ifEmpty { null }, it.getJSONArray("buttons").toString(),
                    )
                }
                else -> show()
            }
        }
        val rest = if (notification == null) data - listOf("link", "title", "body") else data - "link"
        main.post {
            if (Push.isShown(mapOf("title" to title, "text" to text, "link" to link, "data" to rest))) show()
        }
    }

    /** As Firebase itself sees it. */
    private fun isInFront(): Boolean {
        val process = ActivityManager.RunningAppProcessInfo()
        ActivityManager.getMyMemoryState(process)
        return process.importance == ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND
    }
}
