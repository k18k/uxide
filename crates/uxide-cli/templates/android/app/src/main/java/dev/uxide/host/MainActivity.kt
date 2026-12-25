package dev.uxide.host

import android.app.Activity
import android.content.Intent
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import android.window.OnBackInvokedDispatcher
import dev.uxide.Bridge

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
        // A recreated activity still has the link it was first opened with.
        if (savedInstanceState == null) Bridge.link(intent?.dataString)
    }

    override fun onResume() {
        super.onResume()
        Bridge.active(true)
    }

    override fun onPause() {
        super.onPause()
        Bridge.active(false)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        Bridge.link(intent.dataString)
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        Bridge.configurationChanged(this)
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) =
        Bridge.activityResult(requestCode, resultCode, data)

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) =
        Bridge.permissionResult(requestCode, grantResults)

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() = goBack()

    /** Back closes a sheet or leaves a pushed screen; on the first screen it leaves the app. */
    private fun goBack() {
        if (!Bridge.back()) moveTaskToBack(true)
    }
}
