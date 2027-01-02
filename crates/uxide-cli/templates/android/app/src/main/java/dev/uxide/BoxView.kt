package dev.uxide

import android.content.Context
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.widget.EditText
import android.widget.ProgressBar
import android.widget.Switch
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** What a container does with its children. */
internal enum class Kind {
    COLUMN,
    ROW,

    /** On top of each other. */
    LAYERS,

    /** The body of an `if` or `for`: its views belong to the container around it. */
    REGION,
}

/**
 * The view behind every container. The rules are those of `layout.rs` in the
 * `uxide` crate, where they have their tests: change both together.
 */
internal class BoxView(context: Context, private val kind: Kind) : ViewGroup(context) {
    val region get() = kind == Kind.REGION

    /** 0 stretch, 1 start, 2 center, 3 end, across the direction. */
    var align = 0
        set(value) { field = value; requestLayout() }

    /** 0 start, 1 center, 2 end, 3 space between, along the direction. */
    var justify = 0
        set(value) { field = value; requestLayout() }

    var gap = 0
        set(value) { field = value; requestLayout() }

    /** Whether children that do not fit go on in another line. */
    var wraps = false
        set(value) { field = value; requestLayout() }

    /** Where the next child goes; at the end if negative. A child that is here already moves there. */
    var nextPosition = -1

    /** For a container that can be dragged. */
    var drag: Dragging? = null

    /** For a container that two fingers can pinch. */
    var pinch: Pinching? = null

    override fun onInterceptTouchEvent(event: MotionEvent): Boolean =
        pinch?.intercepts(event) == true || drag?.intercepts(event) == true || super.onInterceptTouchEvent(event)

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val wasPinched = pinch?.isOn == true
        if (pinch?.touched(event) == true) {
            if (!wasPinched) {
                // The second finger ends what the first one began.
                drag?.stop()
                val cancel = MotionEvent.obtain(event).apply { action = MotionEvent.ACTION_CANCEL }
                super.onTouchEvent(cancel)
                cancel.recycle()
            }
            return true
        }
        val isDragged = drag?.touched(event) == true
        // A tap still belongs to a container that can be tapped too.
        return if (isDragged && event.actionMasked != MotionEvent.ACTION_DOWN) true else super.onTouchEvent(event) || isDragged || pinch != null
    }

    init {
        // Shadows and gliding children reach into the padding, and out of a box that is no larger than they are.
        clipToPadding = false
        clipChildren = false
    }

    override fun shouldDelayChildPressedState() = false

    fun addChild(child: View) {
        if (child is BoxView && child.region) child.clipChildren = clipChildren
        val position = nextPosition
        nextPosition = -1
        val params = LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT)
        if (child.parent === this) {
            // Moved without leaving the window, so a text field keeps its focus and keyboard.
            detachViewFromParent(child)
            attachViewToParent(child, position, params)
            requestLayout()
            invalidate()
        } else {
            addView(child, position, params)
        }
    }

    /** Every child on screen, also those in an `if` or `for`. */
    fun eachView(visit: (View) -> Unit) {
        for (index in 0 until childCount) {
            val child = getChildAt(index)
            if (child is BoxView && child.region) child.eachView(visit) else if (child.visibility != GONE) visit(child)
        }
    }

    /** Whether it wants all the height there is, because something in it scrolls or grows upwards. */
    val fills: Boolean
        get() {
            var fills = false
            eachView { child ->
                val note = Bridge.note(child)
                fills = fills || fills(child, note) || kind != Kind.ROW && note.height == null && note.grow > 0f
            }
            return fills
        }

    private fun fills(child: View, note: Note): Boolean {
        if (note.height != null) return false
        if (Bridge.fills(child)) return true
        if (!note.mayFill) return false
        // An element of the app without a height of its own.
        child.measure(OPEN, OPEN)
        return child.measuredHeight == 0
    }

    // --- Rules ---

    /** A child with what it asks for, and its place. */
    private inner class Item(val view: View) {
        private val note = Bridge.note(view)
        val height = note.height
        val hasWidth = note.width != null
        val fills = fills(view, note)
        val minWidth = note.minWidth ?: 0
        var x = 0f
        var y = 0f
        var width = 0f
        var tall = 0f

        fun clamp(width: Float) = max(min(width, (note.maxWidth ?: Int.MAX_VALUE).toFloat()), minWidth.toFloat())

        /** Its share of what is left along the direction. */
        fun share(isFixed: Boolean): Float = if (isFixed) 0f else if (note.grow > 0f) note.grow else if (fills) 1f else 0f

        /** The natural width, as far as there is space for it. */
        fun wide(limit: Int?): Float {
            note.width?.let { return it.toFloat() }
            val most = listOfNotNull(limit, note.maxWidth).minOrNull()
            // A text field would be as wide as what is typed in it, and grow with it.
            if (view is EditText) return clamp(min(Bridge.px(170.0), most ?: Int.MAX_VALUE).toFloat())
            view.measure(if (most == null) OPEN else MeasureSpec.makeMeasureSpec(most, MeasureSpec.AT_MOST), OPEN)
            return clamp(view.measuredWidth.toFloat())
        }

        fun tall(width: Float): Float {
            if (height != null) return height.toFloat()
            view.measure(exactly(width), OPEN)
            return view.measuredHeight.toFloat()
        }

        /** The width in a column. */
        fun across(space: Float): Float =
            note.width?.toFloat() ?: if (align == 0) clamp(space) else wide(space.roundToInt())

        fun place(isMirrored: Boolean, room: Int) {
            val start = if (isMirrored) room - x - width else x
            val (left, top) = start.roundToInt() to y.roundToInt()
            val (right, bottom) = (start + width).roundToInt() to (y + tall).roundToInt()
            val (wide, high) = exactly((right - left).toFloat()) to exactly((bottom - top).toFloat())
            view.measure(wide, high)
            view.layout(left, top, right, bottom)
        }
    }

    private fun items(): List<Item> = ArrayList<Item>().also { items -> eachView { items += Item(it) } }

    private fun gaps(count: Int) = gap * max(count - 1, 0)

    private fun offset(left: Float) = when (align) { 2 -> left / 2; 3 -> left; else -> 0f }

    /** Where the first child starts, and what is added to each gap. */
    private fun leftover(left: Float, count: Int): Pair<Float, Float> = when (justify) {
        1 -> left / 2 to 0f
        2 -> left to 0f
        3 -> 0f to if (count > 1) left / (count - 1) else 0f
        else -> 0f to 0f
    }

    override fun onMeasure(widthSpec: Int, heightSpec: Int) {
        val mode = MeasureSpec.getMode(widthSpec)
        val given = MeasureSpec.getSize(widthSpec)
        val (across, along) = paddingLeft + paddingRight to paddingTop + paddingBottom
        val limit = if (mode == MeasureSpec.UNSPECIFIED) null else max(given - across, 0)
        val isExact = mode == MeasureSpec.EXACTLY
        val items = if (region) emptyList() else items()
        var width = 0f
        var height = 0f
        when {
            kind == Kind.ROW && wraps -> lines(items, limit).let { (longest, tall) -> width = longest; height = tall }
            kind == Kind.ROW -> {
                setWidths(items, limit, isExact)
                width = items.map { it.width }.sum() + gaps(items.size)
                height = items.maxOfOrNull { it.tall(it.width) } ?: 0f
            }
            else -> {
                width = if (isExact) limit!!.toFloat() else items.maxOfOrNull { it.wide(limit) } ?: 0f
                val heights = items.map { if (kind == Kind.LAYERS && !it.hasWidth) it.tall(width) else it.tall(it.across(width)) }
                height = if (kind == Kind.LAYERS) heights.maxOrNull() ?: 0f else heights.sum() + gaps(items.size)
            }
        }
        val wide = if (isExact) given else min(kotlin.math.ceil(width).toInt() + across, if (limit == null) Int.MAX_VALUE else given)
        val high = kotlin.math.ceil(height).toInt() + along
        setMeasuredDimension(wide, if (MeasureSpec.getMode(heightSpec) == MeasureSpec.EXACTLY) MeasureSpec.getSize(heightSpec) else high)
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        // The container around an `if` or `for` places what is in it.
        if (region) return
        val items = items()
        val width = max(right - left - paddingLeft - paddingRight, 0).toFloat()
        val height = max(bottom - top - paddingTop - paddingBottom, 0).toFloat()
        when {
            kind == Kind.LAYERS -> for (item in items) {
                item.width = if (item.hasWidth) item.wide(null) else width
                item.tall = item.height?.toFloat() ?: height
            }
            kind == Kind.COLUMN -> placeColumn(items, width, height)
            wraps -> lines(items, width.toInt(), true)
            else -> placeRow(items, width, height)
        }
        val isMirrored = layoutDirection == LAYOUT_DIRECTION_RTL
        for (item in items) {
            item.x += paddingStart
            item.y += paddingTop
            item.place(isMirrored, right - left)
        }
        // Last: a view that asks for a layout during its own marks the bodies
        // around it, and with such a mark they would keep later wishes back.
        coverWithRegions(right - left, bottom - top)
    }

    /** The bodies of `if` and `for` are as large as the box, so that places in them are places in the box. */
    private fun coverWithRegions(width: Int, height: Int) {
        for (index in 0 until childCount) (getChildAt(index) as? BoxView)?.takeIf { it.region }?.let {
            it.measure(exactly(width.toFloat()), exactly(height.toFloat()))
            it.layout(0, 0, width, height)
            it.coverWithRegions(width, height)
        }
    }

    private fun placeColumn(items: List<Item>, width: Float, height: Float) {
        for (item in items) {
            item.width = item.across(width)
            item.x = offset(width - item.width)
            item.tall = if (item.share(item.height != null) > 0f) 0f else item.tall(item.width)
        }
        val shares = items.map { it.share(it.height != null) }.sum()
        val left = max(height - gaps(items.size) - items.map { it.tall }.sum(), 0f)
        for (item in items) item.share(item.height != null).let { if (it > 0f) item.tall = left * it / shares }
        val (start, between) = leftover(if (shares > 0f) 0f else left, items.size)
        var y = start
        for (item in items) {
            item.y = y
            y += item.tall + gap + between
        }
    }

    private fun placeRow(items: List<Item>, width: Float, height: Float) {
        setWidths(items, width.toInt(), true)
        val (start, between) = leftover(max(width - gaps(items.size) - items.map { it.width }.sum(), 0f), items.size)
        var x = start
        for (item in items) {
            val stretches = align == 0 && item.view !is Switch && item.view !is ProgressBar
            item.tall = item.height?.toFloat() ?: if (stretches || item.fills) height else item.tall(item.width)
            item.x = x
            item.y = offset(height - item.tall)
            x += item.width + gap + between
        }
    }

    /**
     * The widths of the children of a row. Those that grow share what the
     * others leave. When the others need too much, the widest give way first,
     * so a short text stays whole beside a long one.
     */
    private fun setWidths(items: List<Item>, limit: Int?, isExact: Boolean) {
        for (item in items) item.width = item.wide(null)
        if (limit == null || !isExact && items.map { it.width }.sum() + gaps(items.size) <= limit) return
        var left = max(limit - gaps(items.size) - items.filter { it.hasWidth }.map { it.width }.sum(), 0f)
        val giving = items.filter { it.share(it.hasWidth) == 0f && !it.hasWidth }.sortedBy { it.width }
        giving.forEachIndexed { index, item ->
            // From the narrowest on, each may take an equal part of the rest.
            item.width = min(item.width, max(left / (giving.size - index), item.minWidth.toFloat()))
            left = max(left - item.width, 0f)
        }
        val growing = items.filter { it.share(it.hasWidth) > 0f }.toMutableList()
        while (growing.isNotEmpty()) {
            val all = growing.map { it.share(false) }.sum()
            fun part(item: Item) = left * item.share(false) / all
            // One that reaches its limit leaves the rest to the others.
            val limited = growing.firstOrNull { abs(it.clamp(part(it)) - part(it)) > 0.01f }
            if (limited == null) {
                for (item in growing) item.width = part(item)
                return
            }
            limited.width = limited.clamp(part(limited))
            left = max(left - limited.width, 0f)
            growing -= limited
        }
    }

    /** Breaks a row into lines; returns the longest line and the height. */
    private fun lines(items: List<Item>, limit: Int?, isExact: Boolean = false): Pair<Float, Float> {
        val space = limit?.toFloat() ?: Float.MAX_VALUE
        val lines = ArrayList<MutableList<Item>>()
        var used = 0f
        for (item in items) {
            item.width = item.wide(limit)
            item.tall = item.tall(item.width)
            if (lines.isNotEmpty() && used + gap + item.width <= space + 0.01f) {
                lines.last() += item
                used += gap + item.width
            } else {
                lines += mutableListOf(item)
                used = item.width
            }
        }
        fun length(line: List<Item>) = line.map { it.width }.sum() + gaps(line.size)
        val longest = lines.maxOfOrNull(::length) ?: 0f
        var y = 0f
        for (line in lines) {
            val height = line.maxOf { it.tall }
            val (start, between) = leftover(max((if (isExact) space else longest) - length(line), 0f), line.size)
            var x = start
            for (item in line) {
                item.x = x
                item.y = y + offset(height - item.tall)
                x += item.width + gap + between
            }
            y += height + gap
        }
        return longest to if (lines.isEmpty()) 0f else y - gap
    }

    private companion object {
        val OPEN = MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED)

        fun exactly(size: Float): Int = MeasureSpec.makeMeasureSpec(max(size.roundToInt(), 0), MeasureSpec.EXACTLY)
    }
}
