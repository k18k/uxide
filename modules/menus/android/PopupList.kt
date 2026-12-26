// For: dev.uxide.Menus dev.uxide.SelectView
package dev.uxide

import android.content.Context
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.BaseAdapter
import android.widget.ListPopupWindow
import android.widget.TextView

/** The list of a menu or of a select, beside the view it belongs to and in the colors of the theme. */
internal object PopupList {
    class Entry(val title: String, val isChecked: Boolean, val isDestructive: Boolean = false, val isDisabled: Boolean = false)

    fun show(anchor: View, entries: List<Entry>, onPick: (Int) -> Unit) {
        val context = anchor.context
        val hasChecks = entries.any { it.isChecked }
        val adapter = object : BaseAdapter() {
            override fun getCount() = entries.size
            override fun getItem(position: Int) = entries[position]
            override fun getItemId(position: Int) = position.toLong()
            override fun areAllItemsEnabled() = false
            override fun isEnabled(position: Int) = !entries[position].isDisabled
            override fun getView(position: Int, old: View?, parent: ViewGroup?) = row(context, entries[position], hasChecks)
        }
        val most = context.resources.displayMetrics.widthPixels - context.dots(32.0)
        val free = View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED)
        val widest = entries.maxOf { entry -> row(context, entry, hasChecks).apply { measure(free, free) }.measuredWidth }
        ListPopupWindow(context).apply {
            anchorView = anchor
            isModal = true
            setAdapter(adapter)
            width = widest.coerceAtLeast(context.dots(160.0)).coerceAtMost(most)
            setDropDownGravity(Gravity.START)
            setBackgroundDrawable(GradientDrawable().apply {
                setColor(Bridge.palette.background)
                setStroke(1, Bridge.palette.separator)
                cornerRadius = context.dots(12.0).toFloat()
            })
            setOnItemClickListener { _, _, position, _ ->
                dismiss()
                onPick(position)
            }
            show()
            listView?.apply {
                divider = null
                clipToOutline = true
            }
        }
    }

    private fun row(context: Context, entry: Entry, hasChecks: Boolean) = TextView(context).apply {
        textSize = 17f
        minimumHeight = context.dots(48.0)
        gravity = Gravity.CENTER_VERTICAL or Gravity.START
        val beside = context.dots(16.0)
        setPadding(beside, context.dots(8.0), beside, context.dots(8.0))
        text = if (!hasChecks) entry.title else if (entry.isChecked) "✓  ${entry.title}" else "      ${entry.title}"
        setTextColor(if (entry.isDestructive) Color.rgb(0xFF, 0x3B, 0x30) else Bridge.palette.text)
        alpha = if (entry.isDisabled) 0.4f else 1f
        contentDescription = entry.title
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R && entry.isChecked) isSelected = true
    }

    private fun Context.dots(points: Double) = (points * resources.displayMetrics.density).toInt()
}
