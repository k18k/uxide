package dev.uxide

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.app.Dialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.DashPathEffect
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Outline
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.LayerDrawable
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.text.Editable
import android.text.InputType
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextPaint
import android.text.TextUtils
import android.text.TextWatcher
import android.text.method.NumberKeyListener
import android.text.style.AbsoluteSizeSpan
import android.text.style.BackgroundColorSpan
import android.text.style.ClickableSpan
import android.text.style.ForegroundColorSpan
import android.text.style.MetricAffectingSpan
import android.text.style.StrikethroughSpan
import android.text.style.StyleSpan
import android.text.style.UnderlineSpan
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.Window
import android.view.WindowInsets
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.view.animation.AlphaAnimation
import android.view.animation.Animation
import android.view.animation.AnimationSet
import android.view.animation.LinearInterpolator
import android.view.animation.RotateAnimation
import android.webkit.WebView
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.Switch
import android.widget.TextView
import java.nio.ByteBuffer
import java.lang.ref.WeakReference
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.util.Locale
import java.util.WeakHashMap
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * The Android side of Uxide. The Rust app builds its screens by calling the
 * few functions here: create a view, set a property, add a child, listen for
 * an event. Events go back to Rust through the `native...` functions.
 *
 * Everything runs on the main thread, except network and image loading,
 * which report back on it.
 */
object Bridge {
    private var activity: Activity? = null
    /** The app without a screen, after a message of a server has started it. */
    private var behind: Context? = null
    private var loaded = false
    private lateinit var root: FrameLayout
    private val main = Handler(Looper.getMainLooper())
    private val notes = WeakHashMap<View, Note>()
    private val sheets = LinkedHashMap<Long, Dialog>()
    /** The sheets that belong to a cover, and are over it. */
    private val sheetsOverCover = HashSet<Long>()

    /** The stack that `push` goes to: the one of the window on top that has one, or that of the app. */
    private val activeStack: StackView?
        get() {
            val shown = sheets.filterKeys { it !in waiting }
            val (over, under) = shown.entries.reversed().partition { it.key in sheetsOverCover }
            return (over.map { it.value } + covers.values.reversed() + under.map { it.value })
                .firstNotNullOfOrNull { dialog -> dialog.window?.decorView?.let(::stackIn) } ?: stackIn(root)
        }

    internal var palette = Palette()

    /** The views with an `element_ref`. */
    private val elements = HashMap<Long, WeakReference<View>>()

    /** That of the app's language, which the system may not have. */
    private var direction = View.LAYOUT_DIRECTION_LOCALE

    internal fun element(id: Long): View? = elements[id]?.get()
    internal fun elements(): Map<Long, View> = elements.mapNotNull { (id, view) -> view.get()?.let { id to it } }.toMap()

    // --- Calls into Rust ------------------------------------------------

    @JvmStatic external fun nativeStart()
    @JvmStatic external fun nativeEvent(id: Long, text: String?, number: Double)
    /** The frames of modules/video. [found] gets the count, width, height and rotation of a newer frame. */
    @JvmStatic external fun nativeFrameNewer(feed: Int, count: Int, found: IntArray): Boolean
    @JvmStatic external fun nativeFrameWrite(feed: Int, width: Int, height: Int, y: ByteBuffer, uv: ByteBuffer): Boolean
    @JvmStatic external fun nativeFrameTaken(
        width: Int, height: Int, rotation: Int, nanoseconds: Long,
        y: ByteBuffer, yRow: Int, u: ByteBuffer, v: ByteBuffer, uvRow: Int, uvStep: Int,
    )
    @JvmStatic external fun nativeScreenTaken(width: Int, height: Int, nanoseconds: Long, points: ByteBuffer, row: Int)
    /** [headers] has a line for each, like `Name: value`. */
    @JvmStatic external fun nativeHttp(id: Long, status: Int, headers: String?, body: ByteArray?, error: String?)
    @JvmStatic external fun nativeRow(list: Long, row: Long, position: Int): View?
    @JvmStatic external fun nativeDark(dark: Boolean)
    @JvmStatic external fun nativeSize(width: Double, height: Double)
    @JvmStatic external fun nativeTextScale(scale: Double)
    @JvmStatic external fun nativeLessMotion(less: Boolean)
    @JvmStatic external fun nativeLink(link: String)
    /** 0 in the background, 1 covered for a moment, 2 in front. */
    @JvmStatic external fun nativeActive(state: Int)
    @JvmStatic external fun nativeKeyboard(visible: Boolean)
    @JvmStatic external fun nativeWake()
    /** Runs the `main` of the app without showing anything. */
    @JvmStatic external fun nativeBegin()
    /** Hands over what a server has sent, or what the user has said to a call. */
    @JvmStatic external fun nativeWoken(id: Long, message: String)

    /** Rust calls this from any thread. */
    @JvmStatic
    fun wake() {
        main.post { nativeWake() }
    }

    // --- Called by the activity ----------------------------------------

    @JvmStatic
    fun start(activity: Activity) {
        this.activity = activity
        load()
        sheets.clear()
        covers.clear()
        waiting.clear()
        sheetsOverCover.clear()
        root = FrameLayout(activity)
        activity.setContentView(root)
        // Keep content clear of the status bar, the navigation bar and the keyboard.
        keepClear(root)
        nativeDark(isDark(activity))
        reportSize(activity)
        reportMotion()
        watchWindow?.invoke(activity.window)
        nativeStart()
    }

    private fun load() {
        if (loaded) return
        System.loadLibrary("uxideapp")
        loaded = true
    }

    private val woken = HashMap<Long, (JSONObject) -> Unit>()
    private var lastWoken = 0L

    /** For libraries in Rust that call Java on their own. */
    @JvmStatic fun appContext(): Context = context().applicationContext

    /** Lets the app look at a message, also when it has no screen. On the main thread; [done] gets its answer. */
    internal fun wakeFor(context: Context, kind: String, message: JSONObject, done: (JSONObject) -> Unit) {
        if (activity == null && behind == null) {
            behind = context.applicationContext
            load()
            nativeBegin()
        }
        val id = ++lastWoken
        woken[id] = done
        nativeWoken(id, "$kind\n$message")
    }

    private var watchWindow: ((Window) -> Unit)? = null

    /** Runs [watch] with each window of the app: its own, and those of sheets and covers. */
    internal fun watchWindows(watch: (Window) -> Unit) {
        watchWindow = watch
        activity?.window?.let(watch)
        for (dialog in sheets.values + covers.values) dialog.window?.let(watch)
    }

    /** Replaces the app's code while it runs, for `uxide run android --hot`. */
    @JvmStatic
    fun reload(activity: Activity, library: String) {
        for (dialog in sheets.values + covers.values) {
            dialog.setOnDismissListener(null)
            dialog.dismiss()
        }
        // Older libraries stay loaded on purpose: values they created may live on.
        System.load(library)
        start(activity)
    }

    private fun keepClear(space: View) {
        space.setOnApplyWindowInsetsListener { view, insets ->
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                nativeKeyboard(insets.isVisible(WindowInsets.Type.ime()))
                val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
                view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            } else {
                @Suppress("DEPRECATION")
                view.setPadding(
                    insets.systemWindowInsetLeft, insets.systemWindowInsetTop,
                    insets.systemWindowInsetRight, insets.systemWindowInsetBottom,
                )
                // Nothing else at the bottom is that high.
                @Suppress("DEPRECATION")
                nativeKeyboard(insets.systemWindowInsetBottom > px(120.0))
            }
            insets
        }
    }

    /** Opens a link that started the app or arrived while it runs. */
    @JvmStatic
    fun link(link: String?) {
        if (!link.isNullOrEmpty() && Modules.catchLink?.invoke(link) != true) nativeLink(link)
    }

    @JvmStatic
    fun active(state: Int) {
        // Before Android 13 nobody tells of a change, but the user comes back from the settings.
        if (state == 2) reportMotion()
        nativeActive(state)
    }

    @JvmStatic
    fun activityResult(request: Int, code: Int, data: Intent?) = Modules.onResult(request, code, data)

    @JvmStatic
    fun permissionResult(request: Int, granted: IntArray) = Modules.onPermissions(request, granted)

    @JvmStatic
    fun configurationChanged(activity: Activity) {
        nativeDark(isDark(activity))
        reportSize(activity)
    }

    /** The window's size without the keyboard, which must not change the layout. */
    private fun reportSize(activity: Activity) {
        val configuration = activity.resources.configuration
        nativeSize(configuration.screenWidthDp.toDouble(), configuration.screenHeightDp.toDouble())
        nativeTextScale(configuration.fontScale.toDouble())
    }

    /** Android keeps this only for as long as somebody else does. */
    private var motionListener: Any? = null

    private fun reportMotion() {
        nativeLessMotion(!moves())
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || motionListener != null) return
        // Comes on any thread.
        val listener = ValueAnimator.DurationScaleChangeListener { scale -> main.post { nativeLessMotion(scale == 0f) } }
        ValueAnimator.registerDurationScaleChangeListener(listener)
        motionListener = listener
    }

    /** Whether the user wants things to move. */
    private fun moves() = Build.VERSION.SDK_INT < Build.VERSION_CODES.O || ValueAnimator.areAnimatorsEnabled()

    /** Handles the system back button. Returns false when there is nothing to go back from. */
    @JvmStatic
    fun back(): Boolean {
        sheets.values.lastOrNull()?.let { sheet ->
            if (!popIn(sheet)) sheet.cancel()
            return true
        }
        return activeStack?.pop() ?: false
    }

    /** Leaves a screen that was pushed inside of a sheet or a cover. */
    private fun popIn(sheet: Dialog): Boolean = sheet.window?.decorView?.let(::stackIn)?.pop() ?: false

    private fun isDark(context: Context): Boolean =
        (context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES

    private fun context(): Context = activity ?: behind!!

    internal fun px(points: Double): Int = (points * context().resources.displayMetrics.density).roundToInt()

    /** A size of text in pixels, with the size set in the system, up to `max` times. */
    private fun textPixels(points: Double, max: Double?): Float {
        val metrics = context().resources.displayMetrics
        val wanted = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, points.toFloat(), metrics)
        return if (max == null) wanted else minOf(wanted, (points * max).toFloat() * metrics.density)
    }

    /** A text whose parts have looks of their own. */
    private fun parts(parts: JSONArray) = SpannableStringBuilder().apply {
        for ((number, part) in (0 until parts.length()).map(parts::getJSONObject).withIndex()) {
            val looks = ArrayList<Any>()
            if (part.getBoolean("link")) looks += PartLink(number)
            if (!part.isNull("color")) looks += ForegroundColorSpan(part.getInt("color"))
            if (!part.isNull("background")) looks += BackgroundColorSpan(part.getInt("background"))
            part.optJSONObject("letters")?.let {
                looks += LettersSpan(typeface(if (it.isNull("font")) null else it.getString("font"), it.getInt("weight")))
            }
            // After the letters, whose typeface it leans.
            if (part.getBoolean("italic")) looks += StyleSpan(Typeface.ITALIC)
            if (part.getBoolean("underline")) looks += UnderlineSpan()
            if (part.getBoolean("strike")) looks += StrikethroughSpan()
            if (!part.isNull("size")) {
                val max = if (part.isNull("maxScale")) null else part.getDouble("maxScale")
                looks += AbsoluteSizeSpan(textPixels(part.getDouble("size"), max).roundToInt())
            }
            val start = length
            append(part.getString("text"))
            for (look in looks) setSpan(look, start, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
    }

    /** A part that can be tapped. TalkBack finds it by its class. */
    private class PartLink(private val number: Int) : ClickableSpan() {
        override fun onClick(view: View) {
            val id = note(view).link
            if (id != 0L) nativeEvent(id, null, number.toDouble())
        }

        // The part says itself what it looks like.
        override fun updateDrawState(paint: TextPaint) = Unit
    }

    /**
     * Shows parts, of which some can be tapped. A touch beside them still belongs to what is around the text, which
     * `LinkMovementMethod` would not allow; and it takes away the "…" of a text that is cut.
     */
    @SuppressLint("ClickableViewAccessibility")
    private fun TextView.showParts(parts: SpannableStringBuilder) {
        text = parts
        val links = parts.getSpans(0, parts.length, PartLink::class.java).sortedBy(parts::getSpanStart)
        if (links.isEmpty()) {
            setOnTouchListener(null)
            setOnKeyListener(null)
            onFocusChangeListener = null
            if (!isTextSelectable) isFocusable = false
            return
        }
        var pressed: PartLink? = null
        setOnTouchListener { _, motion ->
            val link = linkAt(parts, links, motion)
            when (motion.actionMasked) {
                MotionEvent.ACTION_DOWN -> pressed = link
                MotionEvent.ACTION_UP -> if (link != null && link == pressed) link.onClick(this)
                MotionEvent.ACTION_CANCEL -> pressed = null
            }
            pressed != null
        }
        // With a keyboard: the arrows go from one to the next, and Enter opens it.
        isFocusable = true
        var chosen = 0
        fun mark() {
            text = if (!isFocused) parts else SpannableStringBuilder(parts).apply {
                val link = links[chosen]
                setSpan(BackgroundColorSpan(highlightColor), parts.getSpanStart(link), parts.getSpanEnd(link), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            }
        }
        setOnFocusChangeListener { _, _ -> mark() }
        setOnKeyListener { _, key, event ->
            val step = when (key) {
                KeyEvent.KEYCODE_DPAD_RIGHT -> 1
                KeyEvent.KEYCODE_DPAD_LEFT -> -1
                KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_DPAD_CENTER -> 0
                else -> return@setOnKeyListener false
            }
            if (step != 0 && chosen + step !in links.indices) return@setOnKeyListener false
            if (event.action == KeyEvent.ACTION_DOWN) {
                chosen += step
                if (step == 0) links[chosen].onClick(this) else mark()
            }
            true
        }
    }

    /** The link under a finger. A few points beside it are enough, since letters are small. */
    private fun TextView.linkAt(text: Spanned, links: List<PartLink>, motion: MotionEvent): PartLink? {
        val layout = layout ?: return null
        val (x, y) = Pair(motion.x - totalPaddingLeft + scrollX, motion.y - totalPaddingTop + scrollY)
        val slop = px(6.0).toFloat()
        val area = RectF()
        return links.firstOrNull { link ->
            val (start, end) = Pair(text.getSpanStart(link), text.getSpanEnd(link))
            (layout.getLineForOffset(start)..layout.getLineForOffset(end)).any { line ->
                val (from, to) = Pair(maxOf(start, layout.getLineStart(line)), minOf(end, layout.getLineVisibleEnd(line)))
                if (from >= to || layout.getEllipsisCount(line) > 0 && from >= layout.getLineStart(line) + layout.getEllipsisStart(line)) return@any false
                // The place after the last letter of a line can count as the next line.
                val isCut = layout.getLineForOffset(to) != line
                val path = Path().also { layout.getSelectionPath(from, if (isCut) to - 1 else to, it) }
                path.computeBounds(area, true)
                if (isCut) area.union(layout.getLineRight(line), layout.getLineBottom(line).toFloat())
                area.inset(-slop, -slop)
                area.contains(x, y)
            }
        }
    }

    /** Another typeface; `TypefaceSpan` takes one only since Android 9. */
    private class LettersSpan(private val letters: Typeface) : MetricAffectingSpan() {
        override fun updateDrawState(paint: TextPaint) { paint.typeface = letters }
        override fun updateMeasureState(paint: TextPaint) { paint.typeface = letters }
    }

    internal fun note(view: View): Note = notes.getOrPut(view) { Note() }

    // --- Creating views -------------------------------------------------

    @JvmStatic
    fun create(kind: String, text: String?, number: Double): View {
        val context = context()
        return when (kind) {
            "column" -> BoxView(context, Kind.COLUMN)
            "region" -> BoxView(context, Kind.REGION)
            "row" -> BoxView(context, Kind.ROW)
            "layers" -> BoxView(context, Kind.LAYERS)
            "scroll" -> Scroller(context).apply {
                isFillViewport = true
                addView(BoxView(context, Kind.COLUMN), ViewGroup.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            }
            "text" -> TextView(context).apply {
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
            }
            "button" -> TextView(context).apply {
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
                gravity = Gravity.CENTER
                val pad = px(12.0)
                setPadding(pad, pad, pad, pad)
            }
            "input", "textarea" -> EditText(context).apply {
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
                if (kind == "input") {
                    setSingleLine(true)
                    imeOptions = EditorInfo.IME_ACTION_DONE
                    // The keyboard on the screen can take Enter of a real one when it goes down, and the field that
                    // has the focus then only sees it go up. Android would go on to another field for that.
                    var isDown = false
                    setOnKeyListener { _, code, key ->
                        val isEnter = code == KeyEvent.KEYCODE_ENTER || code == KeyEvent.KEYCODE_NUMPAD_ENTER
                        val isLate = isEnter && key.action == KeyEvent.ACTION_UP && !isDown
                        if (isEnter) isDown = key.action == KeyEvent.ACTION_DOWN
                        isLate
                    }
                } else {
                    minLines = 3
                    gravity = Gravity.TOP or Gravity.START
                    inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or
                        InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                }
            }
            "switch" -> Switch(context)
            "spinner" -> ProgressBar(context).apply {
                isIndeterminate = true
                // Quiet, as on iOS, and not in a color of the system that the app does not have.
                indeterminateTintList = ColorStateList.valueOf(palette.secondary)
            }
            "image" -> PictureView(context)
            "icon" -> IconView(context)
            "canvas" -> CanvasView(context).also { note(it).mayFill = true }
            "list" -> RowsView(context).apply { drawLines() }
            "tabs" -> TabsView(context)
            "tab" -> TabPage(context, text ?: "")
            "stack" -> StackView(context, number != 0.0)
            "native" -> instantiate(text ?: "").also { note(it).mayFill = true }
            else -> TextView(context).apply { this.text = "Uxide: unknown element `$kind`" }
        }
    }

    /** Creates a custom element: a View subclass of the app with a `(Context)` constructor. */
    private fun instantiate(className: String): View = try {
        Class.forName(className).getConstructor(Context::class.java).newInstance(context()) as View
    } catch (_: ClassNotFoundException) {
        // One that is built on a library of others is only in an app that used it when it was built.
        TextView(context()).apply {
            text = if (className.startsWith("dev.uxide.")) "the app did not use `${className.substringAfterLast('.')}` when it was built: stop `uxide run` and start it again"
            else "there is no Kotlin class `$className`. Its file belongs in the android folder."
        }
    } catch (error: Throwable) {
        TextView(context()).apply { text = "Uxide: could not create `$className`: ${error.message}" }
    }

    /** A column as high as the screen with one child, which keeps its own height unless it wants more. */
    internal fun column(child: View): View = BoxView(context(), Kind.COLUMN).apply { addChild(child) }

    /** The view that holds a container's children. */
    private fun holder(parent: View): ViewGroup = when (parent) {
        is ScrollView -> parent.getChildAt(0) as ViewGroup
        is StackView -> parent.rootContent
        is TabPage -> parent.content
        else -> parent as ViewGroup
    }

    @JvmStatic
    fun add(parent: View, child: View) {
        when (parent) {
            is TabsView -> parent.addTab(child as TabPage)
            is TabPage -> {
                if (child is StackView) parent.stack = child
                parent.content.addChild(child)
            }
            else -> (holder(parent) as BoxView).addChild(child)
        }
    }

    @JvmStatic
    fun clear(parent: View) {
        val holder = holder(parent) as BoxView
        val children = (0 until holder.childCount).map { holder.getChildAt(it) }
        children.forEach(::release)
        children.forEach(Motion::takeAway)
        holder.removeAllViews()
    }

    /** Tells Rust that the screens pushed on the stacks inside a removed view are gone. */
    private fun release(view: View) {
        if (view is StackView) view.release()
        if (view is ViewGroup) for (index in 0 until view.childCount) release(view.getChildAt(index))
    }

    /** The last stack in a view, or the one inside the top screen of another. */
    private fun stackIn(view: View): StackView? = when (view) {
        is TabsView -> view.selectedTab()?.let(::stackIn)
        is StackView -> view.top()?.let(::stackIn) ?: view
        is ViewGroup -> (view.childCount - 1 downTo 0).firstNotNullOfOrNull { stackIn(view.getChildAt(it)) }
        else -> null
    }

    // --- Properties -----------------------------------------------------

    @JvmStatic
    fun set(view: View, property: String, text: String?, number: Double) {
        val note = note(view)
        when (property) {
            // Text
            "text" -> (view as TextView).let { if (it.text.toString() != text) it.text = text ?: "" }
            "spans" -> (view as TextView).showParts(parts(JSONArray(text)))
            "textSize" -> (view as TextView).setTextSize(TypedValue.COMPLEX_UNIT_PX, textPixels(number, text?.toDouble()))
            "weight" -> { note.weight = number.toInt(); (view as TextView).typeface = typeface(note.family, note.weight) }
            "font" -> { note.family = text; (view as TextView).typeface = typeface(note.family, note.weight) }
            "color" -> when (view) {
                is IconView -> view.color = number.toInt()
                is TextView -> view.setTextColor(number.toInt())
            }
            "wide" -> (view as TabsView).setWide(number != 0.0)
            "selected" -> (view as TabsView).select(number.toInt())
            "hintColor" -> (view as TextView).setHintTextColor(number.toInt())
            "maxLines" -> (view as TextView).apply {
                maxLines = if (number > 0) number.toInt() else Int.MAX_VALUE
                // The only way to a "…" in a text that can be selected.
                if (isTextSelectable && number == 1.0) isSingleLine = true
                ellipsize = if (number > 0) TextUtils.TruncateAt.END else null
            }
            "lineHeight" -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                (view as TextView).lineHeight = textPixels(number, text?.toDouble()).roundToInt()
            }
            "align" -> (view as TextView).gravity = when (number.toInt()) {
                1 -> Gravity.CENTER_HORIZONTAL
                2 -> Gravity.END
                else -> Gravity.START
            }
            "hint" -> (view as EditText).hint = text
            "bare" -> (view as EditText).apply {
                background = null
                setPadding(0, 0, 0, 0)
                minimumHeight = 0
                minHeight = 0
                minLines = 1
            }
            // It scrolls by itself from there on.
            "mostLines" -> (view as EditText).apply {
                maxLines = number.toInt()
                minLines = minOf(minLines, maxLines)
            }
            "returnKey" -> (view as EditText).imeOptions = when (text) {
                "go" -> EditorInfo.IME_ACTION_GO
                "next" -> EditorInfo.IME_ACTION_NEXT
                "search" -> EditorInfo.IME_ACTION_SEARCH
                "send" -> EditorInfo.IME_ACTION_SEND
                else -> EditorInfo.IME_ACTION_DONE
            }
            "stick" -> when (view) {
                is Scroller -> view.position.sticks = true
                is RowsView -> view.position.sticks = true
            }
            "inputType" -> (view as EditText).let {
                if (number.toInt() == DecimalKeys.TYPE) it.keyListener = DecimalKeys() else it.inputType = number.toInt()
                // A type for passwords brings a font of its own.
                it.typeface = typeface(note.family, note.weight)
            }
            // The line under a field, which would keep the colors of the system's theme.
            "lineColor" -> { note.line = number.toInt(); (view as EditText).showLine(note) }
            "focusColor" -> { note.focus = number.toInt(); (view as EditText).showLine(note) }
            "autofill" -> if (text != null) view.setAutofillHints(text)
            "usable" -> view.isEnabled = number != 0.0
            "selectable" -> (view as TextView).setTextIsSelectable(true)
            "markColor" -> (view as TextView).showMarks(number.toInt())
            "enabled" -> {
                view.isEnabled = number != 0.0
                dim(view, number == 0.0)
            }
            "tint" -> (view as Switch).let {
                val states = arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf())
                val accent = number.toInt()
                it.thumbTintList = android.content.res.ColorStateList(states, intArrayOf(accent, Color.WHITE))
                it.trackTintList = android.content.res.ColorStateList(
                    states, intArrayOf(accent and 0x00FFFFFF or 0x66000000, palette.secondary and 0x00FFFFFF or 0x66000000),
                )
            }
            "checked" -> (view as Switch).let { if (it.isChecked != (number != 0.0)) it.isChecked = number != 0.0 }

            // Containers
            "padding" -> px(number).let { holder(view).setPadding(it, it, it, it) }
            "sides" -> text!!.split(",").map { px(it.toDouble()) }.let { (start, top, end, bottom) ->
                holder(view).setPaddingRelative(start, top, end, bottom)
            }
            "gap" -> (holder(view) as? BoxView)?.gap = px(number)
            "alignItems" -> (holder(view) as? BoxView)?.align = number.toInt()
            "justify" -> (holder(view) as? BoxView)?.justify = number.toInt()
            "background" -> { note.shades = null; setBackground(view, note, number.toInt()) }
            "gradient" -> { note.shades = Shades(text!!); setBackground(view, note, Color.TRANSPARENT) }
            "corner" -> { note.setCorners(px(number), px(number)); restyle(view, note) }
            "corners" -> text!!.split(",").map { px(it.toDouble()) }.let { (above, below) ->
                note.setCorners(above, below)
                restyle(view, note)
            }
            "borders" -> { note.borders = text!!.split(",").map { px(it.toDouble()) }; restyle(view, note) }
            "shadow" -> view.elevation = px(number).toFloat()
            "wrap" -> (view as BoxView).wraps = true
            "borderColor" -> { note.borderColor = number.toInt(); restyle(view, note) }

            // Frame
            "grow" -> note.grow = number.toFloat()
            "width" -> { note.width = px(number); view.requestLayout() }
            "minWidth" -> { note.minWidth = px(number); view.requestLayout() }
            "maxWidth" -> { note.maxWidth = px(number); view.requestLayout() }
            "height" -> { note.height = px(number); view.requestLayout() }
            "opacity" -> { note.opacity = number.toFloat(); move(view, note) }
            "offsetX" -> { note.offsetX = px(number).toFloat(); move(view, note) }
            "offsetY" -> { note.offsetY = px(number).toFloat(); move(view, note) }
            "scale" -> { note.scale = number.toFloat(); move(view, note) }
            "rotate" -> { note.turn = number.toFloat(); move(view, note) }
            "flip" -> {
                note.flip = number.toFloat()
                // The eye is 800 points away, as on the other platforms. Android counts in inches of 72 pixels.
                view.cameraDistance = px(800.0) * view.resources.displayMetrics.densityDpi / 72f
                move(view, note)
            }
            "spin" -> { note.spin = number.toLong(); repeat(view, note) }
            "pulse" -> { note.pulse = number.toLong(); repeat(view, note) }
            "animate" -> note.animate = number.toLong()
            "glide" -> {
                note.glide = number.toLong()
                // Children glide outside of the `if` or `for` they are in.
                (view as? BoxView)?.clipChildren = false
            }
            "disappear" -> note.disappear = text
            // A picture appears when it is loaded.
            "appear" -> if (view is PictureView) view.fades = true else appear(view, note, text ?: "")

            // Images and icons
            "headers" -> (view as PictureView).headers = text.orEmpty().lines().filter { ": " in it }
                .map { it.substringBefore(": ") to it.substringAfter(": ") }
            "src" -> (view as PictureView).show(text ?: "")
            "alt" -> view.contentDescription = text
            "label" -> {
                note.label = text
                // The description of a text field would hide what is typed in it.
                if (view !is EditText) view.contentDescription = text
                describe(view)
            }
            "chosen" -> view.isSelected = number != 0.0
            "icon" -> when (view) {
                is IconView -> view.setOutline(text ?: "", number)
                is TabPage -> view.setIcon(text ?: "")
            }
            "iconSize" -> (view as IconView).setSize(px(number))

            // Lists, tabs, stacks
            "count" -> (view as ListView).let { list ->
                note.count = number.toInt()
                (list.adapter as? BaseAdapter)?.notifyDataSetChanged()
            }
            "swipeName" -> (view as RowsView).swipeName = text
            "moveNames" -> (view as RowsView).moveNames = text?.split('\n')
            "separators" -> (view as RowsView).let { it.lineInset = if (number < 0) null else px(number); it.drawLines() }
            "selectableRows" -> (view as ListView).let { if (number == 0.0) it.selector = ColorDrawable(Color.TRANSPARENT) }
            "rowId" -> note.rowId = number.toLong()
            "badge" -> (view as TabPage).setBadge(text ?: "")
            "value" -> setValue(view, number)
            "data" -> setData(view, text ?: "null")
            "shapes" -> (view as CanvasView).show(JSONArray(text))
        }
    }

    /** `setData(String)` on a custom element. A mistake in it is worth knowing about. */
    private fun setData(view: View, json: String) {
        val set = try {
            view.javaClass.getMethod("setData", String::class.java)
        } catch (_: NoSuchMethodException) {
            return
        }
        set.invoke(view, json)
    }

    /** `setValue(double)` on a custom element, if it has one. */
    private fun setValue(view: View, value: Double) {
        try {
            view.javaClass.getMethod("setValue", Double::class.javaPrimitiveType).invoke(view, value)
        } catch (_: Throwable) {
        }
    }

    /** Lets a custom element report a number to the Rust side. */
    @JvmStatic
    fun emit(view: View, value: Double) {
        val id = note(view).valueId
        if (id != 0L) nativeEvent(id, null, value)
    }

    /** Lets a custom element report anything to the Rust side, as JSON. */
    @JvmStatic
    fun emit(view: View, json: String) {
        val id = note(view).eventId
        if (id != 0L) nativeEvent(id, json, 0.0)
    }

    /** Opens a file of the app by the address that `asset` gives; null for any other address. */
    internal fun openAsset(address: String): java.io.InputStream? {
        val start = "file:///android_asset/"
        return if (address.startsWith(start)) context().assets.open(android.net.Uri.decode(address.removePrefix(start))) else null
    }

    /** The app's font files: family -> (weight -> typeface), read from the list the build wrote. */
    private val fonts: Map<String, Map<Int, Typeface>> by lazy {
        val families = HashMap<String, HashMap<Int, Typeface>>()
        try {
            val assets = context().assets
            assets.open("fonts/index.tsv").bufferedReader().forEachLine { line ->
                val parts = line.split("\t")
                if (parts.size == 3) {
                    families.getOrPut(parts[0]) { HashMap() }[parts[1].toInt()] =
                        Typeface.createFromAsset(assets, "fonts/${parts[2]}")
                }
            }
        } catch (_: Throwable) {
        }
        families
    }

    /** Draws a text of a canvas in points, as large as the user wants texts. */
    internal fun letters(label: JSONObject, metrics: android.util.DisplayMetrics) = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        val scaled = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, label.getDouble("size").toFloat(), metrics)
        textSize = scaled / metrics.density
        typeface = typeface(if (label.isNull("font")) null else label.getString("font"), label.getInt("weight"))
    }

    /** The width of a text, how far it goes above its line, and the height of a line. */
    private fun textSize(label: JSONObject): String? {
        val paint = letters(label, (activity ?: return null).resources.displayMetrics)
        val (above, below) = paint.fontMetrics.let { -it.ascent to it.descent }
        return "${paint.measureText(label.getString("text"))} $above ${above + below}"
    }

    /** The typeface for a family (the system's when null or unknown) at a weight. */
    internal fun typeface(family: String?, weight: Int): Typeface {
        val files = family?.let { fonts[it] }
        if (files != null && files.isNotEmpty()) {
            // The file with the closest weight.
            return files.minByOrNull { kotlin.math.abs(it.key - weight) }!!.value
        }
        val usual = if (family == "monospace") Typeface.MONOSPACE else Typeface.DEFAULT
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) Typeface.create(usual, weight, false)
        else Typeface.create(usual, if (weight >= 600) Typeface.BOLD else Typeface.NORMAL)
    }

    /** Rebuilds a view's background from its color, corners and border. */
    /** Shows that a view cannot be used now. */
    internal fun dim(view: View, isDim: Boolean) {
        note(view).dim = if (isDim) 0.4f else 1f
        view.alpha = note(view).shown
    }

    /** Brings a view to where its opacity, offset, scale and rotation say, at once or bit by bit. */
    private fun move(view: View, note: Note) {
        if (note.animate > 0 && view.isAttachedToWindow) {
            view.animate().alpha(note.shown).translationX(note.offsetX).translationY(note.offsetY)
                .scaleX(note.scale).scaleY(note.scale).rotation(note.turn).rotationY(note.flip)
                .setDuration(note.animate)
            return
        }
        view.alpha = note.shown
        view.translationX = note.offsetX
        view.translationY = note.offsetY
        view.scaleX = note.scale
        view.scaleY = note.scale
        view.rotation = note.turn
        view.rotationY = note.flip
    }

    private fun appear(view: View, note: Note, motion: String) {
        view.alpha = 0f
        if (motion == "rise") view.translationY = note.offsetY + px(16.0)
        if (motion == "grow") { view.scaleX = note.scale * 0.9f; view.scaleY = note.scale * 0.9f }
        view.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(attached: View) {
                view.removeOnAttachStateChangeListener(this)
                view.animate().alpha(note.shown).translationY(note.offsetY).scaleX(note.scale).scaleY(note.scale)
                    .setDuration(if (note.animate > 0) note.animate else 250)
            }

            override fun onViewDetachedFromWindow(detached: View) {}
        })
    }

    /** Turns a view, or lets it fade and come back, for as long as it is shown. */
    private fun repeat(view: View, note: Note) {
        if (!note.repeats) {
            note.repeats = true
            // Android ends it when the view leaves the window.
            view.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
                override fun onViewAttachedToWindow(attached: View) = repeat(attached, note)
                override fun onViewDetachedFromWindow(detached: View) {}
            })
        }
        view.clearAnimation()
        if (!view.isAttachedToWindow || !moves()) return
        val motions = AnimationSet(false)
        if (note.spin > 0) {
            val middle = Animation.RELATIVE_TO_SELF
            motions.addAnimation(RotateAnimation(0f, 360f, middle, 0.5f, middle, 0.5f).apply {
                duration = note.spin
                repeatCount = Animation.INFINITE
                interpolator = LinearInterpolator()
            })
        }
        if (note.pulse > 0) {
            motions.addAnimation(AlphaAnimation(1f, 0.35f).apply {
                duration = note.pulse / 2
                repeatCount = Animation.INFINITE
                repeatMode = Animation.REVERSE
            })
        }
        if (motions.animations.isNotEmpty()) view.startAnimation(motions)
    }

    private fun setBackground(view: View, note: Note, color: Int) {
        val before = note.background
        note.backgroundChange?.cancel()
        if (note.animate <= 0 || before == null || !view.isAttachedToWindow) {
            note.background = color
            return restyle(view, note)
        }
        note.backgroundChange = android.animation.ValueAnimator.ofArgb(before, color).apply {
            duration = note.animate
            addUpdateListener { note.background = it.animatedValue as Int; restyle(view, note) }
            start()
        }
    }

    private fun restyle(view: View, note: Note) {
        val isFrame = note.borders.distinct().size == 1
        val shape = Backdrop(note.shades, note.corners, if (isFrame) note.borders[0] / 2f else 0f)
        shape.setColor(note.background ?: Color.TRANSPARENT)
        shape.cornerRadii = note.corners
        val lineColor = note.borderColor ?: palette.separator
        if (isFrame && note.borders[0] > 0) shape.setStroke(note.borders[0], lineColor)
        view.background = if (isFrame) shape else SingleLines(shape, note.borders, lineColor, view)
        view.clipToOutline = note.corners.any { it > 0 }
    }

    // --- Events ---------------------------------------------------------

    @JvmStatic
    fun listen(view: View, event: String, id: Long) {
        when (event) {
            "link" -> note(view).link = id
            "click" -> {
                view.isClickable = true
                describe(view)
                view.setOnClickListener { nativeEvent(id, null, 0.0) }
                // Dim while a finger is on it.
                view.setOnTouchListener { touched, motion ->
                    if (touched.isEnabled) when (motion.actionMasked) {
                        MotionEvent.ACTION_DOWN -> touched.alpha = 0.55f * note(touched).shown
                        MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> touched.alpha = note(touched).shown
                    }
                    false
                }
            }
            "text" -> (view as EditText).addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
                override fun afterTextChanged(s: Editable?) = nativeEvent(id, s?.toString() ?: "", 0.0)
            })
            "submit" -> (view as EditText).setOnEditorActionListener { field, asked, key ->
                val action = field.imeOptions and EditorInfo.IME_MASK_ACTION
                // The Enter key of a real keyboard, which names no action. It counts when it goes up: the field that
                // gets the focus before would take that for an Enter of its own.
                val isKey = asked == EditorInfo.IME_NULL && key != null && field.inputType and InputType.TYPE_TEXT_FLAG_MULTI_LINE == 0
                if (isKey && key?.action == KeyEvent.ACTION_DOWN) {
                    true
                } else if (isKey || asked == action) {
                    // On to the next field the keyboard stays.
                    if (action != EditorInfo.IME_ACTION_NEXT) hideKeyboard(field)
                    nativeEvent(id, null, 0.0)
                    true
                } else false
            }
            "focus" -> view.setOnFocusChangeListener { _, hasFocus -> nativeEvent(id, null, if (hasFocus) 1.0 else 0.0) }
            "change" -> (view as Switch).setOnCheckedChangeListener { _, checked ->
                nativeEvent(id, null, if (checked) 1.0 else 0.0)
            }
            "rows" -> (view as RowsView).adapter = RowAdapter(view, id)
            "swipe" -> (view as RowsView).swipeId = id
            "longPress" -> {
                view.setOnLongClickListener { nativeEvent(id, null, 0.0); true }
                describe(view)
            }
            "drag" -> (view as? BoxView)?.drag = Dragging(view, id)
            "pinch" -> (view as? BoxView)?.pinch = Pinching(view, id)
            "move" -> (view as RowsView).let { it.moving = RowMoving(it, id) }
            "refresh" -> when (view) {
                is Scroller -> view.refresh = PullToRefresh(view, id)
                is RowsView -> view.refresh = PullToRefresh(view, id)
            }
            "select" -> (view as ListView).setOnItemClickListener { _, _, position, _ ->
                nativeEvent(id, null, position.toDouble())
            }
            "value" -> note(view).valueId = id
            "event" -> note(view).eventId = id
            "size" -> (view as CanvasView).sizeId = id
            "hold" -> (view as CanvasView).holdId = id
            "imageLoad" -> (view as PictureView).loadId = id
            "imageError" -> (view as PictureView).errorId = id
            "tab" -> (view as TabsView).onSelect = { position -> nativeEvent(id, null, position.toDouble()) }
        }
    }

    /** Where a finger came down, to tell a tap from everything else. */
    private var downX = 0f
    private var downY = 0f

    /**
     * Every window of the app asks before its views get a touch: a tap beside the fields closes the
     * keyboard, which Android leaves to each app.
     */
    @JvmStatic
    fun touched(window: Window, event: MotionEvent) {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) {
            downX = event.x
            downY = event.y
        }
        if (event.actionMasked != MotionEvent.ACTION_UP) return
        val field = window.currentFocus as? EditText ?: return
        val slop = ViewConfiguration.get(field.context).scaledTouchSlop
        val isTap = abs(event.x - downX) <= slop && abs(event.y - downY) <= slop &&
            event.eventTime - event.downTime < ViewConfiguration.getLongPressTimeout()
        if (isTap && !isWanted(window.decorView, event.x, event.y)) hideKeyboard(field)
    }

    /** Whether something there does a thing of its own: who sends a message goes on typing. */
    private fun isWanted(view: View, x: Float, y: Float): Boolean {
        if (view is EditText || view is WebView) return true
        if (view is ListView) {
            if (view.onItemClickListener != null && view.pointToPosition(x.toInt(), y.toInt()) >= 0) return true
        } else if (view.isClickable) {
            // A list always says that it is.
            return true
        }
        if (view !is ViewGroup) return false
        return (0 until view.childCount).any { index ->
            val child = view.getChildAt(index)
            val (ownX, ownY) = x + view.scrollX - child.left - child.translationX to y + view.scrollY - child.top - child.translationY
            child.visibility == View.VISIBLE && ownX >= 0 && ownY >= 0 && ownX < child.width && ownY < child.height &&
                isWanted(child, ownX, ownY)
        }
    }

    private fun hideKeyboard(view: View) {
        val keyboard = view.context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
        keyboard.hideSoftInputFromWindow(view.windowToken, 0)
        view.clearFocus()
    }

    /** Feeds a ListView from Rust, reusing the row views Android hands back. */
    private class RowAdapter(private val list: RowsView, private val listId: Long) : BaseAdapter() {
        override fun getCount(): Int = note(list).count
        override fun getItem(position: Int): Any = position
        override fun getItemId(position: Int): Long = position.toLong()
        override fun getView(position: Int, convertView: View?, parent: ViewGroup?): View {
            val rowId = convertView?.let { note(it).rowId } ?: 0L
            // A new row is built by Rust; a reused one is only told its new position.
            val row = nativeRow(listId, rowId, list.moving?.shown(position) ?: position)?.also { list.describe(it) } ?: convertView!!
            list.moving?.prepare(row, position)
            return row
        }
    }

    // --- Actions ----------------------------------------------------------

    @JvmStatic
    fun act(name: String, view: View?, text: String?, number: Double) {
        // These need no screen.
        when (name) {
            "timeout" -> return main.postDelayed({ nativeEvent(number.toLong(), null, 0.0) }, (text ?: "0").toLong()).let {}
            "store" -> {
                val (key, value) = (text ?: "\n").split("\n", limit = 2).let { it[0] to it.getOrElse(1) { "" } }
                val editor = context().getSharedPreferences("uxide", Context.MODE_PRIVATE).edit()
                if (number != 0.0) editor.putString(key, value) else editor.remove(key)
                return editor.apply()
            }
            "module" -> return Modules.call(context().applicationContext, activity, text ?: "", number.toLong())
            "cancelModule" -> return Modules.cancel(number.toLong())
            "woken" -> return woken.remove(number.toLong())?.invoke(JSONObject(text?.ifEmpty { "{}" } ?: "{}")) ?: Unit
        }
        val activity = activity ?: return
        when (name) {
            "root" -> {
                release(root)
                root.removeAllViews()
                root.addView(column(view!!), FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
            }
            "push" -> activeStack?.push(view!!, number.toLong(), text!!)
            "replace" -> activeStack?.replace(view!!, number.toLong())
            "title" -> note(view!!).let { it.title = text ?: ""; it.screen?.show(it) }
            "actions" -> note(view!!).let { it.actions = JSONArray(text); it.screen?.show(it) }
            "direction" -> {
                direction = if (number == 1.0) View.LAYOUT_DIRECTION_RTL else View.LAYOUT_DIRECTION_LTR
                activity.window.decorView.layoutDirection = direction
            }
            "keep" -> {
                // Now and then: in a debug build every element is kept.
                if (elements.size % 500 == 0) elements.values.removeAll { it.get() == null }
                elements[number.toLong()] = WeakReference(view)
            }
            "pop" -> activeStack?.pop()
            "popToRoot" -> while (activeStack?.pop() == true) Unit
            "sheet" -> {
                showSheet(activity, view!!, text!!.toLong(), number.toLong(), underCovers = true)
            }
            "coverSheet" -> showSheet(activity, view!!, text!!.toLong(), number.toLong())
            "cover" -> showCover(activity, view!!, text!!.toLong(), number.toLong())
            "uncover" -> {
                covers.remove(number.toLong())?.dismiss()
                if (covers.isEmpty()) {
                    for (id in waiting.keys) sheets[id]?.show()
                    waiting.clear()
                }
            }
            "dismiss" -> {
                val id = number.toLong()
                val screen = waiting.remove(id)
                if (screen == null) {
                    // Taken out now, since the window closes later: a screen pushed right after this
                    // belongs under the sheet and not into it.
                    sheets.remove(id)?.dismiss()
                } else {
                    sheets.remove(id)?.window?.decorView?.let(::release)
                    nativeEvent(screen, "removed", 0.0)
                }
            }
            "holdSheet" -> sheets[number.toLong()]?.setCancelable(text != "yes")
            "alert" -> {
                val details = JSONObject(text!!)
                fun label(name: String, usual: Int): String =
                    if (details.isNull(name)) activity.getString(usual) else details.getString(name)
                val style = if (dark) android.R.style.Theme_Material_Dialog_Alert else android.R.style.Theme_Material_Light_Dialog_Alert
                val builder = AlertDialog.Builder(activity, style).setTitle(details.getString("title"))
                details.getString("message").let { if (it.isNotEmpty()) builder.setMessage(it) }
                val action = label("action", android.R.string.ok)
                if (number != 0.0) {
                    builder.setNegativeButton(label("cancel", android.R.string.cancel), null)
                    builder.setPositiveButton(action) { _, _ -> nativeEvent(number.toLong(), null, 0.0) }
                } else {
                    builder.setPositiveButton(action, null)
                }
                // After the action nobody listens any more.
                if (number != 0.0) builder.setOnDismissListener { nativeEvent(number.toLong(), null, 1.0) }
                val dialog = builder.show()
                // The theme writes them in capitals, which is wrong in some languages.
                for (which in listOf(AlertDialog.BUTTON_NEGATIVE, AlertDialog.BUTTON_POSITIVE)) dialog.getButton(which)?.isAllCaps = false
                dialog.getButton(AlertDialog.BUTTON_NEGATIVE)?.setTextColor(palette.accent)
                dialog.getButton(AlertDialog.BUTTON_POSITIVE)
                    ?.setTextColor(if (details.getBoolean("destructive")) Color.rgb(0xFF, 0x3B, 0x30) else palette.accent)
            }
            "appSettings" -> activity.startActivity(
                Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, android.net.Uri.parse("package:${activity.packageName}")),
            )
            "frame" -> android.view.Choreographer.getInstance().postFrameCallback { began ->
                // The clock of "now" goes on while the phone sleeps, that of frames does not.
                val age = System.nanoTime() - began
                nativeEvent(number.toLong(), null, (SystemClock.elapsedRealtimeNanos() - age) / 1_000_000.0)
            }
            "open" -> try {
                activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(text)))
            } catch (_: Throwable) {
            }
            "clipboard" -> (activity.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager)
                .setPrimaryClip(ClipData.newPlainText("", text))
            "haptic" -> root.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
            "share" -> activity.startActivity(
                Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null),
            )
            "focus" -> view?.postDelayed({
                view.requestFocus()
                (activity.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager).showSoftInput(view, 0)
            }, number.toLong())
            "blur" -> (view ?: activity.currentFocus)?.let { if (it.hasFocus()) hideKeyboard(it) }
            "scrollTo" -> when (view) {
                is Scroller -> view.position.ask(text ?: "", number)
                is RowsView -> view.position.ask(text ?: "", number)
            }
            "forgetPictures" -> Pictures.forget()
            "places" -> Motion.before(view!!)
            "relayout" -> view?.requestLayout()
            "refreshed" -> when (view) {
                is Scroller -> view.refresh?.stop()
                is RowsView -> view.refresh?.stop()
            }
            "position" -> (view as BoxView).nextPosition = number.toInt()
            "remove" -> {
                release(view!!)
                Motion.takeAway(view)
            }
            "removed" -> note(view!!).removedId = number.toLong()
            "palette" -> applyPalette(activity, text ?: "", number != 0.0)
        }
    }

    @JvmStatic
    fun ask(name: String, text: String?): String? = when (name) {
            "dataFolder" -> context().filesDir?.path
            "cacheFolder" -> context().cacheDir?.path
        "storage" -> context().getSharedPreferences("uxide", Context.MODE_PRIVATE)?.getString(text, null)
        "locale" -> Locale.getDefault().toLanguageTag()
        "textSize" -> textSize(JSONObject(text ?: "{}"))
        "localTime" -> java.text.SimpleDateFormat("yyyy-MM-dd'T'HH:mm", Locale.US)
            .format(java.util.Date(text?.toDouble()?.toLong() ?: System.currentTimeMillis()))
        "now" -> SystemClock.elapsedRealtime().toString()
        else -> null
    }

    private fun ask(method: String, url: URL, headers: String, body: ByteArray?): HttpURLConnection {
        val connection = url.openConnection() as HttpURLConnection
        connection.useCaches = false
        connection.requestMethod = method
        connection.connectTimeout = 30_000
        connection.readTimeout = 30_000
        headers.lineSequence().forEach { line ->
            val split = line.indexOf(": ")
            if (split > 0) connection.setRequestProperty(line.substring(0, split), line.substring(split + 2))
        }
        if (method != "GET" && method != "HEAD") {
            // Without this, Android keeps the body and sends the request again by itself when
            // the connection breaks, up to four times: also a payment that has gone through.
            val bytes = body ?: ByteArray(0)
            connection.instanceFollowRedirects = false
            connection.doOutput = true
            connection.setFixedLengthStreamingMode(bytes.size)
            connection.outputStream.use { it.write(bytes) }
        }
        return connection
    }

    @JvmStatic
    fun http(id: Long, method: String, url: String, headers: String, body: ByteArray?) {
        Thread {
            try {
                openAsset(url)?.use { file ->
                    val bytes = file.readBytes()
                    main.post { nativeHttp(id, 200, null, bytes, null) }
                    return@Thread
                }
                var connection = ask(method, URL(url), headers, body)
                if (method != "GET" && method != "HEAD") {
                    // The answer to a change can be somewhere else, for a plain GET.
                    var steps = 0
                    while (connection.responseCode in 301..303 && steps++ < 20) {
                        val from = connection.url
                        val to = URL(from, connection.getHeaderField("Location") ?: break)
                        if (to.protocol != from.protocol) break
                        connection.disconnect()
                        // Who the user is, is nobody else's business.
                        val own = if (to.authority == from.authority) headers else headers.lineSequence()
                            .filterNot { it.startsWith("Authorization:", true) || it.startsWith("Cookie:", true) }.joinToString("\n")
                        connection = ask("GET", to, own, null)
                    }
                }
                val status = connection.responseCode
                val bytes = (if (status >= 400) connection.errorStream else connection.inputStream)?.use { it.readBytes() }
                val answered = connection.headerFields.entries.filter { it.key != null }
                    .flatMap { (name, values) -> values.map { "$name: $it" } }.joinToString("\n")
                main.post { nativeHttp(id, status, answered, bytes ?: ByteArray(0), null) }
            } catch (error: Throwable) {
                main.post { nativeHttp(id, 0, null, null, error.message ?: "Could not reach the server") }
            }
        }.start()
    }

    /** The screens over everything. */
    private val covers = LinkedHashMap<Long, Dialog>()

    /**
     * Sheets of the app that wait for the covers to go, since a new window is
     * always on top, each with the screen in it.
     */
    private val waiting = LinkedHashMap<Long, Long>()

    /** A window of its own, since sheets are windows too. */
    private fun showCover(activity: Activity, content: View, id: Long, screen: Long) {
        activity.currentFocus?.let(::hideKeyboard)
        val dialog = object : Dialog(activity, dev.uxide.host.R.style.Theme_Uxide) {
            override fun dispatchTouchEvent(event: MotionEvent): Boolean {
                touched(window!!, event)
                return super.dispatchTouchEvent(event)
            }

            // Only the app takes a cover away, but a screen pushed in it can be left.
            @Deprecated("Deprecated in Java")
            override fun onBackPressed() {
                popIn(this)
            }
        }
        val space = FrameLayout(activity)
        space.addView(column(content), ViewGroup.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        keepClear(space)
        dialog.setContentView(space)
        dialog.setCancelable(false)
        dialog.setOnDismissListener {
            release(content)
            nativeEvent(screen, "removed", 0.0)
        }
        dialog.window?.setLayout(MATCH_PARENT, MATCH_PARENT)
        covers[id] = dialog
        dressWindow(dialog.window!!)
        watchWindow?.invoke(dialog.window!!)
        dialog.show()
    }

    /** [id] names the sheet, [screen] what is in it. */
    private fun showSheet(activity: Activity, content: View, id: Long, screen: Long, underCovers: Boolean = false) {
        val dialog = object : Dialog(activity) {
            override fun dispatchTouchEvent(event: MotionEvent): Boolean {
                touched(window!!, event)
                return super.dispatchTouchEvent(event)
            }

            @Deprecated("Deprecated in Java")
            override fun onBackPressed() {
                @Suppress("DEPRECATION")
                if (!popIn(this)) super.onBackPressed()
            }
        }
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE)
        val scroller = ScrollView(activity)
        scroller.addView(content, ViewGroup.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        dialog.setContentView(scroller)
        dialog.window?.apply {
            setGravity(Gravity.BOTTOM)
            setLayout(MATCH_PARENT, WRAP_CONTENT)
            val radius = px(16.0).toFloat()
            setBackgroundDrawable(GradientDrawable().apply {
                setColor(palette.background)
                cornerRadii = floatArrayOf(radius, radius, radius, radius, 0f, 0f, 0f, 0f)
            })
        }
        // Only the user cancels; the app dismisses.
        dialog.setOnCancelListener { nativeEvent(screen, "cancelled", id.toDouble()) }
        dialog.setOnDismissListener {
            sheets.remove(id)
            sheetsOverCover.remove(id)
            release(content)
            nativeEvent(screen, "removed", 0.0)
        }
        sheets[id] = dialog
        if (!underCovers) sheetsOverCover.add(id)
        dialog.window?.let { watchWindow?.invoke(it) }
        if (underCovers && covers.isNotEmpty()) waiting[id] = screen else dialog.show()
    }

    /** Whether the app shows its dark colors. */
    internal var dark = false
        private set

    /** The colors of the parts Uxide draws itself: bars, tab bars, the window. */
    private fun applyPalette(activity: Activity, colors: String, dark: Boolean) {
        val values = colors.split(",").map { it.toLong().toInt() }
        this.dark = dark
        palette = Palette(values[0], values[1], values[2], values[3], values[4])
        root.setBackgroundColor(palette.background)
        for (window in listOf(activity.window) + covers.values.mapNotNull { it.window }) dressWindow(window)
        for (cover in covers.values) cover.window?.decorView?.let(::restyleChrome)
        restyleChrome(root)
    }

    private fun dressWindow(window: Window) {
        window.decorView.layoutDirection = direction
        window.decorView.setBackgroundColor(palette.background)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val light = android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            window.insetsController?.setSystemBarsAppearance(if (dark) 0 else light, light)
        }
    }

    private fun restyleChrome(view: View) {
        when (view) {
            is StackView -> view.restyle()
            is TabsView -> view.restyle()
            is RowsView -> view.drawLines()
        }
        if (view is ViewGroup) for (index in 0 until view.childCount) restyleChrome(view.getChildAt(index))
    }

    private fun applyDescription(view: View, info: AccessibilityNodeInfo) {
        if (view !is EditText) {
            if (view.isClickable) info.className = "android.widget.Button"
            return
        }
        val label = note(view).label ?: return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            info.hintText = listOfNotNull(label, view.hint?.takeIf { it.isNotEmpty() }).joinToString(", ")
        }
    }

    /** Tells screen readers what a view is and what it is called. */
    private fun describe(view: View) {
        view.accessibilityDelegate = object : View.AccessibilityDelegate() {
            override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfo) {
                super.onInitializeAccessibilityNodeInfo(host, info)
                applyDescription(host, info)
            }
        }
    }

    /** Whether a view wants all the height its parent has left. */
    internal fun fills(view: View): Boolean = when (view) {
        is ScrollView, is ListView, is StackView, is TabsView -> true
        is BoxView -> view.fills
        else -> false
    }

    internal fun screenRemoved(id: Long) {
        if (id != 0L) nativeEvent(id, "removed", 0.0)
    }
}

private fun EditText.showLine(note: Note) {
    val states = arrayOf(intArrayOf(android.R.attr.state_focused), intArrayOf())
    backgroundTintList = android.content.res.ColorStateList(states, intArrayOf(note.focus, note.line))
    showMarks(note.focus)
}

/** The cursor, the marked text and its handles. */
private fun TextView.showMarks(accent: Int) {
    highlightColor = accent and 0x00FFFFFF or 0x55000000
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        for (mark in listOf(textCursorDrawable, textSelectHandle, textSelectHandleLeft, textSelectHandleRight)) {
            mark?.mutate()?.setTint(accent)
        }
    }
}

/** What Uxide remembers about a view. */
internal class Note {
    /** The colors of the line under a field, without and with the focus. */
    var line = 0
    var focus = 0
    /** What hears of a tap on a part of a text, or 0. */
    var link = 0L
    var label: String? = null
    var background: Int? = null
    /** The gradient of the background, if it is one. */
    var shades: Shades? = null
    /** The radii of the corners, twice each, clockwise from the start of the top. */
    val corners = FloatArray(8)

    fun setCorners(above: Int, below: Int) {
        corners.fill(above.toFloat(), 0, 4)
        corners.fill(below.toFloat(), 4, 8)
    }

    var opacity = 1f
    /** Below 1 while it cannot be used. */
    var dim = 1f
    val shown get() = opacity * dim
    var offsetX = 0f
    var offsetY = 0f
    var scale = 1f
    var turn = 0f
    var animate = 0L
    var flip = 0f
    var spin = 0L
    var pulse = 0L
    var repeats = false
    /** How long the children of a box glide to a new place. */
    var glide = 0L
    /** How the view goes, if not at once. */
    var disappear: String? = null
    var backgroundChange: android.animation.Animator? = null
    /** The widths of the lines at the start, the top, the end and the bottom. */
    var borders = listOf(0, 0, 0, 0)
    var borderColor: Int? = null
    var grow = 0f
    var width: Int? = null
    var height: Int? = null
    var minWidth: Int? = null
    var maxWidth: Int? = null
    /** An element of the app: it takes the height there is if it has none of its own. */
    var mayFill = false
    var family: String? = null
    var weight = 400
    var count = 0
    var rowId = 0L
    var valueId = 0L
    var eventId = 0L
    var removedId = 0L
    /** What the bar over this screen of a stack shows. */
    var title = ""
    var actions = JSONArray()
    var screen: StackView.Screen? = null
}

internal class Palette(
    val background: Int = Color.WHITE,
    val text: Int = Color.BLACK,
    val secondary: Int = Color.GRAY,
    val accent: Int = Color.BLUE,
    val separator: Int = Color.LTGRAY,
)

/** The colors of a gradient, from the text that Rust sends. */
internal class Shades(text: String) {
    /** From where to where, in parts of the area; null from the middle to the sides. */
    private val ends: List<Float>?
    private val places: FloatArray
    private val colors: IntArray

    init {
        val parts = text.split("|")
        ends = parts[0].takeIf { it.isNotEmpty() }?.split(",")?.map { it.toFloat() }
        val stops = parts.drop(1).map { it.split(":") }
        places = FloatArray(stops.size) { stops[it][0].toFloat() }
        colors = IntArray(stops.size) { stops[it][1].toDouble().toInt() }
    }

    fun over(area: RectF): Shader {
        val shader = if (ends != null) LinearGradient(ends[0], ends[1], ends[2], ends[3], colors, places, Shader.TileMode.CLAMP)
        else RadialGradient(0.5f, 0.5f, 0.5f, colors, places, Shader.TileMode.CLAMP)
        shader.setLocalMatrix(Matrix().apply {
            setScale(maxOf(area.width(), 0.01f), maxOf(area.height(), 0.01f))
            postTranslate(area.left, area.top)
        })
        return shader
    }
}

/** A background, perhaps with a gradient. Android's own gradients have only eight directions, and evenly spread colors before API 29. */
private class Backdrop(private val shades: Shades?, private val corners: FloatArray, private val inset: Float) : GradientDrawable() {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val area = Path()
    private val inside = Path()

    override fun onBoundsChange(bounds: Rect) {
        super.onBoundsChange(bounds)
        val all = RectF(bounds)
        area.reset()
        area.addRoundRect(all, corners, Path.Direction.CW)
        // To the middle of the border, where Android ends a color too.
        inside.reset()
        inside.addRoundRect(RectF(all).apply { inset(this@Backdrop.inset, this@Backdrop.inset) }, corners, Path.Direction.CW)
        paint.shader = shades?.over(all)
    }

    override fun draw(canvas: Canvas) {
        if (shades != null) canvas.drawPath(inside, paint)
        super.draw(canvas)
    }

    override fun getOutline(outline: Outline) {
        super.getOutline(outline)
        // Android leaves the shadow out when one can see through the border, and a gradient is no color to it.
        outline.alpha = if (shades != null) 1f else Color.alpha(color?.defaultColor ?: Color.TRANSPARENT) / 255f
        // The one of Android goes through the middle of the border, so clipping to it would cut that in half.
        val shadow = outline.alpha
        when {
            corners.all { it == corners[0] } -> outline.setRoundRect(bounds, corners[0])
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.R -> outline.setPath(area)
            else -> @Suppress("DEPRECATION") outline.setConvexPath(area)
        }
        outline.alpha = shadow
    }
}

/** A background with lines on single sides, which a GradientDrawable cannot draw. */
private class SingleLines(shape: GradientDrawable, private val widths: List<Int>, color: Int, private val view: View) :
    LayerDrawable(arrayOf(shape)) {
    private val paint = Paint().apply { this.color = color }

    override fun draw(canvas: Canvas) {
        super.draw(canvas)
        val (start, top, end, bottom) = widths.map { it.toFloat() }
        val (left, right) = if (view.layoutDirection == View.LAYOUT_DIRECTION_RTL) end to start else start to end
        val (width, height) = bounds.width().toFloat() to bounds.height().toFloat()
        if (top > 0) canvas.drawRect(0f, 0f, width, top, paint)
        if (bottom > 0) canvas.drawRect(0f, height - bottom, width, height, paint)
        if (left > 0) canvas.drawRect(0f, 0f, left, height, paint)
        if (right > 0) canvas.drawRect(width - right, 0f, width, height, paint)
    }
}

/** The number pad with both decimal separators: Android's own takes only the dot and drops a comma. */
private class DecimalKeys : NumberKeyListener() {
    override fun getInputType() = TYPE
    override fun getAcceptedChars() = "0123456789,.".toCharArray()

    companion object {
        const val TYPE = InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL
    }
}

/** An outline drawn from path data: `M x y L x y C x1 y1 x2 y2 x y Z`. */
internal class IconView(context: Context) : View(context) {
    private val outline = Path()
    private var stroke = 2f
    private var size = Bridge.px(24.0)
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    var color: Int = Color.BLACK
        set(value) { field = value; invalidate() }

    fun setSize(pixels: Int) {
        size = pixels
        requestLayout()
    }

    fun setOutline(data: String, strokeWidth: Double) {
        stroke = strokeWidth.toFloat()
        outline.reset()
        outline.read(data)
        invalidate()
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) = setMeasuredDimension(size, size)

    override fun onDraw(canvas: Canvas) {
        val scale = size / 24f
        canvas.save()
        canvas.scale(scale, scale)
        paint.color = color
        paint.strokeWidth = stroke
        canvas.drawPath(outline, paint)
        canvas.restore()
    }
}

/** Adds an outline written as `M x y L x y C x1 y1 x2 y2 x y Z`. */
private fun Path.read(data: String) {
    val parts = data.split(" ").filter { it.isNotEmpty() }
    var index = 0
    fun next(): Float = parts[index++].toFloat()
    while (index < parts.size) {
        when (parts[index++]) {
            "M" -> moveTo(next(), next())
            "L" -> lineTo(next(), next())
            "C" -> cubicTo(next(), next(), next(), next(), next(), next())
            "Z" -> close()
        }
    }
}

/** The shapes of Uxide's `Canvas`, in points. */
internal class CanvasView(context: Context) : View(context) {
    private val density = resources.displayMetrics.density
    private var steps: List<(Canvas) -> Unit> = emptyList()
    private var width = 0
    private var height = 0

    /** What Rust listens to; 0 is nothing. */
    var sizeId = 0L
        set(value) { field = value; tellSize() }
    var holdId = 0L

    fun show(shapes: JSONArray) {
        steps = (0 until shapes.length()).flatMap { steps(shapes.getJSONObject(it)) }
        invalidate()
    }

    /** What to do on the canvas for one shape, with everything prepared. */
    private fun steps(shape: JSONObject): List<(Canvas) -> Unit> {
        fun paint(color: String) = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.color = shape.getInt(color)
        }
        if (shape.has("text")) {
            val text = shape.getString("text")
            val label = Bridge.letters(shape, resources.displayMetrics).apply {
                color = shape.getInt("fill")
                textAlign = listOf(Paint.Align.LEFT, Paint.Align.CENTER, Paint.Align.RIGHT)[shape.getInt("align")]
            }
            val (x, y) = shape.getDouble("x").toFloat() to shape.getDouble("y").toFloat()
            return listOf { canvas -> canvas.drawText(text, x, y, label) }
        }
        val path = Path().apply { read(shape.getString("path")) }
        val paints = ArrayList<Paint>()
        if (!shape.isNull("fill")) paints += paint("fill")
        if (!shape.isNull("shades")) {
            val area = RectF().also { path.computeBounds(it, true) }
            paints += Paint(Paint.ANTI_ALIAS_FLAG).apply { shader = Shades(shape.getString("shades")).over(area) }
        }
        if (!shape.isNull("stroke")) paints += paint("stroke").apply {
            style = Paint.Style.STROKE
            strokeWidth = shape.getDouble("width").toFloat()
            strokeJoin = Paint.Join.ROUND
            val dash = shape.getDouble("dash").toFloat()
            // Round ends would fill the gaps between short dashes.
            if (dash > 0) pathEffect = DashPathEffect(floatArrayOf(dash, dash), 0f) else strokeCap = Paint.Cap.ROUND
        }
        return paints.map { paint -> { canvas: Canvas -> canvas.drawPath(path, paint) } }
    }

    override fun onDraw(canvas: Canvas) {
        canvas.save()
        canvas.scale(density, density)
        for (step in steps) step(canvas)
        canvas.restore()
    }

    override fun onSizeChanged(newWidth: Int, newHeight: Int, oldWidth: Int, oldHeight: Int) {
        width = newWidth
        height = newHeight
        tellSize()
    }

    /** Not at once: the app must not change views while they are laid out. */
    private fun tellSize() {
        if (sizeId != 0L && width > 0) post { Bridge.nativeEvent(sizeId, "${width / density},${height / density}", 0.0) }
    }

    // --- A resting finger ---

    private var isHeld = false
    private var finger = ""
    private val hold = Runnable {
        isHeld = true
        // From now on the finger moves over the canvas instead of scrolling.
        parent?.requestDisallowInterceptTouchEvent(true)
        Bridge.nativeEvent(holdId, finger, 0.0)
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (holdId == 0L) return super.onTouchEvent(event)
        finger = "${event.x / density},${event.y / density}"
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> postDelayed(hold, HOLD_TIME)
            MotionEvent.ACTION_MOVE -> if (isHeld) Bridge.nativeEvent(holdId, finger, 0.0)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                removeCallbacks(hold)
                if (isHeld) Bridge.nativeEvent(holdId, null, 0.0)
                isHeld = false
            }
        }
        return true
    }

    override fun onDetachedFromWindow() {
        super.onDetachedFromWindow()
        removeCallbacks(hold)
    }

    private companion object {
        /** In milliseconds. Shorter, and a slow start of scrolling would count. */
        const val HOLD_TIME = 150L
    }
}

/** A stack of screens with a title bar and a back button: Uxide's `Stack`. */
internal class StackView(context: Context, private val header: Boolean) : FrameLayout(context) {
    internal class Screen(val view: View, private val title: TextView?, private val back: TextView?, private val first: LinearLayout?, private val buttons: LinearLayout?, val id: Long) {
        fun show(note: Note) {
            title?.text = note.title
            if (first == null || buttons == null || title == null) return
            first.removeAllViews()
            back?.let(first::addView)
            buttons.removeAllViews()
            for (index in 0 until note.actions.length()) {
                val action = note.actions.getJSONObject(index)
                (if (action.getBoolean("leading")) first else buttons).addView(button(action))
            }
            restyle()
            // A long title keeps clear of what is beside it, and stays in the middle.
            buttons.measure(MeasureSpec.UNSPECIFIED, MeasureSpec.UNSPECIFIED)
            first.measure(MeasureSpec.UNSPECIFIED, MeasureSpec.UNSPECIFIED)
            val beside = maxOf(buttons.measuredWidth, first.measuredWidth, Bridge.px(12.0))
            title.setPadding(beside, 0, beside, 0)
        }

        private fun button(action: JSONObject): View {
            val context = buttons!!.context
            val label = action.getString("label")
            val shown = if (action.isNull("icon")) {
                TextView(context).apply {
                    text = label
                    gravity = Gravity.CENTER
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
                }
            } else {
                IconView(context).apply { setOutline(action.getString("icon"), 2.0) }
            }
            return FrameLayout(context).apply {
                if (!action.isNull("color")) shown.tag = action.getDouble("color").toInt()
                addView(shown, LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER))
                setPadding(Bridge.px(12.0), 0, Bridge.px(12.0), 0)
                minimumWidth = Bridge.px(48.0)
                minimumHeight = Bridge.px(48.0)
                contentDescription = label
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) tooltipText = label
                Bridge.listen(this, "click", action.getLong("id"))
            }
        }

        fun restyle() {
            val palette = Bridge.palette
            view.setBackgroundColor(palette.background)
            title?.setTextColor(palette.text)
            back?.setTextColor(palette.accent)
            for (side in listOfNotNull(first, buttons)) for (index in 0 until side.childCount) {
                val shown = (side.getChildAt(index) as? ViewGroup)?.getChildAt(0)
                val color = shown?.tag as? Int ?: palette.accent
                when (shown) {
                    is TextView -> shown.setTextColor(color)
                    is IconView -> shown.color = color
                }
            }
        }
    }

    private val screens = ArrayList<Screen>()
    val rootContent = BoxView(context, Kind.COLUMN)

    init {
        addScreen(rootContent, this, 0L, null)
    }

    /** `own` is the view under which Rust knows the screen. */
    private fun addScreen(content: View, own: View, id: Long, backWord: String?) {
        val column = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
        var bar: TextView? = null
        var back: TextView? = null
        var first: LinearLayout? = null
        var buttons: LinearLayout? = null
        if (header) {
            val row = FrameLayout(context)
            bar = TextView(context).apply {
                gravity = Gravity.CENTER
                setSingleLine()
                ellipsize = android.text.TextUtils.TruncateAt.END
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
                typeface = Typeface.DEFAULT_BOLD
            }
            row.addView(bar, LayoutParams(MATCH_PARENT, Bridge.px(48.0)))
            if (backWord != null) {
                back = TextView(context).apply {
                    text = "‹ $backWord"
                    gravity = Gravity.CENTER_VERTICAL
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
                    setPadding(Bridge.px(12.0), 0, Bridge.px(12.0), 0)
                    setOnClickListener { pop() }
                    layoutParams = LinearLayout.LayoutParams(WRAP_CONTENT, Bridge.px(48.0))
                }
            }
            first = LinearLayout(context)
            row.addView(first, LayoutParams(WRAP_CONTENT, Bridge.px(48.0), Gravity.START))
            buttons = LinearLayout(context)
            row.addView(buttons, LayoutParams(WRAP_CONTENT, Bridge.px(48.0), Gravity.END))
            column.addView(row, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
        val body = FrameLayout(context)
        body.addView(Bridge.column(content), LayoutParams(MATCH_PARENT, MATCH_PARENT))
        column.addView(body, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        // Android would give the one below every touch that this one does not want.
        top()?.visibility = View.INVISIBLE
        addView(column, LayoutParams(MATCH_PARENT, MATCH_PARENT))
        val screen = Screen(column, bar, back, first, buttons, id)
        screens.add(screen)
        screen.restyle()
        Bridge.note(own).let { it.screen = screen; screen.show(it) }
    }

    /** [back] is the word on the way back. */
    fun push(content: View, id: Long, back: String) = addScreen(content, content, id, back)

    fun replace(content: View, id: Long) {
        val old = ArrayList(screens)
        screens.clear()
        removeAllViews()
        addScreen(content, content, id, null)
        old.forEach { Bridge.screenRemoved(it.id) }
    }

    fun top(): View? = screens.lastOrNull()?.view

    /** Leaves the top screen. Returns false on the first screen. */
    fun pop(): Boolean {
        if (screens.size <= 1) return false
        val top = screens.removeAt(screens.size - 1)
        val typing = top.view.findFocus()
        // Android would hand the focus to the first field of the screen below.
        val before = descendantFocusability
        descendantFocusability = FOCUS_BLOCK_DESCENDANTS
        if (typing is EditText) {
            val keyboard = context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
            keyboard.hideSoftInputFromWindow(typing.windowToken, 0)
        }
        removeView(top.view)
        top()?.visibility = View.VISIBLE
        descendantFocusability = before
        Bridge.screenRemoved(top.id)
        return true
    }

    /** Reports every pushed screen as removed; the stack itself is about to go. */
    fun release() {
        val old = ArrayList(screens)
        screens.clear()
        old.forEach { Bridge.screenRemoved(it.id) }
    }

    fun restyle() = screens.forEach { it.restyle() }
}

/** One tab's page and what its button shows: Uxide's `Tab`. */
internal class TabPage(context: Context, val title: String) : FrameLayout(context) {
    val content = BoxView(context, Kind.COLUMN)
    var stack: StackView? = null
    val icon = IconView(context)
    val badge = TextView(context)
    val label = TextView(context)
    val button = LinearLayout(context)

    init {
        addView(content, LayoutParams(MATCH_PARENT, MATCH_PARENT))
        button.orientation = LinearLayout.VERTICAL
        button.gravity = Gravity.CENTER
        button.setPadding(0, Bridge.px(8.0), 0, Bridge.px(8.0))
        // A badge with two digits is wider than the icon's box.
        button.clipChildren = false
        val top = FrameLayout(context)
        top.addView(icon, LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER))
        badge.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
        badge.setTextColor(Color.WHITE)
        badge.gravity = Gravity.CENTER
        badge.minWidth = Bridge.px(16.0)
        badge.setPadding(Bridge.px(4.0), 0, Bridge.px(4.0), 0)
        badge.background = GradientDrawable().apply { setColor(Color.rgb(255, 59, 48)); cornerRadius = Bridge.px(8.0).toFloat() }
        badge.visibility = GONE
        top.addView(badge, LayoutParams(WRAP_CONTENT, Bridge.px(16.0), Gravity.TOP or Gravity.CENTER_HORIZONTAL).apply { leftMargin = Bridge.px(22.0) })
        button.addView(top, LinearLayout.LayoutParams(Bridge.px(56.0), Bridge.px(26.0)))
        label.text = title
        label.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
        button.addView(label, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
    }

    /** Beside the icon in a sidebar, under it in a bar. */
    fun setWide(wide: Boolean) {
        button.orientation = if (wide) LinearLayout.HORIZONTAL else LinearLayout.VERTICAL
        button.gravity = if (wide) Gravity.CENTER_VERTICAL else Gravity.CENTER
        label.setTextSize(TypedValue.COMPLEX_UNIT_SP, if (wide) 15f else 12f)
        // Room for the badge between the icon and the label.
        (label.layoutParams as LinearLayout.LayoutParams).marginStart = if (wide) Bridge.px(8.0) else 0
    }

    fun setIcon(outline: String) = icon.setOutline(outline, 2.0)

    fun setBadge(text: String) {
        badge.text = text
        badge.visibility = if (text.isEmpty()) GONE else VISIBLE
    }
}

/** Pages with a bar of buttons, under them or, where there is room, beside them: Uxide's `Tabs`. */
internal class TabsView(context: Context) : LinearLayout(context) {
    private val pages = FrameLayout(context)
    private val line = View(context)
    private val bar = LinearLayout(context)
    private val tabs = ArrayList<TabPage>()
    private var selected = 0
    private var wide = false
    var onSelect: ((Int) -> Unit)? = null

    init {
        arrange()
    }

    /** Puts the bar under the pages, or on their left. */
    private fun arrange() {
        removeAllViews()
        if (wide) {
            orientation = HORIZONTAL
            bar.orientation = VERTICAL
            val space = Bridge.px(12.0)
            bar.setPadding(space, space, space, space)
            addView(bar, LayoutParams(Bridge.px(220.0), MATCH_PARENT))
            addView(line, LayoutParams(1, MATCH_PARENT))
            addView(pages, LayoutParams(0, MATCH_PARENT, 1f))
        } else {
            orientation = VERTICAL
            bar.orientation = HORIZONTAL
            bar.setPadding(0, 0, 0, 0)
            addView(pages, LayoutParams(MATCH_PARENT, 0, 1f))
            addView(line, LayoutParams(MATCH_PARENT, 1))
            addView(bar, LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
        tabs.forEach { place(it) }
    }

    private fun place(tab: TabPage) {
        tab.setWide(wide)
        tab.button.layoutParams = if (wide) LayoutParams(MATCH_PARENT, WRAP_CONTENT) else LayoutParams(0, WRAP_CONTENT, 1f)
    }

    fun setWide(wide: Boolean) {
        if (this.wide == wide) return
        this.wide = wide
        arrange()
    }

    fun addTab(tab: TabPage) {
        val position = tabs.size
        tabs.add(tab)
        pages.addView(tab, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        bar.addView(tab.button)
        place(tab)
        tab.button.setOnClickListener { onSelect?.invoke(position) ?: select(position) }
        select(selected)
    }

    fun selectedTab(): View? = tabs.getOrNull(selected)

    fun select(position: Int) {
        selected = position.coerceIn(0, maxOf(0, tabs.size - 1))
        tabs.forEachIndexed { index, tab -> tab.visibility = if (index == selected) VISIBLE else GONE }
        restyle()
    }

    fun restyle() {
        val palette = Bridge.palette
        setBackgroundColor(palette.background)
        line.setBackgroundColor(palette.separator)
        tabs.forEachIndexed { index, tab ->
            val color = if (index == selected) palette.accent else palette.secondary
            tab.label.setTextColor(color)
            tab.icon.color = color
        }
    }
}
