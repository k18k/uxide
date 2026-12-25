package dev.uxide

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.InsetDrawable
import android.os.Bundle
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.AbsListView
import android.widget.ListView
import android.widget.ProgressBar
import android.widget.ScrollView
import kotlin.math.abs
import kotlin.math.roundToInt

// Gestures that Android leaves to libraries: dragging a container, pulling
// down to load again, and swiping a row away.

/** Follows a finger that drags a container. Its box asks it about every touch. */
internal class Dragging(private val view: View, private val id: Long) {
    private val slop = ViewConfiguration.get(view.context).scaledTouchSlop
    private var startX = 0f
    private var startY = 0f
    private var isDragging = false

    /** In something that scrolls, only sideways movements are a drag. */
    private fun scrolls(): Boolean = generateSequence(view.parent) { it.parent }.any { it is ScrollView || it is AbsListView }

    /** Whether the box takes the touch from its children. */
    fun intercepts(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                startX = event.rawX
                startY = event.rawY
                isDragging = false
            }
            MotionEvent.ACTION_MOVE -> {
                val (x, y) = abs(event.rawX - startX) to abs(event.rawY - startY)
                if (!isDragging && maxOf(x, y) > slop && (x > y || !scrolls())) {
                    isDragging = true
                    view.parent?.requestDisallowInterceptTouchEvent(true)
                }
            }
        }
        return isDragging
    }

    fun touched(event: MotionEvent): Boolean {
        val wasDragging = isDragging
        if (!intercepts(event)) return event.actionMasked == MotionEvent.ACTION_DOWN
        // The first movement already is one; a click must not follow it.
        if (!wasDragging) view.cancelPendingInputEvents()
        val isOver = event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL
        val density = view.resources.displayMetrics.density
        val place = "${(event.rawX - startX) / density},${(event.rawY - startY) / density}"
        Bridge.nativeEvent(id, place, if (isOver) 1.0 else 0.0)
        if (isOver) isDragging = false
        return true
    }
}

/** The wheel that comes down when something that scrolls is pulled at its top. */
internal class PullToRefresh(private val view: ViewGroup, private val id: Long) {
    private val size = Bridge.px(36.0)
    private val threshold = Bridge.px(80.0)
    private var startY = -1f
    private var isTurning = false
    private val wheel = ProgressBar(view.context).apply { alpha = 0f }

    init {
        view.overlay.add(wheel)
        view.addOnLayoutChangeListener { _, left, _, right, _, _, _, _, _ ->
            val exact = View.MeasureSpec.makeMeasureSpec(size, View.MeasureSpec.EXACTLY)
            wheel.measure(exact, exact)
            val x = (right - left - size) / 2
            wheel.layout(x, 0, x + size, size)
        }
    }

    private fun show(pulled: Float) {
        wheel.indeterminateTintList = ColorStateList.valueOf(Bridge.palette.accent)
        // The content moves under the overlay, so the wheel moves along with it.
        wheel.translationY = view.scrollY + minOf(pulled / 2, threshold / 2f) - size / 2f
        wheel.alpha = (pulled / threshold).coerceIn(0f, 1f)
    }

    fun watch(event: MotionEvent) {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> startY = if (isTurning || view.canScrollVertically(-1)) -1f else event.y
            MotionEvent.ACTION_MOVE -> if (startY >= 0) {
                if (view.canScrollVertically(-1)) startY = -1f
                show(if (startY < 0) 0f else maxOf(0f, event.y - startY))
            }
            MotionEvent.ACTION_UP -> {
                if (startY >= 0 && event.y - startY > threshold) pull() else if (!isTurning) show(0f)
                startY = -1f
            }
            MotionEvent.ACTION_CANCEL -> {
                if (!isTurning) show(0f)
                startY = -1f
            }
        }
    }

    fun pull() {
        if (isTurning) return
        isTurning = true
        show(threshold.toFloat())
        view.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
        Bridge.nativeEvent(id, null, 0.0)
    }

    fun stop() {
        isTurning = false
        wheel.animate().alpha(0f).setDuration(200)
    }
}

/** What Rust asks of the position of something that scrolls. */
internal class Position(private val view: ViewGroup, private val go: (where: String, number: Double, isSmooth: Boolean) -> Unit) {
    /** Whether the end stays in view when content is added or the keyboard opens. */
    var sticks = false
    private var atEnd = true
    private var wanted: Pair<String, Double>? = null

    /** The size and the content when it was last laid out. */
    private var seen: Any? = null

    fun ask(where: String, number: Double) {
        wanted = where to number
        view.requestLayout()
    }

    /** Call when the user or an animation has moved it. */
    fun moved() {
        atEnd = !view.canScrollVertically(1)
    }

    /** Call after every layout, with all that decides where the end is. */
    fun laidOut(content: Any) {
        val isOther = seen != content
        seen = content
        val asked = wanted
        wanted = null
        when {
            asked != null -> view.post { go(asked.first, asked.second, true) }
            isOther && sticks && atEnd -> {
                // Not a list: it must not change while it is laid out.
                if (view is ScrollView) go("end", 0.0, false)
                view.post { if (atEnd) go("end", 0.0, false) }
            }
        }
        if (asked?.first == "end") atEnd = true
    }
}

/** The column that scrolls: Uxide's `ScrollView`. */
internal class Scroller(context: Context) : ScrollView(context) {
    var refresh: PullToRefresh? = null
    val position = Position(this) { where, number, isSmooth ->
        val y = if (where == "end") getChildAt(0).height else Bridge.px(number)
        if (isSmooth) smoothScrollTo(0, y) else scrollTo(0, y)
    }

    override fun onScrollChanged(x: Int, y: Int, oldX: Int, oldY: Int) {
        super.onScrollChanged(x, y, oldX, oldY)
        // Not while the window gets smaller: that has not been handled yet.
        if (!isLayoutRequested) position.moved()
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        super.onLayout(changed, left, top, right, bottom)
        position.laidOut(bottom - top to getChildAt(0).height)
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        refresh?.watch(event)
        return super.dispatchTouchEvent(event)
    }
}

/** The rows of Uxide's `List`, which can be swiped away. */
internal class RowsView(context: Context) : ListView(context) {
    var refresh: PullToRefresh? = null
    val position = Position(this) { where, number, isSmooth ->
        when (where) {
            "end" -> if (isSmooth) smoothScrollToPosition(count - 1) else setSelection(count - 1)
            "row" -> smoothScrollToPositionFromTop(number.toInt(), 0)
            else -> if (number == 0.0) smoothScrollToPositionFromTop(0, 0) else setSelectionFromTop(0, -Bridge.px(number))
        }
    }

    init {
        setOnScrollListener(object : OnScrollListener {
            override fun onScrollStateChanged(view: AbsListView, state: Int) = position.moved()
            override fun onScroll(view: AbsListView, first: Int, visible: Int, total: Int) {}
        })
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        super.onLayout(changed, left, top, right, bottom)
        position.laidOut(bottom - top to count)
    }

    /** Where the lines between rows start; there are none without it. */
    var lineInset: Int? = 0

    fun drawLines() {
        val inset = lineInset
        val isMirrored = layoutDirection == LAYOUT_DIRECTION_RTL
        divider = inset?.let { InsetDrawable(ColorDrawable(Bridge.palette.separator), if (isMirrored) 0 else it, 0, if (isMirrored) it else 0, 0) }
        dividerHeight = if (inset == null) 0 else 1
    }

    override fun onRtlPropertiesChanged(direction: Int) {
        super.onRtlPropertiesChanged(direction)
        drawLines()
    }

    /** What swiping does; nothing without it. */
    var swipeName: String? = null
    var swipeId = 0L

    private val slop = ViewConfiguration.get(context).scaledTouchSlop
    private var startX = 0f
    private var startY = 0f
    private var row: View? = null
    private var isSwiping = false
    private val background = Paint().apply { color = Color.rgb(0xFF, 0x3B, 0x30) }
    private val label = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        refresh?.watch(event)
        return super.dispatchTouchEvent(event)
    }

    /** 1 where text starts on the right, since a row is swiped to its start. */
    private val direction get() = if (layoutDirection == LAYOUT_DIRECTION_RTL) 1 else -1

    override fun onInterceptTouchEvent(event: MotionEvent): Boolean {
        if (swipeName != null) follow(event)
        return isSwiping || super.onInterceptTouchEvent(event)
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (swipeName == null) return super.onTouchEvent(event)
        val was = isSwiping
        follow(event)
        if (!was && isSwiping) {
            // The list lets go of the touch, so that no row is selected.
            val cancel = MotionEvent.obtain(event).apply { action = MotionEvent.ACTION_CANCEL }
            super.onTouchEvent(cancel)
            cancel.recycle()
        }
        return was || isSwiping || super.onTouchEvent(event)
    }

    private fun follow(event: MotionEvent) {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                startX = event.x
                startY = event.y
                row = pointToPosition(event.x.roundToInt(), event.y.roundToInt()).takeIf { it >= 0 }?.let { getChildAt(it - firstVisiblePosition) }
            }
            MotionEvent.ACTION_MOVE -> {
                val (x, y) = event.x - startX to event.y - startY
                if (!isSwiping && row != null && x * direction > slop && abs(x) > abs(y)) {
                    isSwiping = true
                    parent?.requestDisallowInterceptTouchEvent(true)
                }
                if (isSwiping) move(maxOf(0f, x * direction) * direction)
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> if (isSwiping) {
                isSwiping = false
                val swiped = row ?: return
                val isFar = abs(swiped.translationX) > width * 0.4f && event.actionMasked == MotionEvent.ACTION_UP
                val change = swiped.animate().translationX(if (isFar) width.toFloat() * direction else 0f).setDuration(150)
                change.setUpdateListener { invalidate() }
                change.withEndAction {
                    val position = getPositionForView(swiped)
                    if (isFar && position >= 0) Bridge.nativeEvent(swipeId, null, position.toDouble())
                    // The view comes back for another row.
                    swiped.translationX = 0f
                    invalidate()
                }
            }
        }
    }

    private fun move(x: Float) {
        row?.translationX = x
        invalidate()
    }

    override fun dispatchDraw(canvas: Canvas) {
        val swiped = row
        if (swiped != null && swiped.translationX != 0f && swiped.parent === this) {
            val (top, bottom) = swiped.top.toFloat() to swiped.bottom.toFloat()
            val isLeft = direction < 0
            val edge = if (isLeft) width + swiped.translationX else swiped.translationX
            canvas.save()
            if (isLeft) canvas.clipRect(edge, top, width.toFloat(), bottom) else canvas.clipRect(0f, top, edge, bottom)
            canvas.drawPaint(background)
            label.textSize = Bridge.px(16.0) * resources.configuration.fontScale
            label.textAlign = if (isLeft) Paint.Align.RIGHT else Paint.Align.LEFT
            val x = if (isLeft) width - Bridge.px(20.0).toFloat() else Bridge.px(20.0).toFloat()
            canvas.drawText(swipeName ?: "", x, (top + bottom) / 2 - (label.ascent() + label.descent()) / 2, label)
            canvas.restore()
        }
        super.dispatchDraw(canvas)
    }

    /** Offers the swipe to people who use a screen reader or a keyboard. */
    fun describe(row: View) {
        val name = swipeName ?: return
        row.accessibilityDelegate = object : View.AccessibilityDelegate() {
            override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfo) {
                super.onInitializeAccessibilityNodeInfo(host, info)
                info.addAction(AccessibilityNodeInfo.AccessibilityAction(SWIPE, name))
            }

            override fun performAccessibilityAction(host: View, action: Int, arguments: Bundle?): Boolean {
                if (action != SWIPE) return super.performAccessibilityAction(host, action, arguments)
                val position = getPositionForView(host)
                if (position >= 0) Bridge.nativeEvent(swipeId, null, position.toDouble())
                return true
            }
        }
    }

    private companion object {
        /** Actions of an app have a number that starts like that of a resource. */
        const val SWIPE = 0x7F0F4B01
    }
}
