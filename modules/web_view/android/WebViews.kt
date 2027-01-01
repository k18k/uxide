// For: dev.uxide.WebViews dev.uxide.WebPageView
// The native half of ../mod.rs.
package dev.uxide

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.webkit.JavascriptInterface
import android.webkit.PermissionRequest
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import org.json.JSONObject

/** Shows a page, and talks with it. */
@SuppressLint("SetJavaScriptEnabled")
class WebPageView(context: Context) : FrameLayout(context) {
    internal val web = WebView(context)
    private var wanted = ""
    private var media = false
    private var asks = false
    private var talks = false
    private val questions = HashMap<Int, String>()
    private var asked = 0
    private var failed = false
    private var hasBefore = false
    /** The script for the start of a page, where the phone has no exact way for it. */
    private var late: String? = null

    init {
        web.settings.javaScriptEnabled = true
        web.settings.domStorageEnabled = true
        // Until a page has a color of its own, the app shows.
        web.setBackgroundColor(Color.TRANSPARENT)
        web.webViewClient = Client()
        web.webChromeClient = Chrome()
        addView(web, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
    }

    fun setData(json: String) {
        if (json == wanted) return
        wanted = json
        val page = JSONObject(json)
        media = page.getBoolean("media")
        asks = page.getBoolean("asks")
        web.settings.mediaPlaybackRequiresUserGesture = !media
        if (page.getBoolean("talks") && !talks) {
            talks = true
            // In the page this is `uxide.post("text")`.
            web.addJavascriptInterface(Listener(), "uxide")
        }
        if (!page.isNull("before") && !hasBefore) {
            hasBefore = true
            // It goes into the frames of a page too.
            val script = "if (window === window.top) " + page.getString("before")
            if (!start(page.getString("starter"), script)) late = script
        }
        when {
            // A secure address: without one a page may not use the camera.
            !page.isNull("html") -> web.loadDataWithBaseURL("https://app.localhost/", page.getString("html"), "text/html", "utf-8", null)
            !page.isNull("source") -> web.loadUrl(page.getString("source"))
        }
    }

    /** The file for it is in the app only if Rust names it. */
    private fun start(name: String, script: String): Boolean = try {
        @Suppress("UNCHECKED_CAST")
        (Class.forName(name).getDeclaredConstructor().newInstance() as (WebView, String) -> Boolean)(web, script)
    } catch (_: ClassNotFoundException) {
        false
    }

    internal fun decide(id: Int, go: Boolean) {
        val url = questions.remove(id) ?: return
        if (go) web.loadUrl(url)
    }

    // A page that is not on screen any more must not go on playing.
    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        web.onResume()
    }

    override fun onDetachedFromWindow() {
        web.onPause()
        super.onDetachedFromWindow()
    }

    private fun report(name: String, value: Any) = Bridge.emit(this, JSONObject().put(name, value).toString())

    private inner class Listener {
        /** The page calls this on a thread of its own. */
        @JavascriptInterface
        fun post(text: String) {
            this@WebPageView.post { report("message", text) }
        }
    }

    private inner class Client : WebViewClient() {
        override fun shouldOverrideUrlLoading(web: WebView, request: WebResourceRequest): Boolean {
            if (!request.isForMainFrame) return false
            val url = request.url
            if (asks) {
                asked += 1
                questions[asked] = url.toString()
                report("navigate", JSONObject().put("id", asked).put("url", url.toString()))
                return true
            }
            if (url.scheme in listOf("http", "https", "file", "about", "data", "blob")) return false
            // Mail, telephone and other apps.
            try {
                context.startActivity(Intent(Intent.ACTION_VIEW, url).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            } catch (_: ActivityNotFoundException) {
            }
            return true
        }

        override fun onPageStarted(web: WebView, url: String, icon: android.graphics.Bitmap?) {
            failed = false
            // The first scripts of the page may have run already.
            late?.let { web.evaluateJavascript(it, null) }
        }

        override fun onPageFinished(web: WebView, url: String) {
            if (!failed) Bridge.emit(this@WebPageView, "\"load\"")
        }

        override fun onReceivedError(web: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (!request.isForMainFrame) return
            failed = true
            report("error", error.description.toString())
        }
    }

    private inner class Chrome : WebChromeClient() {
        override fun onPermissionRequest(request: PermissionRequest) {
            val names = request.resources.mapNotNull {
                when (it) {
                    PermissionRequest.RESOURCE_VIDEO_CAPTURE -> Manifest.permission.CAMERA
                    PermissionRequest.RESOURCE_AUDIO_CAPTURE -> Manifest.permission.RECORD_AUDIO
                    else -> null
                }
            }
            if (!media || names.isEmpty()) return request.deny()
            Modules.permissions(context as Activity, names.toTypedArray()) { granted ->
                if (granted) request.grant(request.resources) else request.deny()
            }
        }
    }
}

/** What a `WebPage` does. */
class WebViews {
    private fun page(call: Call) = call.view("view") as? WebPageView

    fun run(call: Call) {
        page(call)?.web?.evaluateJavascript(call.string("script"), null)
        call.reply()
    }

    fun post(call: Call) {
        val text = JSONObject.quote(call.string("text"))
        page(call)?.web?.evaluateJavascript("window.dispatchEvent(new CustomEvent('uxide', { detail: $text }))", null)
        call.reply()
    }

    fun back(call: Call) {
        page(call)?.web?.goBack()
        call.reply()
    }

    fun reload(call: Call) {
        page(call)?.web?.reload()
        call.reply()
    }

    fun decide(call: Call) {
        page(call)?.decide(call.int("id"), call.bool("go"))
        call.reply()
    }
}
