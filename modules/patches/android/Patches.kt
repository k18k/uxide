// For: dev.uxide.Patches
package dev.uxide

import android.util.Base64
import java.io.File
import java.security.KeyFactory
import java.security.MessageDigest
import java.security.Signature
import java.security.spec.X509EncodedKeySpec
import org.json.JSONArray

class Patches {
    fun fit(call: Call) {
        val text = call.string("text").toByteArray()
        val signatures = list(call.arguments.getJSONArray("signatures"))
        val keys = list(call.arguments.getJSONArray("keys")).mapNotNull { key ->
            runCatching { KeyFactory.getInstance("EC").generatePublic(X509EncodedKeySpec(key)) }.getOrNull()
        }
        val fits = keys.any { key ->
            signatures.any { signature ->
                // One that is damaged is an error here, and not a "no".
                runCatching {
                    Signature.getInstance("SHA256withECDSA").run {
                        initVerify(key)
                        update(text)
                        verify(signature)
                    }
                }.getOrDefault(false)
            }
        }
        call.reply(fits)
    }

    fun hash(call: Call) {
        val file = runCatching { File(call.string("file")).readBytes() }.getOrNull() ?: return call.reply("")
        call.reply(MessageDigest.getInstance("SHA-256").digest(file).joinToString("") { "%02x".format(it) })
    }

    private fun list(all: JSONArray) =
        (0 until all.length()).mapNotNull { runCatching { Base64.decode(all.getString(it), Base64.DEFAULT) }.getOrNull() }
}
