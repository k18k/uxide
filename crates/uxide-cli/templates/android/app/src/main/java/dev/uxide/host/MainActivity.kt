package dev.uxide.host

import android.app.Activity
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import android.system.Os
import android.view.MotionEvent
import android.window.OnBackInvokedDispatcher
import dev.uxide.Bridge
import java.io.File
import org.json.JSONObject

/** Hosts the Rust app: everything on screen is built by it through [Bridge]. */
class MainActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        // From the splash screen to the app.
        setTheme(R.style.Theme_Uxide)
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            // Newer Android versions deliver "back" here instead of onBackPressed.
            onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT) {
                goBack()
            }
        }
        takeEnvironment()
        Bridge.start(this)
        // A recreated activity still has the link it was first opened with.
        if (savedInstanceState == null) Bridge.link(linkOf(intent))
    }

    private val isDebuggable get() = applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0

    /** What `uxide run --env` hands to the app; a released app takes nothing from others. */
    private fun takeEnvironment() {
        if (!isDebuggable) return
        val values = JSONObject(intent?.getStringExtra("uxide.env") ?: return)
        for (name in values.keys()) Os.setenv(name, values.getString(name), true)
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        Bridge.touched(window, event)
        return super.dispatchTouchEvent(event)
    }

    override fun onResume() {
        super.onResume()
        Bridge.active(2)
    }

    override fun onPause() {
        super.onPause()
        Bridge.active(1)
    }

    override fun onStop() {
        super.onStop()
        Bridge.active(0)
    }

    override fun onRestart() {
        super.onRestart()
        Bridge.active(1)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val code = intent.getStringExtra("uxide.hot")
        if (code != null && isDebuggable) return Bridge.reload(this, File(filesDir, code).path)
        Bridge.link(linkOf(intent))
    }

    /** Services that show notifications for the app hand its values over beside the address. */
    private fun linkOf(intent: Intent?): String? = intent?.dataString ?: intent?.getStringExtra("link")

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
