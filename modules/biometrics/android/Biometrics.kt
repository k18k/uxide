// For: dev.uxide.Biometrics dev.uxide.GuardedSecrets
// A part of the native half of crates/uxide/src/device.rs.
package dev.uxide

import android.app.Activity
import android.app.KeyguardManager
import android.content.pm.PackageManager
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import javax.crypto.Cipher

/** Fingerprints and faces, with the dialog of the system. */
class Biometrics {
    fun available(call: Call) = call.reply(isReady(call))

    fun unlock(call: Call) = ask(call, call.string("other_way"), null) { ok -> call.reply(ok) }

    fun hasCode(call: Call) = call.reply(keyguard(call).isDeviceSecure)

    fun unlockWithCode(call: Call) {
        if (!keyguard(call).isDeviceSecure) return call.reply(false)
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            // The dialog for fingers takes no code yet, but the system has a screen for it.
            @Suppress("DEPRECATION")
            val screen = keyguard(call).createConfirmDeviceCredentialIntent(call.string("reason"), null)
                ?: return call.reply(false)
            return call.open(screen) { code, _ -> call.reply(code == Activity.RESULT_OK) }
        }
        val dialog = BiometricPrompt.Builder(call.activity).setTitle(call.string("reason"))
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            dialog.setAllowedAuthenticators(
                BiometricManager.Authenticators.BIOMETRIC_STRONG or BiometricManager.Authenticators.DEVICE_CREDENTIAL,
            )
        } else {
            @Suppress("DEPRECATION")
            dialog.setDeviceCredentialAllowed(true)
        }
        dialog.build().authenticate(CancellationSignal(), call.activity.mainExecutor, answer { ok -> call.reply(ok) })
    }

    private fun keyguard(call: Call) = call.activity.getSystemService(KeyguardManager::class.java)

    companion object {
        // A finger that is not known is no answer yet: the user tries again.
        private fun answer(done: (Boolean) -> Unit) = object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = done(true)
            override fun onAuthenticationError(code: Int, message: CharSequence) = done(false)
        }

        internal fun isReady(call: Call): Boolean = when {
            // The dialog is there since Android 9.
            Build.VERSION.SDK_INT < Build.VERSION_CODES.P -> false
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.R ->
                call.activity.getSystemService(BiometricManager::class.java)
                    .canAuthenticate(BiometricManager.Authenticators.BIOMETRIC_STRONG) == BiometricManager.BIOMETRIC_SUCCESS
            Build.VERSION.SDK_INT == Build.VERSION_CODES.Q ->
                @Suppress("DEPRECATION")
                (call.activity.getSystemService(BiometricManager::class.java).canAuthenticate() == BiometricManager.BIOMETRIC_SUCCESS)
            else -> call.activity.packageManager.hasSystemFeature(PackageManager.FEATURE_FINGERPRINT)
        }

        /** [cipher] works only after the user was recognized. */
        internal fun ask(call: Call, cancel: String, cipher: Cipher?, done: (Boolean) -> Unit) {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P || !isReady(call)) return done(false)
            val executor = call.activity.mainExecutor
            val dialog = BiometricPrompt.Builder(call.activity)
                .setTitle(call.string("reason"))
                .setNegativeButton(cancel, executor) { _, _ -> done(false) }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                dialog.setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG)
            }
            val answer = answer(done)
            if (cipher == null) dialog.build().authenticate(CancellationSignal(), executor, answer)
            else dialog.build().authenticate(BiometricPrompt.CryptoObject(cipher), CancellationSignal(), executor, answer)
        }
    }
}
