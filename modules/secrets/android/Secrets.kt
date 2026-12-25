// For: dev.uxide.Secrets
// The native half of crates/uxide/src/device.rs.
package dev.uxide

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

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
