// For: dev.uxide.PageStart
// Only for `WebView` with `before`: the view of Android itself can run a script only once a page has begun.
package dev.uxide

import android.webkit.WebView
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature

class PageStart : (WebView, String) -> Boolean {
    /** Runs the script in every page, before those of the page. Answers whether this version of the view can. */
    override fun invoke(web: WebView, script: String): Boolean {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) return false
        WebViewCompat.addDocumentStartJavaScript(web, script, setOf("*"))
        return true
    }
}
