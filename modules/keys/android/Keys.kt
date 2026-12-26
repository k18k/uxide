// For: dev.uxide.Keys
package dev.uxide

import android.view.KeyEvent
import android.view.KeyboardShortcutGroup
import android.view.KeyboardShortcutInfo
import android.view.Menu
import android.view.SearchEvent
import android.view.View
import android.view.ViewGroup
import android.view.Window
import android.widget.EditText

/** Hears the keys of a connected keyboard in every window of the app: its own, and those of sheets. */
class Keys {
    private var call: Call? = null
    private var isTaken = false
    private var shortcuts = emptyList<KeyboardShortcutInfo>()

    fun listen(call: Call) {
        this.call = call
        Bridge.watchWindows(::watch)
    }

    fun taken(call: Call) {
        isTaken = true
        call.reply()
    }

    fun show(call: Call) {
        val all = call.arguments.getJSONArray("shortcuts")
        shortcuts = (0 until all.length()).map { index ->
            val shortcut = all.getJSONObject(index)
            var held = 0
            if (shortcut.getBoolean("ctrl")) held = held or KeyEvent.META_CTRL_ON
            if (shortcut.getBoolean("shift")) held = held or KeyEvent.META_SHIFT_ON
            if (shortcut.getBoolean("alt")) held = held or KeyEvent.META_ALT_ON
            val (name, key) = shortcut.getString("name") to shortcut.getString("key")
            val code = names.entries.find { it.value == key }?.key
            if (code != null) KeyboardShortcutInfo(name, code, held) else KeyboardShortcutInfo(name, key.first(), held)
        }
        call.reply()
    }

    private fun watch(window: Window) {
        val own = window.callback ?: return
        if (own !is Listener) window.callback = Listener(window, own)
        // Without a focus Android would give it to the first text field when a key
        // comes, or hand the key to the field that had it last.
        val content = window.findViewById<ViewGroup>(android.R.id.content) ?: return
        if (content.findViewWithTag<View>(this) != null) return
        val nothing = View(window.context).apply {
            tag = this@Keys
            isFocusableInTouchMode = true
            isFocusedByDefault = true
            defaultFocusHighlightEnabled = false
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        }
        content.addView(nothing, ViewGroup.LayoutParams(1, 1))
        val take = Runnable { if (window.currentFocus == null) nothing.requestFocus() }
        nothing.viewTreeObserver.addOnGlobalFocusChangeListener { _, focused -> if (focused == null) nothing.post(take) }
        nothing.post(take)
    }

    private inner class Listener(private val window: Window, private val own: Window.Callback) : Window.Callback by own {
        override fun dispatchKeyEvent(event: KeyEvent): Boolean = hear(window, event) || own.dispatchKeyEvent(event)

        // Kotlin hands over only what has no body in the interface.
        override fun onPointerCaptureChanged(hasCapture: Boolean) = own.onPointerCaptureChanged(hasCapture)
        override fun onSearchRequested(event: SearchEvent?): Boolean = own.onSearchRequested(event)

        override fun onProvideKeyboardShortcuts(data: MutableList<KeyboardShortcutGroup>, menu: Menu?, device: Int) {
            own.onProvideKeyboardShortcuts(data, menu, device)
            if (shortcuts.isNotEmpty()) {
                val name = window.context.applicationInfo.loadLabel(window.context.packageManager)
                data.add(KeyboardShortcutGroup(name, shortcuts))
            }
        }
    }

    private fun hear(window: Window, event: KeyEvent): Boolean {
        val call = call
        if (call == null || event.action != KeyEvent.ACTION_DOWN || event.isMetaPressed) return false
        val focused = window.currentFocus
        val isField = focused is EditText
        val presses = event.keyCode in listOf(KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_SPACE, KeyEvent.KEYCODE_NUMPAD_ENTER)
        // What a focused button does with these is for that one.
        if (presses && !isField && focused?.isClickable == true) return false
        // Without Ctrl and Alt, which would change the sign.
        val held = event.metaState and (KeyEvent.META_SHIFT_MASK or KeyEvent.META_CAPS_LOCK_ON)
        val sign = event.getUnicodeChar(held).takeIf { it >= ' '.code }?.toChar()?.toString()
        val key = names[event.keyCode] ?: sign ?: return false
        isTaken = false
        call.reply(
            mapOf("key" to key, "ctrl" to event.isCtrlPressed, "shift" to event.isShiftPressed, "alt" to event.isAltPressed, "field" to isField),
        )
        return isTaken
    }

    private val names = mapOf(
        KeyEvent.KEYCODE_ENTER to "Enter",
        KeyEvent.KEYCODE_NUMPAD_ENTER to "Enter",
        KeyEvent.KEYCODE_DEL to "Backspace",
        KeyEvent.KEYCODE_FORWARD_DEL to "Delete",
        KeyEvent.KEYCODE_ESCAPE to "Escape",
        KeyEvent.KEYCODE_TAB to "Tab",
        KeyEvent.KEYCODE_DPAD_UP to "Up",
        KeyEvent.KEYCODE_DPAD_DOWN to "Down",
        KeyEvent.KEYCODE_DPAD_LEFT to "Left",
        KeyEvent.KEYCODE_DPAD_RIGHT to "Right",
        KeyEvent.KEYCODE_MOVE_HOME to "Home",
        KeyEvent.KEYCODE_MOVE_END to "End",
        KeyEvent.KEYCODE_PAGE_UP to "PageUp",
        KeyEvent.KEYCODE_PAGE_DOWN to "PageDown",
    )
}
