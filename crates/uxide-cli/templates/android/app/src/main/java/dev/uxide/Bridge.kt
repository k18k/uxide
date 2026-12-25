package dev.uxide

import android.app.Activity
import android.app.AlertDialog
import android.app.Dialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Path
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
import android.text.TextUtils
import android.text.TextWatcher
import android.text.method.NumberKeyListener
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.Window
import android.view.WindowInsets
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.Space
import android.widget.Switch
import android.widget.TextView
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.util.Locale
import java.util.WeakHashMap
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
    private var loaded = false
    private lateinit var root: FrameLayout
    private val main = Handler(Looper.getMainLooper())
    private val notes = WeakHashMap<View, Note>()
    private val sheets = ArrayList<Dialog>()
    private var activeStack: StackView? = null
    internal var palette = Palette()

    // --- Calls into Rust ------------------------------------------------

    @JvmStatic external fun nativeStart()
    @JvmStatic external fun nativeEvent(id: Long, text: String?, number: Double)
    @JvmStatic external fun nativeHttp(id: Long, status: Int, body: ByteArray?, error: String?)
    @JvmStatic external fun nativeRow(list: Long, row: Long, position: Int): View?
    @JvmStatic external fun nativeDark(dark: Boolean)
    @JvmStatic external fun nativeSize(width: Double, height: Double)
    @JvmStatic external fun nativeTextScale(scale: Double)
    @JvmStatic external fun nativeLink(link: String)
    @JvmStatic external fun nativeActive(active: Boolean)

    // --- Called by the activity ----------------------------------------

    @JvmStatic
    fun start(activity: Activity) {
        this.activity = activity
        if (!loaded) {
            System.loadLibrary("uxideapp")
            loaded = true
        }
        sheets.clear()
        activeStack = null
        root = FrameLayout(activity)
        activity.setContentView(root)
        // Keep content clear of the status bar, the navigation bar and the keyboard.
        root.setOnApplyWindowInsetsListener { view, insets ->
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
                view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            } else {
                @Suppress("DEPRECATION")
                view.setPadding(
                    insets.systemWindowInsetLeft, insets.systemWindowInsetTop,
                    insets.systemWindowInsetRight, insets.systemWindowInsetBottom,
                )
            }
            insets
        }
        nativeDark(isDark(activity))
        reportSize(activity)
        nativeStart()
    }

    /** Opens a link that started the app or arrived while it runs. */
    @JvmStatic
    fun link(link: String?) {
        if (!link.isNullOrEmpty()) nativeLink(link)
    }

    @JvmStatic
    fun active(active: Boolean) = nativeActive(active)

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

    /** Handles the system back button. Returns false when there is nothing to go back from. */
    @JvmStatic
    fun back(): Boolean {
        if (sheets.isNotEmpty()) {
            sheets.last().dismiss()
            return true
        }
        return activeStack?.pop() ?: false
    }

    private fun isDark(context: Context): Boolean =
        (context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES

    private fun context(): Context = activity!!

    internal fun px(points: Double): Int = (points * context().resources.displayMetrics.density).roundToInt()

    /** A size of text in pixels, with the size set in the system, up to `max` times. */
    private fun textPixels(points: Double, max: Double?): Float {
        val metrics = context().resources.displayMetrics
        val wanted = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, points.toFloat(), metrics)
        return if (max == null) wanted else minOf(wanted, (points * max).toFloat() * metrics.density)
    }

    internal fun note(view: View): Note = notes.getOrPut(view) { Note() }

    // --- Creating views -------------------------------------------------

    @JvmStatic
    fun create(kind: String, text: String?, number: Double): View {
        val context = context()
        return when (kind) {
            "column" -> BoxView(context, false)
            "region" -> BoxView(context, false).apply { region = true }
            "row" -> BoxView(context, true)
            "layers" -> LayersView(context)
            "scroll" -> Scroller(context).apply {
                isFillViewport = false
                addView(BoxView(context, false), ViewGroup.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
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
                } else {
                    minLines = 3
                    gravity = Gravity.TOP or Gravity.START
                    inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or
                        InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                }
            }
            "switch" -> Switch(context)
            "spinner" -> ProgressBar(context).apply { isIndeterminate = true }
            "image" -> ImageView(context).apply {
                scaleType = ImageView.ScaleType.CENTER_CROP
                clipToOutline = true
            }
            "icon" -> IconView(context)
            "canvas" -> CanvasView(context)
            "list" -> RowsView(context).apply { divider = ColorDrawable(palette.separator); dividerHeight = 1 }
            "tabs" -> TabsView(context)
            "tab" -> TabPage(context, text ?: "")
            "stack" -> StackView(context, text ?: "", number != 0.0)
            "native" -> instantiate(text ?: "")
            else -> TextView(context).apply { this.text = "Uxide: unknown element `$kind`" }
        }
    }

    /** Creates a custom element: a View subclass of the app with a `(Context)` constructor. */
    private fun instantiate(className: String): View = try {
        Class.forName(className).getConstructor(Context::class.java).newInstance(context()) as View
    } catch (error: Throwable) {
        TextView(context()).apply { text = "Uxide: could not create `$className`: ${error.message}" }
    }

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
            is LayersView -> parent.addLayer(child)
            else -> (holder(parent) as BoxView).addChild(child)
        }
    }

    @JvmStatic
    fun clear(parent: View) {
        val holder = holder(parent) as BoxView
        for (index in 0 until holder.childCount) release(holder.getChildAt(index))
        holder.removeAllViews()
    }

    /** Tells Rust that the screens pushed on the stacks inside a removed view are gone. */
    private fun release(view: View) {
        if (view is StackView) {
            if (activeStack === view) activeStack = null
            view.release()
        }
        if (view is ViewGroup) for (index in 0 until view.childCount) release(view.getChildAt(index))
    }

    /** The stack that `push` goes to when this view is the app's root. */
    private fun stackIn(view: View): StackView? = when (view) {
        is StackView -> view
        is TabsView -> view.selectedStack()
        is ViewGroup -> (0 until view.childCount).firstNotNullOfOrNull { stackIn(view.getChildAt(it)) }
        else -> null
    }

    // --- Properties -----------------------------------------------------

    @JvmStatic
    fun set(view: View, property: String, text: String?, number: Double) {
        val note = note(view)
        when (property) {
            // Text
            "text" -> (view as TextView).let { if (it.text.toString() != text) it.text = text ?: "" }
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
            "inputType" -> (view as EditText).let {
                if (number.toInt() == DecimalKeys.TYPE) it.keyListener = DecimalKeys() else it.inputType = number.toInt()
            }
            "autofill" -> if (text != null) view.setAutofillHints(text)
            "enabled" -> {
                view.isEnabled = number != 0.0
                view.alpha = note.opacity * if (number != 0.0) 1f else 0.4f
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
            "background" -> setBackground(view, note, number.toInt())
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
            "width" -> note.width = px(number)
            "height" -> note.height = px(number)
            "opacity" -> { note.opacity = number.toFloat(); move(view, note) }
            "offsetX" -> { note.offsetX = px(number).toFloat(); move(view, note) }
            "offsetY" -> { note.offsetY = px(number).toFloat(); move(view, note) }
            "scale" -> { note.scale = number.toFloat(); move(view, note) }
            "rotate" -> { note.turn = number.toFloat(); move(view, note) }
            "animate" -> note.animate = number.toLong()
            "appear" -> appear(view, note, text ?: "")

            // Images and icons
            "headers" -> note.headers = text
            "src" -> loadImage(view as ImageView, text ?: "", note.headers)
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
            "selectable" -> (view as ListView).let { if (number == 0.0) it.selector = ColorDrawable(Color.TRANSPARENT) }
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

    /** The typeface for a family (the system's when null or unknown) at a weight. */
    internal fun typeface(family: String?, weight: Int): Typeface {
        val files = family?.let { fonts[it] }
        if (files != null && files.isNotEmpty()) {
            // The file with the closest weight.
            return files.minByOrNull { kotlin.math.abs(it.key - weight) }!!.value
        }
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) Typeface.create(Typeface.DEFAULT, weight, false)
        else if (weight >= 600) Typeface.DEFAULT_BOLD else Typeface.DEFAULT
    }

    /** Rebuilds a view's background from its color, corners and border. */
    /** Brings a view to where its opacity, offset, scale and rotation say, at once or bit by bit. */
    private fun move(view: View, note: Note) {
        if (note.animate > 0 && view.isAttachedToWindow) {
            view.animate().alpha(note.opacity).translationX(note.offsetX).translationY(note.offsetY)
                .scaleX(note.scale).scaleY(note.scale).rotation(note.turn).setDuration(note.animate)
            return
        }
        view.alpha = note.opacity
        view.translationX = note.offsetX
        view.translationY = note.offsetY
        view.scaleX = note.scale
        view.scaleY = note.scale
        view.rotation = note.turn
    }

    private fun appear(view: View, note: Note, motion: String) {
        view.alpha = 0f
        if (motion == "rise") view.translationY = note.offsetY + px(16.0)
        if (motion == "grow") { view.scaleX = note.scale * 0.9f; view.scaleY = note.scale * 0.9f }
        view.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(attached: View) {
                view.removeOnAttachStateChangeListener(this)
                view.animate().alpha(note.opacity).translationY(note.offsetY).scaleX(note.scale).scaleY(note.scale)
                    .setDuration(if (note.animate > 0) note.animate else 250)
            }

            override fun onViewDetachedFromWindow(detached: View) {}
        })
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
        val shape = GradientDrawable()
        shape.setColor(note.background ?: Color.TRANSPARENT)
        shape.cornerRadii = note.corners
        val lineColor = note.borderColor ?: palette.separator
        val isFrame = note.borders.distinct().size == 1
        if (isFrame && note.borders[0] > 0) shape.setStroke(note.borders[0], lineColor)
        view.background = if (isFrame) shape else SingleLines(shape, note.borders, lineColor, view)
        view.clipToOutline = note.corners.any { it > 0 }
    }

    private fun loadImage(view: ImageView, source: String, headers: String?) {
        val note = note(view)
        if (!source.contains("://")) {
            // A name: a drawable bundled with the app.
            val id = view.resources.getIdentifier(source, "drawable", view.context.packageName)
            if (id != 0) view.setImageResource(id)
            return
        }
        Thread {
            try {
                // Files the user picked have an address too: file://...
                val connection = URL(source).openConnection()
                headers?.lineSequence()?.forEach { line ->
                    val split = line.indexOf(": ")
                    if (split > 0) connection.setRequestProperty(line.substring(0, split), line.substring(split + 2))
                }
                val bitmap = connection.getInputStream().use { BitmapFactory.decodeStream(it) }
                main.post {
                    view.setImageBitmap(bitmap)
                    nativeEvent(if (bitmap != null) note.loadId else note.errorId, null, 0.0)
                }
            } catch (_: Throwable) {
                main.post { nativeEvent(note.errorId, null, 0.0) }
            }
        }.start()
    }

    // --- Events ---------------------------------------------------------

    @JvmStatic
    fun listen(view: View, event: String, id: Long) {
        when (event) {
            "click" -> {
                view.isClickable = true
                describe(view)
                view.setOnClickListener { nativeEvent(id, null, 0.0) }
                // Dim while a finger is on it.
                view.setOnTouchListener { touched, motion ->
                    if (touched.isEnabled) when (motion.actionMasked) {
                        MotionEvent.ACTION_DOWN -> touched.alpha = 0.55f * note(touched).opacity
                        MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> touched.alpha = note(touched).opacity
                    }
                    false
                }
            }
            "text" -> (view as EditText).addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
                override fun afterTextChanged(s: Editable?) = nativeEvent(id, s?.toString() ?: "", 0.0)
            })
            "submit" -> (view as EditText).setOnEditorActionListener { field, action, _ ->
                if (action == EditorInfo.IME_ACTION_DONE) {
                    hideKeyboard(field)
                    nativeEvent(id, null, 0.0)
                    true
                } else false
            }
            "change" -> (view as Switch).setOnCheckedChangeListener { _, checked ->
                nativeEvent(id, null, if (checked) 1.0 else 0.0)
            }
            "rows" -> (view as RowsView).adapter = RowAdapter(view, id)
            "swipe" -> (view as RowsView).swipeId = id
            "longPress" -> {
                view.setOnLongClickListener { nativeEvent(id, null, 0.0); true }
                describe(view)
            }
            "drag" -> when (view) {
                is BoxView -> view.drag = Dragging(view, id)
                is LayersView -> view.drag = Dragging(view, id)
            }
            "refresh" -> when (view) {
                is Scroller -> view.refresh = PullToRefresh(view, id)
                is RowsView -> view.refresh = PullToRefresh(view, id)
            }
            "select" -> (view as ListView).setOnItemClickListener { _, _, position, _ ->
                nativeEvent(id, null, position.toDouble())
            }
            "value" -> note(view).valueId = id
            "size" -> (view as CanvasView).sizeId = id
            "hold" -> (view as CanvasView).holdId = id
            "imageLoad" -> note(view).loadId = id
            "imageError" -> note(view).errorId = id
            "tab" -> (view as TabsView).onSelect = { position -> nativeEvent(id, null, position.toDouble()) }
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
            return nativeRow(listId, rowId, position)?.also { list.describe(it) } ?: convertView!!
        }
    }

    // --- Actions ----------------------------------------------------------

    @JvmStatic
    fun act(name: String, view: View?, text: String?, number: Double) {
        val activity = activity ?: return
        when (name) {
            "root" -> {
                release(root)
                root.removeAllViews()
                activeStack = stackIn(view!!)
                root.addView(view, FrameLayout.LayoutParams(MATCH_PARENT, if (fills(view)) MATCH_PARENT else WRAP_CONTENT))
            }
            "push" -> activeStack?.push(view!!, text ?: "", number.toLong())
            "replace" -> activeStack?.replace(view!!, text ?: "", number.toLong())
            "pop" -> activeStack?.pop()
            "popToRoot" -> while (activeStack?.pop() == true) Unit
            "sheet" -> showSheet(activity, view!!, number.toLong())
            "dismiss" -> sheets.lastOrNull()?.dismiss()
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
                val dialog = builder.show()
                // The theme writes them in capitals, which is wrong in some languages.
                for (which in listOf(AlertDialog.BUTTON_NEGATIVE, AlertDialog.BUTTON_POSITIVE)) dialog.getButton(which)?.isAllCaps = false
                dialog.getButton(AlertDialog.BUTTON_NEGATIVE)?.setTextColor(palette.accent)
                dialog.getButton(AlertDialog.BUTTON_POSITIVE)
                    ?.setTextColor(if (details.getBoolean("destructive")) Color.rgb(0xFF, 0x3B, 0x30) else palette.accent)
            }
            "timeout" -> main.postDelayed({ nativeEvent(number.toLong(), null, 0.0) }, (text ?: "0").toLong())
            "store" -> {
                val (key, value) = (text ?: "\n").split("\n", limit = 2).let { it[0] to it.getOrElse(1) { "" } }
                val editor = activity.getSharedPreferences("uxide", Context.MODE_PRIVATE).edit()
                if (number != 0.0) editor.putString(key, value) else editor.remove(key)
                editor.apply()
            }
            "open" -> try {
                activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(text)))
            } catch (_: Throwable) {
            }
            "clipboard" -> (activity.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager)
                .setPrimaryClip(ClipData.newPlainText("", text))
            "module" -> Modules.call(activity, text ?: "", number.toLong())
            "cancelModule" -> Modules.cancel(number.toLong())
            "haptic" -> root.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
            "share" -> activity.startActivity(
                Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null),
            )
            "focus" -> view?.postDelayed({
                view.requestFocus()
                (activity.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager).showSoftInput(view, 0)
            }, 250)
            "relayout" -> (view as? BoxView)?.refit()
            "refreshed" -> when (view) {
                is Scroller -> view.refresh?.stop()
                is RowsView -> view.refresh?.stop()
            }
            "position" -> (view as BoxView).nextPosition = number.toInt()
            "remove" -> {
                release(view!!)
                (view.parent as? ViewGroup)?.removeView(view)
            }
            "activeStack" -> activeStack = view?.let { stackIn(it) }
            "removed" -> note(view!!).removedId = number.toLong()
            "palette" -> applyPalette(activity, text ?: "", number != 0.0)
        }
    }

    @JvmStatic
    fun ask(name: String, text: String?): String? = when (name) {
        "storage" -> activity?.getSharedPreferences("uxide", Context.MODE_PRIVATE)?.getString(text, null)
        "locale" -> Locale.getDefault().toLanguageTag()
        "localTime" -> java.text.SimpleDateFormat("yyyy-MM-dd'T'HH:mm", Locale.US)
            .format(java.util.Date(text?.toDouble()?.toLong() ?: System.currentTimeMillis()))
        "now" -> SystemClock.elapsedRealtime().toString()
        else -> null
    }

    @JvmStatic
    fun http(id: Long, method: String, url: String, headers: String, body: ByteArray?) {
        Thread {
            try {
                val connection = URL(url).openConnection() as HttpURLConnection
                connection.requestMethod = method
                connection.connectTimeout = 30_000
                connection.readTimeout = 30_000
                headers.lineSequence().forEach { line ->
                    val split = line.indexOf(": ")
                    if (split > 0) connection.setRequestProperty(line.substring(0, split), line.substring(split + 2))
                }
                if (body != null) {
                    connection.doOutput = true
                    connection.outputStream.use { it.write(body) }
                }
                val status = connection.responseCode
                val bytes = (if (status >= 400) connection.errorStream else connection.inputStream)?.use { it.readBytes() }
                main.post { nativeHttp(id, status, bytes ?: ByteArray(0), null) }
            } catch (error: Throwable) {
                main.post { nativeHttp(id, 0, null, error.message ?: "Could not reach the server") }
            }
        }.start()
    }

    private fun showSheet(activity: Activity, content: View, id: Long) {
        val dialog = Dialog(activity)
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
        dialog.setOnDismissListener {
            sheets.remove(dialog)
            if (id != 0L) nativeEvent(id, "removed", 0.0)
        }
        sheets.add(dialog)
        dialog.show()
    }

    /** Whether the app shows its dark colors. */
    internal var dark = false
        private set

    /** The colors of the parts Uxide draws itself: bars, tab bars, the window. */
    private fun applyPalette(activity: Activity, colors: String, dark: Boolean) {
        val values = colors.split(",").map { it.toLong().toInt() }
        this.dark = dark
        palette = Palette(values[0], values[1], values[2], values[3], values[4])
        activity.window.decorView.setBackgroundColor(palette.background)
        root.setBackgroundColor(palette.background)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val light = android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            activity.window.insetsController?.setSystemBarsAppearance(if (dark) 0 else light, light)
        }
        restyleChrome(root)
    }

    private fun restyleChrome(view: View) {
        when (view) {
            is StackView -> view.restyle()
            is TabsView -> view.restyle()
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
        is LayersView -> view.fills
        else -> false
    }

    internal fun screenRemoved(id: Long) {
        if (id != 0L) nativeEvent(id, "removed", 0.0)
    }
}

/** What Uxide remembers about a view. */
internal class Note {
    var label: String? = null
    var background: Int? = null
    /** The radii of the corners, twice each, clockwise from the start of the top. */
    val corners = FloatArray(8)

    fun setCorners(above: Int, below: Int) {
        corners.fill(above.toFloat(), 0, 4)
        corners.fill(below.toFloat(), 4, 8)
    }

    var loadId = 0L
    var errorId = 0L
    var opacity = 1f
    var offsetX = 0f
    var offsetY = 0f
    var scale = 1f
    var turn = 0f
    var animate = 0L
    var backgroundChange: android.animation.Animator? = null
    /** The widths of the lines at the start, the top, the end and the bottom. */
    var borders = listOf(0, 0, 0, 0)
    var borderColor: Int? = null
    var grow = 0f
    var width: Int? = null
    var height: Int? = null
    var headers: String? = null
    var family: String? = null
    var weight = 400
    var count = 0
    var rowId = 0L
    var valueId = 0L
    var removedId = 0L
}

internal class Palette(
    val background: Int = Color.WHITE,
    val text: Int = Color.BLACK,
    val secondary: Int = Color.GRAY,
    val accent: Int = Color.BLUE,
    val separator: Int = Color.LTGRAY,
)

/** A column or a row: Uxide's `View` and `Row`, and the body of `if`/`for`. */
internal class BoxView(context: Context, startsHorizontal: Boolean) : LinearLayout(context) {
    private val horizontal get() = orientation == HORIZONTAL

    /** 0 stretch, 1 start, 2 center, 3 end, across the direction. */
    var align = 0
        set(value) { field = value; refit() }

    /** 0 start, 1 center, 2 end, 3 space between, along the direction. */
    var justify = 0
        set(value) { field = value; applyJustify() }

    var gap = 0
        set(value) {
            field = value
            dividerDrawable = GradientDrawable().apply { setSize(value, value) }
            showDividers = if (value > 0) SHOW_DIVIDER_MIDDLE else SHOW_DIVIDER_NONE
        }

    /** Whether this box wants all the height its parent has left. */
    var fills = false
        private set

    /** Where the next child goes; at the end if negative. A child that is here already moves there. */
    var nextPosition = -1

    /** For a container that can be dragged. */
    var drag: Dragging? = null

    override fun onInterceptTouchEvent(event: MotionEvent): Boolean =
        drag?.intercepts(event) == true || super.onInterceptTouchEvent(event)

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val isDragged = drag?.touched(event) == true
        // A tap still belongs to a container that can be tapped too.
        return if (isDragged && event.actionMasked != MotionEvent.ACTION_DOWN) true else super.onTouchEvent(event) || isDragged
    }

    /** Whether children that do not fit go on in another line. */
    var wraps = false
        set(value) { field = value; requestLayout() }

    /** The body of an `if` or `for`: it continues its parent's arrangement. */
    var region = false

    init {
        orientation = if (startsHorizontal) HORIZONTAL else VERTICAL
    }

    private fun applyJustify() {
        val along = when (justify) {
            1 -> if (horizontal) Gravity.CENTER_HORIZONTAL else Gravity.CENTER_VERTICAL
            2 -> if (horizontal) Gravity.END else Gravity.BOTTOM
            else -> if (horizontal) Gravity.START else Gravity.TOP
        }
        gravity = along
    }

    fun addChild(child: View) {
        // "Space between": a stretchy gap before every child but the first.
        if (justify == 3 && !wraps && childCount > 0) {
            addView(Space(context), if (horizontal) LayoutParams(0, MATCH_PARENT, 1f) else LayoutParams(MATCH_PARENT, 0, 1f))
        }
        if (child is BoxView && child.region) {
            child.orientation = orientation
            child.gap = gap
            child.align = align
        }
        val position = nextPosition
        nextPosition = -1
        if (child.parent === this) {
            // Moved without leaving the window, so a text field keeps its focus and keyboard.
            detachViewFromParent(child)
            attachViewToParent(child, position, paramsFor(child))
            requestLayout()
            invalidate()
        } else {
            addView(child, position, paramsFor(child))
        }
        refit()
    }

    private fun paramsFor(child: View): LayoutParams {
        val note = Bridge.note(child)
        val share = shareOf(child)
        val grows = share > 0f || Bridge.fills(child)
        val weight = if (share > 0f) share else if (grows) 1f else 0f
        val across = when (align) {
            1 -> if (horizontal) Gravity.TOP else Gravity.START
            2 -> if (horizontal) Gravity.CENTER_VERTICAL else Gravity.CENTER_HORIZONTAL
            3 -> if (horizontal) Gravity.BOTTOM else Gravity.END
            else -> Gravity.NO_GRAVITY
        }
        val stretch = align == 0
        val params = if (horizontal) {
            LayoutParams(note.width ?: if (grows) 0 else WRAP_CONTENT, note.height ?: if (stretch) MATCH_PARENT else WRAP_CONTENT, weight)
        } else {
            LayoutParams(note.width ?: if (stretch) MATCH_PARENT else WRAP_CONTENT, note.height ?: if (grows) 0 else WRAP_CONTENT, weight)
        }
        // A fixed size never stretches.
        if (horizontal && note.width != null || !horizontal && note.height != null) params.weight = 0f
        if (across != Gravity.NO_GRAVITY) params.gravity = across
        return params
    }

    /** What a child takes of the leftover space: its own `grow`, or that of everything in an `if` or `for`. */
    private fun shareOf(child: View): Float = if (child is BoxView && child.region) child.share else Bridge.note(child).grow

    /** The shares of the children of an `if` or `for` together. */
    private var share = 0f

    /** Recomputes who takes the leftover space, here and in the boxes above. */
    fun refit() {
        var changed = false
        var anyFills = false
        for (index in 0 until childCount) {
            val child = getChildAt(index)
            if (child is Space) continue
            if (!horizontal && Bridge.fills(child) || Bridge.note(child).grow > 0f) anyFills = anyFills || !horizontal
            val wanted = paramsFor(child)
            val current = child.layoutParams as LayoutParams
            if (current.width != wanted.width || current.height != wanted.height || current.weight != wanted.weight || current.gravity != wanted.gravity) {
                child.layoutParams = wanted
                changed = true
            }
        }
        // An `if` that shows nothing takes no gap in its parent.
        if (region) {
            val nowShare = (0 until childCount).map { shareOf(getChildAt(it)) }.sum()
            if (share != nowShare) {
                share = nowShare
                changed = true
            }
            val wanted = if ((0 until childCount).any { getChildAt(it).visibility != GONE }) VISIBLE else GONE
            if (visibility != wanted) {
                visibility = wanted
                changed = true
            }
        }
        // A column fills when something in it does; a row when a child of it does.
        val nowFills = (0 until childCount).any { Bridge.fills(getChildAt(it)) }
        if (nowFills != fills || changed) {
            fills = nowFills
            when (val above = parent) {
                is BoxView -> above.refit()
                is LayersView -> above.refit()
                is FrameLayout -> if (above.layoutParams != null && layoutParams is FrameLayout.LayoutParams) {
                    layoutParams = FrameLayout.LayoutParams(MATCH_PARENT, if (fills) MATCH_PARENT else WRAP_CONTENT)
                }
            }
        }
    }

    override fun removeAllViews() {
        super.removeAllViews()
        refit()
    }

    // --- Lines ---

    /** One child of a box that breaks into lines, with its place in the box. */
    private class Item(val view: View) {
        var x = 0
        var y = 0
    }

    private var items = emptyList<Item>()

    /** Whether this is the body of an `if` or `for` in a box that breaks into lines, which places its views. */
    private fun isInLines(): Boolean = region && (parent as? BoxView)?.let { it.wraps || it.isInLines() } == true

    private fun collect(into: MutableList<Item>) {
        for (index in 0 until childCount) {
            val child = getChildAt(index)
            when {
                child.visibility == GONE || child is Space -> {}
                child is BoxView && child.region -> child.collect(into)
                else -> into += Item(child)
            }
        }
    }

    private fun measureLines(widthSpec: Int, heightSpec: Int) {
        items = ArrayList<Item>().also { collect(it) }
        val isOpen = MeasureSpec.getMode(widthSpec) == MeasureSpec.UNSPECIFIED
        val space = if (isOpen) Int.MAX_VALUE / 2 else MeasureSpec.getSize(widthSpec) - paddingLeft - paddingRight
        val widest = MeasureSpec.makeMeasureSpec(space, if (isOpen) MeasureSpec.UNSPECIFIED else MeasureSpec.AT_MOST)
        val free = MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED)
        for (item in items) {
            val note = Bridge.note(item.view)
            item.view.measure(getChildMeasureSpec(widest, 0, note.width ?: WRAP_CONTENT), getChildMeasureSpec(free, 0, note.height ?: WRAP_CONTENT))
        }
        val lines = ArrayList<List<Item>>()
        var used = 0
        for (item in items) {
            val width = item.view.measuredWidth
            if (lines.isNotEmpty() && used + gap + width <= space) {
                (lines.last() as MutableList) += item
                used += gap + width
            } else {
                lines += mutableListOf(item)
                used = width
            }
        }
        val longest = lines.maxOfOrNull { line -> line.sumOf { it.view.measuredWidth } + gap * (line.size - 1) } ?: 0
        val width = resolveSize(longest + paddingLeft + paddingRight, widthSpec)
        var y = paddingTop
        for (line in lines) {
            val height = line.maxOf { it.view.measuredHeight }
            val leftOver = width - paddingLeft - paddingRight - line.sumOf { it.view.measuredWidth } - gap * (line.size - 1)
            var x = paddingLeft + when (justify) { 1 -> leftOver / 2; 2 -> leftOver; else -> 0 }
            for (item in line) {
                val room = height - item.view.measuredHeight
                item.x = x
                item.y = y + when (align) { 2 -> room / 2; 3 -> room; else -> 0 }
                x += item.view.measuredWidth + gap + if (justify == 3 && line.size > 1) leftOver / (line.size - 1) else 0
            }
            y += height + gap
        }
        val height = resolveSize(y - (if (lines.isEmpty()) 0 else gap) + paddingBottom, heightSpec)
        setMeasuredDimension(width, height)
        coverRegions(width, height)
    }

    /** The bodies of `if` and `for` are as large as the box, so that places in them are places in the box. */
    private fun coverRegions(width: Int, height: Int) {
        for (index in 0 until childCount) (getChildAt(index) as? BoxView)?.takeIf { it.region }?.let {
            it.measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(height, MeasureSpec.EXACTLY))
            it.coverRegions(width, height)
        }
    }

    private fun placeRegions(width: Int, height: Int) {
        for (index in 0 until childCount) (getChildAt(index) as? BoxView)?.takeIf { it.region }?.let {
            it.layout(0, 0, width, height)
            it.placeRegions(width, height)
        }
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        if (isInLines()) return
        if (!wraps) return super.onLayout(changed, left, top, right, bottom)
        placeRegions(right - left, bottom - top)
        val isMirrored = layoutDirection == LAYOUT_DIRECTION_RTL
        for (item in items) {
            val width = item.view.measuredWidth
            val x = if (isMirrored) right - left - item.x - width else item.x
            item.view.layout(x, item.y, x + width, item.y + item.view.measuredHeight)
        }
    }

    private fun LayoutParams.stretches() = (if (horizontal) height else width) == MATCH_PARENT

    /**
     * A box that is as high (in a column: as wide) as its content asks all its
     * children how large they are. LinearLayout leaves out the stretched ones
     * as soon as one child is not stretched, such as an image with a size, and
     * cuts them off.
     */
    override fun onMeasure(widthSpec: Int, heightSpec: Int) {
        if (wraps) return measureLines(widthSpec, heightSpec)
        if (isInLines()) return setMeasuredDimension(MeasureSpec.getSize(widthSpec), MeasureSpec.getSize(heightSpec))
        val isGiven = MeasureSpec.getMode(if (horizontal) heightSpec else widthSpec) == MeasureSpec.EXACTLY
        val shown = if (isGiven) emptyList() else (0 until childCount).map { getChildAt(it) }.filter { it.visibility != GONE }
        val stretched = shown.filter { (it.layoutParams as LayoutParams).stretches() }
        if (stretched.isEmpty() || stretched.size == shown.size) return super.onMeasure(widthSpec, heightSpec)

        fun across(size: Int) = stretched.forEach {
            val params = it.layoutParams as LayoutParams
            if (horizontal) params.height = size else params.width = size
        }
        across(WRAP_CONTENT)
        super.onMeasure(widthSpec, heightSpec)
        across(MATCH_PARENT)
        for (child in stretched) {
            val exactly = { size: Int -> MeasureSpec.makeMeasureSpec(maxOf(size, 0), MeasureSpec.EXACTLY) }
            if (horizontal) {
                child.measure(exactly(child.measuredWidth), exactly(measuredHeight - paddingTop - paddingBottom))
            } else {
                child.measure(exactly(measuredWidth - paddingLeft - paddingRight), exactly(child.measuredHeight))
            }
        }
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

/** Children on top of each other, all as large as the largest: Uxide's `Layers`. */
internal class LayersView(context: Context) : FrameLayout(context) {
    var fills = false
        private set

    /** For a container that can be dragged. */
    var drag: Dragging? = null

    override fun onInterceptTouchEvent(event: MotionEvent): Boolean =
        drag?.intercepts(event) == true || super.onInterceptTouchEvent(event)

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val isDragged = drag?.touched(event) == true
        // A tap still belongs to a container that can be tapped too.
        return if (isDragged && event.actionMasked != MotionEvent.ACTION_DOWN) true else super.onTouchEvent(event) || isDragged
    }

    fun addLayer(child: View) {
        val note = Bridge.note(child)
        addView(child, LayoutParams(note.width ?: MATCH_PARENT, note.height ?: MATCH_PARENT))
        refit()
    }

    fun refit() {
        val now = (0 until childCount).any { Bridge.fills(getChildAt(it)) }
        if (now == fills) return
        fills = now
        when (val above = parent) {
            is BoxView -> above.refit()
            is LayersView -> above.refit()
            is FrameLayout -> layoutParams = LayoutParams(MATCH_PARENT, if (fills) MATCH_PARENT else WRAP_CONTENT)
        }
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
            alpha = (shape.getDouble("opacity").coerceIn(0.0, 1.0) * 255).roundToInt()
        }
        if (shape.has("text")) {
            val text = shape.getString("text")
            val label = paint("fill").apply {
                val scaled = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, shape.getDouble("size").toFloat(), resources.displayMetrics)
                textSize = scaled / density
                typeface = Bridge.typeface(if (shape.isNull("font")) null else shape.getString("font"), shape.getInt("weight"))
                textAlign = listOf(Paint.Align.LEFT, Paint.Align.CENTER, Paint.Align.RIGHT)[shape.getInt("align")]
            }
            val (x, y) = shape.getDouble("x").toFloat() to shape.getDouble("y").toFloat()
            return listOf { canvas -> canvas.drawText(text, x, y, label) }
        }
        val path = Path().apply { read(shape.getString("path")) }
        val paints = ArrayList<Paint>()
        if (!shape.isNull("fill")) paints += paint("fill")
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
internal class StackView(context: Context, private val title: String, private val header: Boolean) : FrameLayout(context) {
    private class Screen(val view: View, val bar: TextView?, val back: TextView?, val id: Long)

    private val screens = ArrayList<Screen>()
    val rootContent = BoxView(context, false)

    init {
        addScreen(rootContent, title, 0L, false)
    }

    private fun addScreen(content: View, title: String, id: Long, canGoBack: Boolean) {
        val column = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
        var bar: TextView? = null
        var back: TextView? = null
        if (header) {
            val row = FrameLayout(context)
            bar = TextView(context).apply {
                text = title
                gravity = Gravity.CENTER
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
                typeface = Typeface.DEFAULT_BOLD
            }
            row.addView(bar, LayoutParams(MATCH_PARENT, Bridge.px(48.0)))
            if (canGoBack) {
                back = TextView(context).apply {
                    text = "‹ Back"
                    gravity = Gravity.CENTER_VERTICAL
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
                    setPadding(Bridge.px(12.0), 0, Bridge.px(12.0), 0)
                    setOnClickListener { pop() }
                }
                row.addView(back, LayoutParams(WRAP_CONTENT, Bridge.px(48.0)))
            }
            column.addView(row, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
        val body = FrameLayout(context)
        body.addView(content, LayoutParams(MATCH_PARENT, if (Bridge.fills(content)) MATCH_PARENT else WRAP_CONTENT))
        column.addView(body, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        addView(column, LayoutParams(MATCH_PARENT, MATCH_PARENT))
        screens.add(Screen(column, bar, back, id))
        restyle()
    }

    fun push(content: View, title: String, id: Long) = addScreen(content, title, id, true)

    fun replace(content: View, title: String, id: Long) {
        val old = ArrayList(screens)
        screens.clear()
        removeAllViews()
        addScreen(content, title, id, false)
        old.forEach { Bridge.screenRemoved(it.id) }
    }

    /** Leaves the top screen. Returns false on the first screen. */
    fun pop(): Boolean {
        if (screens.size <= 1) return false
        val top = screens.removeAt(screens.size - 1)
        removeView(top.view)
        Bridge.screenRemoved(top.id)
        return true
    }

    /** Reports every pushed screen as removed; the stack itself is about to go. */
    fun release() {
        val old = ArrayList(screens)
        screens.clear()
        old.forEach { Bridge.screenRemoved(it.id) }
    }

    fun restyle() {
        val palette = Bridge.palette
        screens.forEach { screen ->
            screen.view.setBackgroundColor(palette.background)
            screen.bar?.setTextColor(palette.text)
            screen.back?.setTextColor(palette.accent)
        }
    }
}

/** One tab's page and what its button shows: Uxide's `Tab`. */
internal class TabPage(context: Context, val title: String) : FrameLayout(context) {
    val content = BoxView(context, false)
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

    fun selectedStack(): StackView? = tabs.getOrNull(selected)?.stack

    fun select(position: Int) {
        selected = position.coerceIn(0, maxOf(0, tabs.size - 1))
        tabs.forEachIndexed { index, tab -> tab.visibility = if (index == selected) VISIBLE else GONE }
        Bridge.act("activeStack", this, null, 0.0)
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
