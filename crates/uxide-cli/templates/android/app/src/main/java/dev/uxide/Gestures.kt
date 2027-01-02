package dev.uxide

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.InsetDrawable
import android.os.Bundle
import android.os.SystemClock
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.AbsListView
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.ListView
import android.widget.ProgressBar
import android.widget.ScrollView
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// Gestures that Android leaves to libraries: dragging and pinching a container,
// pulling down to load again, swiping a row away and moving one.

/** Follows a finger that drags a container. Its box asks it about every touch. */
internal class Dragging(private val view: View, private val id: Long) {
    private val slop = ViewConfiguration.get(view.context).scaledTouchSlop
    private var startX = 0f
    private var startY = 0f
    private var isDragging = false
    private var place = "0,0"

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
        place = "${(event.rawX - startX) / density},${(event.rawY - startY) / density}"
        if (isOver) stop() else Bridge.nativeEvent(id, place, 0.0)
        return true
    }

    fun stop() {
        if (!isDragging) return
        isDragging = false
        Bridge.nativeEvent(id, place, 1.0)
    }
}

/** Follows two fingers on a container. Its box asks it about every touch. */
internal class Pinching(private val view: View, private val id: Long) {
    private var start = 0f
    private var scale = 1f
    private var isPinching = false

    /** From the second finger until all are gone, so that the last one does not tap or drag. */
    var isOn = false
        private set

    /** On the screen, also while the container itself gets larger. */
    private fun distance(event: MotionEvent) =
        hypot(event.getX(0) - event.getX(1), event.getY(0) - event.getY(1)) * view.scaleX

    /** Whether the box takes the touch from its children. */
    fun intercepts(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) isOn = false
        return isOn || event.pointerCount > 1
    }

    fun touched(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) isOn = false
        if (!isOn) {
            if (event.pointerCount < 2) return false
            isOn = true
            isPinching = true
            scale = 1f
            start = maxOf(distance(event), 1f)
            view.cancelPendingInputEvents()
            view.parent?.requestDisallowInterceptTouchEvent(true)
        } else if (isPinching) {
            val isMoving = event.actionMasked == MotionEvent.ACTION_MOVE && event.pointerCount > 1
            if (isMoving) scale = distance(event) / start
            // Another finger that comes or goes ends it.
            isPinching = isMoving
            Bridge.nativeEvent(id, scale.toString(), if (isMoving) 0.0 else 1.0)
        }
        return true
    }
}

/**
 * Lets a finger that has rested on a row take it to another place. The list
 * shows the rows in their new order meanwhile; Rust learns of it at the end.
 */
internal class RowMoving(private val list: RowsView, private val id: Long) {
    private val slop = ViewConfiguration.get(list.context).scaledTouchSlop
    private var startX = 0f
    private var startY = 0f

    /** Where the row was and where it would go now; -1 without one. */
    private var from = -1
    private var to = -1
    private var picture: Bitmap? = null
    private var top = 0f
    private var grab = 0f
    private var isLanding = false

    /** Where the rows were on the screen before the order changed, by item. */
    private var before: Map<Int, Float>? = null
    private val shadow = Paint().apply { setShadowLayer(Bridge.px(8.0).toFloat(), 0f, Bridge.px(2.0).toFloat(), 0x55000000) }

    private val hold = Runnable { lift() }
    private val scroll = object : Runnable {
        override fun run() {
            if (from < 0 || isLanding) return
            val edge = Bridge.px(24.0)
            val step = when {
                top < edge -> -Bridge.px(8.0)
                top + height > list.height - edge -> Bridge.px(8.0)
                else -> 0
            }
            // A list that waits for its layout would jump back.
            if (step != 0 && before == null && list.canScrollVertically(step)) {
                list.scrollListBy(step)
                settle()
            }
            list.postOnAnimation(this)
        }
    }

    private val height get() = picture?.height ?: 0
    private fun row(position: Int): View? = list.getChildAt(position - list.firstVisiblePosition)
    private fun reload() = (list.adapter as? BaseAdapter)?.notifyDataSetChanged()

    /** The item that is shown at a position. */
    fun shown(position: Int): Int = when {
        from < 0 -> position
        position == to -> from
        position in from until to -> position + 1
        position in to + 1..from -> position - 1
        else -> position
    }

    fun prepare(row: View, position: Int) {
        row.animate().cancel()
        row.translationY = 0f
        row.alpha = if (from >= 0 && position == to) 0f else 1f
    }

    /** Whether the touch belongs to a row that is moved, and nobody else gets it. */
    fun takes(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> if (from < 0) {
                startX = event.x
                startY = event.y
                list.postDelayed(hold, ViewConfiguration.getLongPressTimeout().toLong())
            }
            MotionEvent.ACTION_MOVE -> if (from < 0) {
                if (hypot(event.x - startX, event.y - startY) > slop) list.removeCallbacks(hold)
            } else if (!isLanding) {
                // A part of it stays in view.
                top = (event.y - grab).coerceIn(-height / 3f, maxOf(0f, list.height - height * 2 / 3f))
                settle()
                list.invalidate()
            }
            MotionEvent.ACTION_POINTER_DOWN -> list.removeCallbacks(hold)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                list.removeCallbacks(hold)
                if (from >= 0 && !isLanding) land(event.actionMasked == MotionEvent.ACTION_UP)
                return isLanding
            }
        }
        return from >= 0
    }

    private fun lift() {
        val position = list.pointToPosition(startX.roundToInt(), startY.roundToInt())
        val row = row(position)?.takeIf { position >= 0 && it.width > 0 && it.height > 0 } ?: return
        list.letGo()
        list.parent?.requestDisallowInterceptTouchEvent(true)
        list.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        picture = Bitmap.createBitmap(row.width, row.height, Bitmap.Config.ARGB_8888).also {
            val canvas = Canvas(it)
            canvas.drawColor(Bridge.palette.background)
            row.draw(canvas)
        }
        from = position
        to = position
        top = row.top.toFloat()
        grab = startY - top
        row.alpha = 0f
        list.invalidate()
        list.postOnAnimation(scroll)
    }

    /** Makes room for the row where it is now. */
    private fun settle() {
        if (from < 0 || isLanding || before != null || list.childCount == 0) return
        fun middle(position: Int) = row(position)?.let { (it.top + it.bottom) / 2f }
        val first = list.firstVisiblePosition
        // It may have been left behind while the list scrolled. Its place can
        // also be just outside, next to a row that is taller.
        var place = to.coerceIn(first - 1, first + list.childCount)
        while (top + height > middle(place + 1) ?: Float.POSITIVE_INFINITY) place++
        while (top < middle(place - 1) ?: Float.NEGATIVE_INFINITY) place--
        if (place == to) return
        before = (0 until list.childCount).associate {
            val row = list.getChildAt(it)
            shown(first + it) to row.top + row.translationY
        }
        to = place
        reload()
    }

    /** The rows glide from where they were. */
    fun laidOut() {
        val old = before ?: return
        before = null
        for (offset in 0 until list.childCount) {
            val row = list.getChildAt(offset)
            val way = (old[shown(list.firstVisiblePosition + offset)] ?: continue) - row.top
            if (way != 0f && list.firstVisiblePosition + offset != to) {
                row.translationY = way
                row.animate().translationY(0f).setDuration(150)
            }
        }
        list.post { settle() }
    }

    private fun land(isKept: Boolean) {
        isLanding = true
        if (!isKept) {
            to = from
            reload()
        }
        val goal = row(to)?.top?.toFloat() ?: top
        ValueAnimator.ofFloat(top, goal).apply {
            duration = 150
            addUpdateListener {
                top = it.animatedValue as Float
                list.invalidate()
            }
            addListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(animation: Animator) = finish()
            })
        }.start()
    }

    private fun finish() {
        val (old, new) = from to to
        from = -1
        to = -1
        isLanding = false
        before = null
        picture = null
        reload()
        list.invalidate()
        // The data changes before the rows are drawn again.
        if (old != new) Bridge.nativeEvent(id, old.toString(), new.toDouble())
    }

    /** For people who use a screen reader. */
    fun move(position: Int, by: Int) {
        val place = position + by
        if (from < 0 && position >= 0 && place in 0 until list.count) Bridge.nativeEvent(id, position.toString(), place.toDouble())
    }

    fun draw(canvas: Canvas) {
        val picture = picture ?: return
        canvas.drawRect(0f, top, picture.width.toFloat(), top + picture.height, shadow)
        canvas.drawBitmap(picture, 0f, top, null)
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

    /** A field comes into view with its name above it and what is wrong below it. */
    override fun computeScrollDeltaToGetChildRectOnScreen(rect: Rect): Int {
        if (findFocus() !is EditText) return super.computeScrollDeltaToGetChildRectOnScreen(rect)
        val around = (Bridge.px(32.0) * resources.configuration.fontScale).roundToInt()
        val end = getChildAt(0).height
        return super.computeScrollDeltaToGetChildRectOnScreen(
            Rect(rect.left, max(0, rect.top - around), rect.right, min(end, rect.bottom + around)),
        )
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
            override fun onScrollStateChanged(view: AbsListView, state: Int) {
                isStill = state == OnScrollListener.SCROLL_STATE_IDLE
                position.moved()
            }
            override fun onScroll(view: AbsListView, first: Int, visible: Int, total: Int) {}
        })
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        super.onLayout(changed, left, top, right, bottom)
        position.laidOut(bottom - top to count)
        moving?.laidOut()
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

    /** For a list whose rows can be put in another order. */
    var moving: RowMoving? = null
    var moveNames: List<String>? = null

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        if (moving?.takes(event) == true) return true
        refresh?.watch(event)
        if (event.actionMasked == MotionEvent.ACTION_DOWN) {
            tapX = event.x
            tapY = event.y
            // A finger that stops the list chooses nothing.
            mayTap = isStill
        } else if (event.actionMasked == MotionEvent.ACTION_POINTER_DOWN) {
            mayTap = false
        }
        val taken = super.dispatchTouchEvent(event)
        if (event.actionMasked == MotionEvent.ACTION_UP && mayTap) tapped(event)
        return taken
    }

    private var isStill = true
    private var mayTap = false
    private var tapX = 0f
    private var tapY = 0f

    /** A view with a menu for a long press takes a short one too and does nothing with it. It is for the row. */
    private fun tapped(event: MotionEvent) {
        val isTap = abs(event.x - tapX) <= slop && abs(event.y - tapY) <= slop &&
            event.eventTime - event.downTime < ViewConfiguration.getLongPressTimeout()
        if (!isTap || onItemClickListener == null) return
        val position = pointToPosition(event.x.toInt(), event.y.toInt())
        val row = getChildAt(position - firstVisiblePosition) ?: return
        if (waitsForLongPress(row, event.x - row.left, event.y - row.top) == true) performItemClick(row, position, getItemIdAtPosition(position))
    }

    /** Whether the view that gets a touch there knows only long ones; `null` if none takes it. */
    private fun waitsForLongPress(view: View, x: Float, y: Float): Boolean? {
        if (view is ViewGroup) for (index in view.childCount - 1 downTo 0) {
            val child = view.getChildAt(index)
            val ownX = x + view.scrollX - child.left - child.translationX
            val ownY = y + view.scrollY - child.top - child.translationY
            val isThere = child.visibility == VISIBLE && ownX >= 0 && ownY >= 0 && ownX < child.width && ownY < child.height
            if (isThere) waitsForLongPress(child, ownX, ownY)?.let { return it }
        }
        return if (view.isClickable) false else if (view.isLongClickable) true else null
    }

    /** Ends the touch for the rows and the list. */
    fun letGo() {
        val now = SystemClock.uptimeMillis()
        val cancel = MotionEvent.obtain(now, now, MotionEvent.ACTION_CANCEL, 0f, 0f, 0)
        refresh?.watch(cancel)
        super.dispatchTouchEvent(cancel)
        cancel.recycle()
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
        moving?.draw(canvas)
    }

    /** Offers the gestures to people who use a screen reader or a keyboard. */
    fun describe(row: View) {
        if (swipeName == null && moveNames == null) return
        row.accessibilityDelegate = object : View.AccessibilityDelegate() {
            override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfo) {
                super.onInitializeAccessibilityNodeInfo(host, info)
                val position = getPositionForView(host)
                val offers = listOf(
                    Triple(SWIPE, swipeName, true),
                    Triple(MOVE_UP, moveNames?.first(), position > 0),
                    Triple(MOVE_DOWN, moveNames?.last(), position < count - 1),
                )
                for ((action, name, isPossible) in offers) {
                    if (name != null && isPossible) info.addAction(AccessibilityNodeInfo.AccessibilityAction(action, name))
                }
            }

            override fun performAccessibilityAction(host: View, action: Int, arguments: Bundle?): Boolean {
                val position = getPositionForView(host)
                when (action) {
                    MOVE_UP -> moving?.move(position, -1)
                    MOVE_DOWN -> moving?.move(position, 1)
                    SWIPE -> {}
                    else -> return super.performAccessibilityAction(host, action, arguments)
                }
                if (action == SWIPE && position >= 0) Bridge.nativeEvent(swipeId, null, position.toDouble())
                return true
            }
        }
    }

    private companion object {
        /** Actions of an app have a number that starts like that of a resource. */
        const val SWIPE = 0x7F0F4B01
        const val MOVE_UP = 0x7F0F4B02
        const val MOVE_DOWN = 0x7F0F4B03
    }
}
