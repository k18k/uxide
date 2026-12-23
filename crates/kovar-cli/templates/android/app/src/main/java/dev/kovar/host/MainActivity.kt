package dev.kovar.host

import android.app.Activity
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import android.window.OnBackInvokedDispatcher
import dev.kovar.Bridge

/** Hosts the Rust app: everything on screen is built by it through [Bridge]. */
class MainActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            // Newer Android versions deliver "back" here instead of onBackPressed.
            onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT) {
                goBack()
            }
        }
        Bridge.start(this)
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        Bridge.configurationChanged(this)
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() = goBack()

    /** Back closes a sheet or leaves a pushed screen; on the first screen it leaves the app. */
    private fun goBack() {
        if (!Bridge.back()) moveTaskToBack(true)
    }
}
