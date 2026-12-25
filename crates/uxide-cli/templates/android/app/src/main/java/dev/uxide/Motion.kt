package dev.uxide

import android.view.View
import android.view.ViewGroup
import android.view.ViewTreeObserver
import android.widget.AbsListView
import android.widget.ScrollView

/** How views go, and how the ones that stay glide to their new places. */
internal object Motion {
    private const val USUAL_TIME = 250L

    /** Where the children of a box were before an `if` or `for` in it changed. */
    private class Places(val children: List<Triple<View, Int, Int>>)

    /** The boxes that changed since the last frame. */
    private val changed = HashMap<BoxView, Places>()

    /** The box around an `if` or `for`. */
    private fun around(region: View): BoxView? {
        val box = generateSequence(region.parent) { it.parent }.firstOrNull { it !is BoxView || !it.region }
        return box as? BoxView
    }

    /** The place in the window that the layout gave a view, without what an animation adds. */
    private fun place(view: View): Pair<Int, Int> {
        var (x, y) = view.left to view.top
        var parent = view.parent
        while (parent is View) {
            x += parent.left - parent.scrollX
            y += parent.top - parent.scrollY
            parent = parent.parent
        }
        return x to y
    }

    /** Call before an `if` or `for` changes. */
    fun before(region: View) {
        val box = around(region)?.takeIf { Bridge.note(it).glide > 0 && it.isAttachedToWindow } ?: return
        // With two changes before a frame, the first one knows what was on screen.
        if (box in changed) return
        val views = ArrayList<View>().also { box.eachView(it::add) }
        changed[box] = Places(views.map { view -> place(view).let { (x, y) -> Triple(view, x, y) } })
        box.viewTreeObserver.addOnPreDrawListener(object : ViewTreeObserver.OnPreDrawListener {
            override fun onPreDraw(): Boolean {
                box.viewTreeObserver.removeOnPreDrawListener(this)
                changed.remove(box)?.let {
                    showOutside(box, Bridge.note(box).glide)
                    glide(it, Bridge.note(box).glide)
                }
                return true
            }
        })
    }

    /** Lets children glide out of a box that got smaller, for that long. */
    private fun showOutside(box: BoxView, time: Long) {
        val around = generateSequence(box.parent as? ViewGroup) { it.parent as? ViewGroup }
            .takeWhile { it !is ScrollView && it !is AbsListView && !it.clipToOutline }
            .map { Triple(it, it.clipChildren, it.clipToPadding) }
            .filter { (_, children, padding) -> children || padding }.toList()
        for ((view) in around) {
            view.clipChildren = false
            view.clipToPadding = false
        }
        box.postDelayed({
            for ((view, children, padding) in around) {
                view.clipChildren = children
                view.clipToPadding = padding
            }
        }, time)
    }

    private fun glide(places: Places, time: Long) {
        for ((view, oldX, oldY) in places.children) {
            if (!view.isAttachedToWindow) continue
            val (x, y) = place(view)
            if (x == oldX && y == oldY) continue
            val note = Bridge.note(view)
            view.translationX += oldX - x
            view.translationY += oldY - y
            view.animate().translationX(note.offsetX).translationY(note.offsetY).setDuration(time)
        }
    }

    /**
     * Takes a view out of its box. One with `disappear` goes slowly, above
     * everything else; its space is free at once and it cannot be touched.
     */
    fun takeAway(view: View) {
        val parent = view.parent as? ViewGroup ?: return
        if (view is BoxView && view.region) {
            // A row of a `for`: what is in it goes by itself.
            ArrayList<View>().also { view.eachView(it::add) }.forEach(::takeAway)
            parent.removeView(view)
            return
        }
        val note = Bridge.note(view)
        val motion = note.disappear
        val window = view.rootView as? ViewGroup
        if (motion == null || window == null || !view.isAttachedToWindow || view.width == 0) {
            parent.removeView(view)
            return
        }
        // This takes it out of its parent, and keeps its place on screen.
        window.overlay.add(view)
        val going = view.animate().alpha(0f).setDuration(if (note.animate > 0) note.animate else USUAL_TIME)
        if (motion == "rise") going.translationY(note.offsetY + Bridge.px(16.0))
        if (motion == "grow") going.scaleX(note.scale * 0.9f).scaleY(note.scale * 0.9f)
        going.withEndAction { window.overlay.remove(view) }
    }
}
