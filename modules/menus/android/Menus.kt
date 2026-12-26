// For: dev.uxide.Menus
package dev.uxide

class Menus {
    fun attach(call: Call) {
        val view = call.view("view") ?: return
        val all = call.arguments.getJSONArray("items")
        val entries = List(all.length()) { index ->
            val item = all.getJSONObject(index)
            PopupList.Entry(
                item.getString("title"), item.getBoolean("checked"), item.getBoolean("destructive"), item.getBoolean("disabled"),
            )
        }
        fun open(): Boolean {
            if (entries.isNotEmpty()) PopupList.show(view, entries) { call.reply(it) }
            return true
        }
        if (call.bool("tap")) {
            view.setOnClickListener { open() }
        } else {
            view.setOnLongClickListener { open() }
            // The right button of a mouse.
            view.setOnContextClickListener { open() }
        }
        call.onCancel {
            if (call.bool("tap")) {
                view.setOnClickListener(null)
            } else {
                view.setOnLongClickListener(null)
                view.setOnContextClickListener(null)
            }
        }
    }
}
