// For: dev.uxide.GuardedSecrets
// A part of the native half of crates/uxide/src/device.rs.
package dev.uxide

import android.content.Context
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.GeneralSecurityException
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.PublicKey
import java.security.spec.MGF1ParameterSpec
import java.security.spec.X509EncodedKeySpec
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.OAEPParameterSpec
import javax.crypto.spec.PSource
import javax.crypto.spec.SecretKeySpec

/**
 * Secrets that Android gives out only after it has recognized the user.
 *
 * Each value is encrypted with a key of its own, and that key with a public one.
 * The private half is in the Keystore and works once for each answer of the
 * user, so storing a value asks nothing and reading it does.
 */
class GuardedSecrets {
    private val name = "uxide.guarded"
    private val padding = OAEPParameterSpec("SHA-256", "MGF1", MGF1ParameterSpec.SHA1, PSource.PSpecified.DEFAULT)

    private fun preferences(call: Call) = call.activity.getSharedPreferences(name, Context.MODE_PRIVATE)
    private fun store() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    private fun wrapping() = Cipher.getInstance("RSA/ECB/OAEPWithSHA-256AndMGF1Padding")

    private fun publicKey(): PublicKey {
        val known = store().getCertificate(name)?.publicKey ?: create()
        // As a plain key: the one of the Keystore would want the user as well.
        return KeyFactory.getInstance(known.algorithm).generatePublic(X509EncodedKeySpec(known.encoded))
    }

    private fun create(): PublicKey {
        val wanted = KeyGenParameterSpec.Builder(name, KeyProperties.PURPOSE_DECRYPT)
            .setDigests(KeyProperties.DIGEST_SHA256, KeyProperties.DIGEST_SHA1)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_RSA_OAEP)
            .setKeySize(2048)
            .setUserAuthenticationRequired(true)
            .setInvalidatedByBiometricEnrollment(true)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            wanted.setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
        }
        val generator = KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_RSA, "AndroidKeyStore")
        generator.initialize(wanted.build())
        return generator.generateKeyPair().public
    }

    /** Ready to decrypt once the user is recognized; null when faces or fingers have changed. */
    private fun opened(): Cipher? = try {
        val key = store().getKey(name, null) as? PrivateKey
        key?.let { wrapping().apply { init(Cipher.DECRYPT_MODE, it, padding) } }
    } catch (_: GeneralSecurityException) {
        null
    }

    fun has(call: Call) = call.reply(preferences(call).contains(call.string("key")) && opened() != null)

    fun get(call: Call) {
        val saved = preferences(call).getString(call.string("key"), null) ?: return call.reply(null)
        val cipher = opened() ?: return call.reply(null)
        Biometrics.ask(call, call.string("cancel"), cipher) { ok ->
            val value = if (!ok) null else try {
                val (wrapped, iv, data) = saved.split(" ").map { Base64.decode(it, Base64.NO_WRAP) }
                val own = SecretKeySpec(cipher.doFinal(wrapped), "AES")
                val reading = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.DECRYPT_MODE, own, GCMParameterSpec(128, iv)) }
                String(reading.doFinal(data))
            } catch (_: GeneralSecurityException) {
                null
            }
            call.reply(value)
        }
    }

    fun set(call: Call) {
        if (!Biometrics.isReady(call)) return call.fail("no fingerprint or face is set up")
        // A key from before a change can never be used again.
        if (opened() == null) {
            store().deleteEntry(name)
            preferences(call).edit().clear().apply()
        }
        val own = KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        val writing = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, own) }
        val data = writing.doFinal(call.string("value").toByteArray())
        val wrapped = wrapping().apply { init(Cipher.ENCRYPT_MODE, publicKey(), padding) }.doFinal(own.encoded)
        val saved = listOf(wrapped, writing.iv, data).joinToString(" ") { Base64.encodeToString(it, Base64.NO_WRAP) }
        preferences(call).edit().putString(call.string("key"), saved).apply()
        call.reply()
    }

    fun remove(call: Call) {
        preferences(call).edit().remove(call.string("key")).apply()
        call.reply()
    }
}
