// For: dev.uxide.SignIn
package dev.uxide

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Base64
import java.security.MessageDigest
import java.security.SecureRandom

class SignIn {
    private var running: Call? = null

    fun open(call: Call) {
        val redirect = call.string("redirect")
        val back = Intent(Intent.ACTION_VIEW, Uri.parse(redirect)).addCategory(Intent.CATEGORY_BROWSABLE)
        val own = back.setPackage(call.activity.packageName).resolveActivity(call.activity.packageManager)
        if (redirect.isEmpty() || own == null) {
            return call.fail(
                "the browser could not come back to the app: for `.redirect(\"notes://signed-in\")` set `scheme = \"notes\"` under [app] in uxide.toml",
            )
        }
        running?.reply(null)
        running = call
        val (state, verifier) = random() to random()
        val challenge = encode(MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray()))
        val more = "&redirect_uri=${Uri.encode(redirect)}&state=$state&code_challenge=$challenge&code_challenge_method=S256"
        val url = call.string("url") + if (call.bool("plain")) "" else more
        Modules.catchLink = { link ->
            val isOurs = link.substringBefore('?').substringBefore('#').trimEnd('/') == redirect.trimEnd('/')
            if (isOurs && running === call) {
                end()
                call.reply(mapOf("url" to link, "redirect" to redirect, "state" to state, "verifier" to verifier))
            }
            isOurs
        }
        // A browser that knows this shows the page as a tab over the app; others
        // open it as usual.
        val page = Intent(Intent.ACTION_VIEW, Uri.parse(url))
        page.putExtras(Bundle().apply { putBinder("android.support.customtabs.extra.SESSION", null) })
        try {
            call.open(page) { _, _ ->
                // The user is back. The link may come right after this.
                Handler(Looper.getMainLooper()).postDelayed({
                    if (running === call) {
                        end()
                        call.reply(null)
                    }
                }, 700)
            }
        } catch (_: ActivityNotFoundException) {
            end()
            call.fail("There is no browser on this device")
        }
    }

    private fun end() {
        running = null
        Modules.catchLink = null
    }

    private fun random() = encode(ByteArray(32).also(SecureRandom()::nextBytes))

    private fun encode(bytes: ByteArray): String =
        Base64.encodeToString(bytes, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
}
