// For: dev.uxide.Testing
// A part of the native half of crates/uxide/src/testing.rs. Only an app built
// by `uxide test` contains it.
package dev.uxide

import android.content.Context
import android.graphics.Rect
import android.os.Build
import android.text.Spanned
import android.text.style.ClickableSpan
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inspector.WindowInspector
import android.widget.EditText
import android.widget.TextView

class Testing {
    /** What [look] has found, for [show]. */
    private var views = listOf<View>()

    fun clear(call: Call) {
        val context = call.activity
        context.getSharedPreferences("uxide", Context.MODE_PRIVATE).edit().clear().commit()
        context.filesDir.listFiles()?.forEach { it.deleteRecursively() }
        context.databaseList().forEach { context.deleteDatabase(it) }
        call.reply()
    }

    fun ready(call: Call) {
        val screen = call.activity.window.decorView
        // The picture shown at the start fades out after the app has the focus.
        if (screen.hasWindowFocus()) screen.postDelayed({ call.reply() }, 500)
        else screen.postDelayed({ ready(call) }, 50)
    }

    fun look(call: Call) = look(call, 20)

    private fun look(call: Call, tries: Int) {
        val windows = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) WindowInspector.getGlobalWindowViews()
        else listOf(call.activity.window.decorView)
        // A sheet that has just been closed takes touches until the window under it has the focus. After a
        // second it is something else, such as a question of the system.
        if (tries > 0 && windows.none { it.hasWindowFocus() }) {
            call.activity.window.decorView.postDelayed({ look(call, tries - 1) }, 50)
            return
        }
        val found = mutableListOf<View>()
        val seen = windows.flatMap { window -> mutableListOf<Map<String, Any>>().also { walk(window, found, it) } }
        views = found
        call.reply(seen)
    }

    private fun walk(view: View, found: MutableList<View>, seen: MutableList<Map<String, Any>>) {
        if (view.visibility != View.VISIBLE || view.alpha < 0.01f) return
        val field = view as? EditText
        val hint = field?.hint?.toString().orEmpty()
        val text = (view as? TextView)?.text?.toString().orEmpty().ifEmpty { hint }
        // A field has its label beside its description, see `Bridge`.
        val label = view.contentDescription?.toString().orEmpty()
            .ifEmpty { field?.let { Bridge.note(it).label }.orEmpty() }.ifEmpty { hint }
        if (text.isNotEmpty() || label.isNotEmpty() || field != null) {
            val place = IntArray(2).also(view::getLocationOnScreen)
            val (x, y) = Pair(place[0] + view.width / 2, place[1] + view.height / 2)
            // What the parents let through, relative to the window.
            val part = Rect()
            val shown = view.getGlobalVisibleRect(part) && IntArray(2).also(view::getLocationInWindow)
                .let { part.contains(it[0] + view.width / 2, it[1] + view.height / 2) }
            val density = view.resources.displayMetrics.density
            found.add(view)
            seen.add(
                mapOf(
                    "text" to text, "label" to if (label == text) "" else label, "field" to (field != null), "shown" to shown,
                    "x" to x, "y" to y, "width" to view.width / density, "height" to view.height / density,
                ),
            )
        }
        if (view is TextView) links(view, found, seen)
        if (view is ViewGroup) (0 until view.childCount).forEach { walk(view.getChildAt(it), found, seen) }
    }

    /** The parts of a text that can be tapped, each in the middle of its first line. */
    private fun links(view: TextView, found: MutableList<View>, seen: MutableList<Map<String, Any>>) {
        val (text, layout) = Pair(view.text as? Spanned ?: return, view.layout ?: return)
        val place = IntArray(2).also(view::getLocationOnScreen)
        val density = view.resources.displayMetrics.density
        for (link in text.getSpans(0, text.length, ClickableSpan::class.java)) {
            val (start, end) = Pair(text.getSpanStart(link), text.getSpanEnd(link))
            val line = layout.getLineForOffset(start)
            val (one, other) = Pair(
                layout.getPrimaryHorizontal(start),
                if (layout.getLineForOffset(end) == line) layout.getPrimaryHorizontal(end) else layout.getLineRight(line),
            )
            val x = view.totalPaddingLeft + (one + other) / 2
            val y = view.totalPaddingTop + (layout.getLineTop(line) + layout.getLineBottom(line)) / 2f
            val part = Rect()
            val shown = view.getGlobalVisibleRect(part) &&
                IntArray(2).also(view::getLocationInWindow).let { part.contains(it[0] + x.toInt(), it[1] + y.toInt()) }
            found.add(view)
            seen.add(
                mapOf(
                    "text" to text.substring(start, end).trim(), "label" to "", "field" to false, "shown" to shown,
                    "x" to place[0] + x.toInt(), "y" to place[1] + y.toInt(),
                    "width" to kotlin.math.abs(other - one) / density, "height" to layout.getLineBottom(line) / density,
                ),
            )
        }
    }

    fun show(call: Call) {
        views.getOrNull(call.int("index"))?.let { it.requestRectangleOnScreen(Rect(0, 0, it.width, it.height), true) }
        call.reply()
    }

    /** As a keyboard does it, so filters of the field apply. */
    fun typeText(call: Call) {
        val field = views.firstOrNull { it.isFocused && it is EditText } as? EditText
            ?: return call.fail("no field has the focus")
        val keyboard = field.onCreateInputConnection(EditorInfo()) ?: return call.fail("the field takes no text")
        keyboard.setSelection(0, field.text.length)
        keyboard.commitText("", 1)
        call.string("text").codePoints().forEach { keyboard.commitText(String(Character.toChars(it)), 1) }
        call.reply()
    }

    fun pressCall(call: Call) {
        // By name, since an app without calls does not have it.
        val calls = runCatching { Class.forName("dev.uxide.Ringing") }.getOrNull()
        val press = calls?.getMethod("press", Context::class.java, String::class.java)
        call.reply(press?.invoke(null, call.context, call.string("what")) ?: false)
    }

    fun touch(call: Call) = call.reply()
    fun failed(call: Call) = call.reply()
}
