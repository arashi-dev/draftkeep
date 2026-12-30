package com.draftkeep.app

import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.Rect
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.TextUtils
import android.text.TextWatcher
import android.util.TypedValue
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowManager
import android.view.accessibility.AccessibilityWindowInfo
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import org.json.JSONArray
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.abs

/**
 * Lightweight native Kotlin overlay rendered via `TYPE_ACCESSIBILITY_OVERLAY`.
 * Avoids `SYSTEM_ALERT_WINDOW` permission and avoids spawning a second WebView.
 * The expanded quick-history sheet always sets `FLAG_SECURE`.
 */
class FloatingPillController(private val service: DraftkeepAccessibilityService) {
    private val wm = service.getSystemService(Context.WINDOW_SERVICE) as WindowManager
    private val prefs = service.getSharedPreferences("draftkeep_pill_prefs", Context.MODE_PRIVATE)
    private val handler = Handler(Looper.getMainLooper())

    private var pillView: View? = null
    private var pillIconView: ImageView? = null
    private var pillIsDark: Boolean? = null
    private var pillParams: WindowManager.LayoutParams? = null
    private var sheetView: View? = null
    private var sheetIsDark: Boolean? = null
    private var sheetParams: WindowManager.LayoutParams? = null

    private var currentTarget: TargetFieldRef? = null
    @Volatile
    private var isDragging = false
    private var filterCurrentApp = true
    private var currentQuery = ""
    private var entriesContainer: LinearLayout? = null
    private var filterButton: TextView? = null
    private var pauseButton: TextView? = null
    private var clearAppButton: TextView? = null
    private var clearConfirmArmed = false
    private var clearResetRunnable: Runnable? = null
    private var searchInput: EditText? = null

    private fun dp(value: Int): Int = TypedValue.applyDimension(
        TypedValue.COMPLEX_UNIT_DIP,
        value.toFloat(),
        service.resources.displayMetrics
    ).toInt()

    private fun isDarkMode(): Boolean {
        val mode = try {
            DraftkeepNative.getThemeMode()
        } catch (_: Throwable) {
            "system"
        }
        return when (mode) {
            "dark" -> true
            "light" -> false
            else -> {
                val mask = service.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
                mask == Configuration.UI_MODE_NIGHT_YES
            }
        }
    }

    private fun applyPillTheme(badge: View, iconView: ImageView?, dark: Boolean) {
        val bgColor = if (dark) Color.parseColor("#18181B") else Color.parseColor("#FAFAF8")
        val strokeColor = if (dark) Color.parseColor("#3F3F46") else Color.parseColor("#D4D4D8")
        val markRes = if (dark) R.drawable.ic_draftkeep_mark_dark else R.drawable.ic_draftkeep_mark
        badge.background = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            setColor(bgColor)
            setStroke(dp(1), strokeColor)
        }
        iconView?.setImageResource(markRes)
        pillIsDark = dark
    }

    fun refreshTheme() {
        val dark = isDarkMode()
        val pill = pillView
        if (pill != null && pillIsDark != dark) {
            applyPillTheme(pill, pillIconView, dark)
        }
        if (sheetView != null && sheetIsDark != dark) {
            val prevFilter = filterCurrentApp
            val prevQuery = currentQuery
            collapseSheet()
            expandSheet(preserveFilter = prevFilter, preserveQuery = prevQuery)
        }
    }

    private fun baseScreenBounds(): IntArray {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val metrics = wm.currentWindowMetrics
            val sysInsets = metrics.windowInsets.getInsetsIgnoringVisibility(
                WindowInsets.Type.systemBars()
            )
            intArrayOf(metrics.bounds.width(), metrics.bounds.height(), sysInsets.top, sysInsets.bottom)
        } else {
            val dm = service.resources.displayMetrics
            intArrayOf(dm.widthPixels, dm.heightPixels, dp(28), dp(48))
        }
    }

    private fun collectImeRects(): List<IntBounds> {
        val result = ArrayList<IntBounds>()
        try {
            val rect = Rect()
            for (win in service.windows) {
                if (win.type == AccessibilityWindowInfo.TYPE_INPUT_METHOD) {
                    win.getBoundsInScreen(rect)
                    result.add(IntBounds(rect.left, rect.top, rect.right, rect.bottom))
                }
            }
        } catch (_: Throwable) {
            // Return whatever rects were read before the window list changed.
        }
        return result
    }

    private fun currentImeLayout(
        width: Int,
        topInset: Int,
        bottomBoundary: Int,
        imeRects: List<IntBounds> = collectImeRects()
    ): ImeLayout = evaluateImeWindows(
        imeRects = imeRects,
        width = width,
        topInset = topInset,
        bottomBoundary = bottomBoundary,
        minImeHeightPx = dp(100),
        dockedBottomTolerancePx = dp(24),
        minTopClearancePx = dp(120)
    )

    fun isImeWindowVisible(): Boolean {
        val bounds = baseScreenBounds()
        return currentImeLayout(bounds[0], bounds[2], bounds[1] - bounds[3]).isVisible
    }

    fun describeImeState(): Pair<Boolean, String> {
        val bounds = baseScreenBounds()
        val bottomBoundary = bounds[1] - bounds[3]
        val rects = collectImeRects()
        val layout = currentImeLayout(bounds[0], bounds[2], bottomBoundary, rects)
        val detail = "screen=${bounds[0]}x${bounds[1]} top=${bounds[2]} bottom=$bottomBoundary minH=${dp(100)} rects=$rects imeTop=${layout.imeTop}"
        return layout.isVisible to detail
    }

    private fun screenMetrics(): Triple<Int, Int, Int> {
        val bounds = baseScreenBounds()
        val width = bounds[0]
        val fullHeight = bounds[1]
        val topInset = bounds[2]
        val bottomInset = bounds[3]
        val bottomBoundary = fullHeight - bottomInset

        // AccessibilityService windows report the live IME rectangle even when WindowInsets does not.
        val imeLayout = currentImeLayout(width, topInset, bottomBoundary)
        val safeBottom = imeLayout.imeTop.coerceAtLeast(topInset + dp(180))
        return Triple(width, safeBottom, fullHeight - safeBottom)
    }

    fun isExpanded(): Boolean = sheetView != null

    fun isPillVisible(): Boolean = pillView != null

    fun isOverlayVisible(): Boolean = pillView != null || sheetView != null

    fun showPill(target: TargetFieldRef) {
        currentTarget = target
        if (sheetView != null) {
            refreshTheme()
            return
        }
        val (screenW, safeBottom, _) = screenMetrics()
        val size = dp(44)
        val margin = dp(10)
        val sideRight = prefs.getBoolean("side_right", true)
        val yRatio = prefs.getFloat("y_ratio", 0.62f).coerceIn(0.15f, 0.92f)
        val xPos = if (sideRight) screenW - size - margin else margin
        val maxY = (safeBottom - size - dp(12)).coerceAtLeast(dp(64))
        val yPos = (safeBottom * yRatio).toInt().coerceIn(dp(64), maxY)

        val existing = pillView
        val params = pillParams
        if (existing != null && params != null) {
            val dark = isDarkMode()
            if (pillIsDark != dark) {
                applyPillTheme(existing, pillIconView, dark)
            }
            // Avoid redundant WindowManager relayouts (prevents accessibility event churn & drag fighting).
            if (isDragging || (params.x == xPos && params.y == yPos)) {
                return
            }
            params.x = xPos
            params.y = yPos
            try {
                wm.updateViewLayout(existing, params)
            } catch (_: Throwable) {
                // Re-add below if window detached.
            }
            return
        }

        val lp = WindowManager.LayoutParams(
            size,
            size,
            WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
            PixelFormat.TRANSLUCENT
        ).apply {
            gravity = Gravity.TOP or Gravity.START
            x = xPos
            y = yPos
        }

        val iconView = ImageView(service).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        }
        val badge = FrameLayout(service).apply {
            elevation = dp(6).toFloat()
            contentDescription = "Open DraftKeep quick history"
            addView(
                iconView,
                FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT
                ).apply {
                    val pad = dp(6)
                    setMargins(pad, pad, pad, pad)
                }
            )
        }
        applyPillTheme(badge, iconView, isDarkMode())

        var downRawX = 0f
        var downRawY = 0f
        var startX = 0
        var startY = 0
        var dragged = false

        badge.setOnTouchListener { _, ev ->
            val (w, safeBottom, _) = screenMetrics()
            when (ev.action) {
                MotionEvent.ACTION_DOWN -> {
                    downRawX = ev.rawX
                    downRawY = ev.rawY
                    startX = lp.x
                    startY = lp.y
                    dragged = false
                    true
                }
                MotionEvent.ACTION_MOVE -> {
                    val dx = (ev.rawX - downRawX).toInt()
                    val dy = (ev.rawY - downRawY).toInt()
                    if (abs(dx) > dp(6) || abs(dy) > dp(6)) {
                        dragged = true
                        isDragging = true
                    }
                    lp.x = (startX + dx).coerceIn(margin, (w - size - margin).coerceAtLeast(margin))
                    lp.y = (startY + dy).coerceIn(dp(48), (safeBottom - size - dp(12)).coerceAtLeast(dp(48)))
                    try {
                        wm.updateViewLayout(badge, lp)
                    } catch (_: Throwable) {
                    }
                    true
                }
                MotionEvent.ACTION_UP -> {
                    isDragging = false
                    if (!dragged) {
                        service.refreshCurrentTargetAndExpand()
                        expandSheet()
                    } else {
                        val snapRight = lp.x + size / 2 >= w / 2
                        lp.x = if (snapRight) w - size - margin else margin
                        val nextRatio = (lp.y.toFloat() / safeBottom.toFloat()).coerceIn(0.15f, 0.92f)
                        prefs.edit()
                            .putBoolean("side_right", snapRight)
                            .putFloat("y_ratio", nextRatio)
                            .apply()
                        try {
                            wm.updateViewLayout(badge, lp)
                        } catch (_: Throwable) {
                        }
                    }
                    true
                }
                MotionEvent.ACTION_CANCEL -> {
                    isDragging = false
                    true
                }
                else -> false
            }
        }

        try {
            wm.addView(badge, lp)
            pillView = badge
            pillIconView = iconView
            pillParams = lp
        } catch (_: Throwable) {
            pillView = null
            pillIconView = null
            pillIsDark = null
            pillParams = null
        }
    }

    fun hide() {
        collapseSheet()
        removePillView()
    }

    fun hidePillOnly() {
        removePillView()
    }

    fun destroy() {
        hide()
        currentTarget = null
    }

    private fun removePillView() {
        pillView?.let {
            try {
                wm.removeView(it)
            } catch (_: Throwable) {
            }
        }
        pillView = null
        pillIconView = null
        pillIsDark = null
        pillParams = null
    }

    private fun expandSheet(preserveFilter: Boolean = true, preserveQuery: String = "") {
        if (sheetView != null) return
        val target = currentTarget ?: return
        removePillView()
        filterCurrentApp = preserveFilter
        currentQuery = preserveQuery

        val dark = isDarkMode()
        val bgCard = if (dark) Color.parseColor("#18181B") else Color.parseColor("#FFFFFF")
        val bgMuted = if (dark) Color.parseColor("#27272A") else Color.parseColor("#F4F4F5")
        val borderColor = if (dark) Color.parseColor("#3F3F46") else Color.parseColor("#E4E4E7")
        val fgPrimary = if (dark) Color.parseColor("#FAFAFA") else Color.parseColor("#09090B")
        val fgMuted = if (dark) Color.parseColor("#A1A1AA") else Color.parseColor("#71717A")

        val (screenW, safeBottom, bottomOffset) = screenMetrics()
        val sheetW = (screenW - dp(24)).coerceAtMost(dp(420))
        val sheetMaxH = (safeBottom * 0.56f).toInt().coerceIn(dp(240), dp(460))

        val lp = WindowManager.LayoutParams(
            sheetW,
            ViewGroup.LayoutParams.WRAP_CONTENT,
            WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
            WindowManager.LayoutParams.FLAG_SECURE or
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_WATCH_OUTSIDE_TOUCH or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
            PixelFormat.TRANSLUCENT
        ).apply {
            gravity = Gravity.CENTER_HORIZONTAL or Gravity.BOTTOM
            y = (bottomOffset + dp(12)).coerceAtLeast(dp(20))
        }

        val root = FrameLayout(service)
        root.setOnTouchListener { _, ev ->
            if (ev.action == MotionEvent.ACTION_OUTSIDE) {
                collapseSheetAndRestorePill()
                true
            } else {
                false
            }
        }

        val card = LinearLayout(service).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(12), dp(12), dp(12), dp(12))
            background = GradientDrawable().apply {
                cornerRadius = dp(16).toFloat()
                setColor(bgCard)
                setStroke(dp(1), borderColor)
            }
            elevation = dp(10).toFloat()
        }

        // Header row
        val header = LinearLayout(service).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val title = TextView(service).apply {
            text = "DraftKeep"
            textSize = 14f
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(fgPrimary)
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        }
        val filterBtn = TextView(service).apply {
            text = if (filterCurrentApp) target.appLabel.take(16) else "All apps"
            textSize = 11f
            setTextColor(fgPrimary)
            setPadding(dp(10), dp(6), dp(10), dp(6))
            background = GradientDrawable().apply {
                cornerRadius = dp(99).toFloat()
                setColor(bgMuted)
                setStroke(dp(1), borderColor)
            }
            setOnClickListener {
                resetClearConfirm()
                filterCurrentApp = !filterCurrentApp
                text = if (filterCurrentApp) target.appLabel.take(16) else "All apps"
                reloadEntries()
            }
        }
        filterButton = filterBtn

        val closeBtn = TextView(service).apply {
            text = "Close"
            textSize = 11f
            setTextColor(fgMuted)
            setPadding(dp(10), dp(6), dp(6), dp(6))
            setOnClickListener { collapseSheetAndRestorePill() }
        }
        header.addView(title)
        header.addView(filterBtn)
        header.addView(closeBtn)
        card.addView(header)

        // Search input (focusable only when explicitly tapped so target app keeps focus by default)
        val search = EditText(service).apply {
            hint = "Search saved drafts..."
            if (currentQuery.isNotEmpty()) {
                setText(currentQuery)
                setSelection(currentQuery.length)
            }
            textSize = 13f
            setTextColor(fgPrimary)
            setHintTextColor(fgMuted)
            isSingleLine = true
            setPadding(dp(10), dp(8), dp(10), dp(8))
            background = GradientDrawable().apply {
                cornerRadius = dp(10).toFloat()
                setColor(bgMuted)
                setStroke(dp(1), borderColor)
            }
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            ).apply {
                topMargin = dp(8)
            }
            setOnTouchListener { _, ev ->
                if (ev.action == MotionEvent.ACTION_DOWN) {
                    enableSheetFocusForSearch()
                }
                false
            }
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {
                    currentQuery = s?.toString() ?: ""
                    reloadEntries()
                }
                override fun afterTextChanged(s: Editable?) {}
            })
        }
        searchInput = search
        card.addView(search)

        // Scrollable entry list
        val scroll = ScrollView(service).apply {
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                sheetMaxH - dp(120)
            ).apply {
                topMargin = dp(8)
            }
        }
        val list = LinearLayout(service).apply {
            orientation = LinearLayout.VERTICAL
        }
        entriesContainer = list
        scroll.addView(list)
        card.addView(scroll)

        // Footer bar
        val footer = LinearLayout(service).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            ).apply {
                topMargin = dp(8)
            }
        }
        val hideBtn = TextView(service).apply {
            text = "Hide"
            textSize = 12f
            isSingleLine = true
            setTextColor(fgMuted)
            setPadding(dp(4), dp(6), dp(8), dp(6))
            setOnClickListener {
                collapseSheet()
                service.temporarilyHidePillForApp(target)
            }
        }
        val pauseBtn = TextView(service).apply {
            text = if (DraftkeepNative.isPaused()) "Resume" else "Pause"
            textSize = 12f
            isSingleLine = true
            setTextColor(fgMuted)
            setPadding(dp(8), dp(6), dp(8), dp(6))
            setOnClickListener {
                val next = DraftkeepNative.setPaused(!DraftkeepNative.isPaused())
                text = if (next) "Resume" else "Pause"
                if (next) {
                    hide()
                }
            }
        }
        pauseButton = pauseBtn

        val clearAppBtn = TextView(service).apply {
            text = "Clear"
            textSize = 12f
            isSingleLine = true
            setTextColor(Color.parseColor("#EF4444"))
            setPadding(dp(8), dp(6), dp(8), dp(6))
            setOnClickListener {
                if (!clearConfirmArmed) {
                    armClearConfirm(this, dark)
                    Toast.makeText(
                        service,
                        "Tap Confirm to clear all ${target.appLabel} history",
                        Toast.LENGTH_SHORT
                    ).show()
                } else {
                    resetClearConfirm()
                    val deleted = service.clearAppHistory(target.appId)
                    val msg = when {
                        deleted < 0 -> "Failed to clear ${target.appLabel} history"
                        deleted == 0L -> "No saved history for ${target.appLabel}"
                        deleted == 1L -> "Cleared 1 entry from ${target.appLabel}"
                        else -> "Cleared $deleted entries from ${target.appLabel}"
                    }
                    Toast.makeText(service, msg, Toast.LENGTH_SHORT).show()
                    reloadEntries()
                }
            }
        }
        clearAppButton = clearAppBtn

        val spacer = View(service).apply {
            layoutParams = LinearLayout.LayoutParams(0, 1, 1f)
        }
        val settingsBtn = TextView(service).apply {
            text = "Open DraftKeep"
            textSize = 12f
            isSingleLine = true
            typeface = Typeface.DEFAULT_BOLD
            setTextColor(fgPrimary)
            setPadding(dp(8), dp(6), dp(4), dp(6))
            setOnClickListener {
                collapseSheet()
                val intent = Intent(service, MainActivity::class.java).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                }
                service.startActivity(intent)
            }
        }
        footer.addView(hideBtn)
        footer.addView(pauseBtn)
        footer.addView(clearAppBtn)
        footer.addView(spacer)
        footer.addView(settingsBtn)
        card.addView(footer)

        root.addView(
            card,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            )
        )

        try {
            wm.addView(root, lp)
            sheetView = root
            sheetIsDark = dark
            sheetParams = lp
            reloadEntries()
        } catch (_: Throwable) {
            sheetView = null
            sheetIsDark = null
            sheetParams = null
            service.onSheetClosed()
        }
    }

    private fun enableSheetFocusForSearch() {
        val view = sheetView ?: return
        val params = sheetParams ?: return
        if (params.flags and WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE != 0) {
            params.flags = params.flags and WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE.inv()
            try {
                wm.updateViewLayout(view, params)
            } catch (_: Throwable) {
            }
            searchInput?.requestFocus()
        }
    }

    private fun armClearConfirm(btn: TextView, dark: Boolean) {
        clearResetRunnable?.let { handler.removeCallbacks(it) }
        clearConfirmArmed = true
        btn.text = "Confirm?"
        btn.typeface = Typeface.DEFAULT_BOLD
        btn.background = GradientDrawable().apply {
            cornerRadius = dp(8).toFloat()
            setColor(if (dark) Color.parseColor("#3F1D1D") else Color.parseColor("#FEF2F2"))
            setStroke(dp(1), Color.parseColor("#EF4444"))
        }
        val r = Runnable { resetClearConfirm() }
        clearResetRunnable = r
        handler.postDelayed(r, 3500L)
    }

    private fun resetClearConfirm() {
        clearResetRunnable?.let { handler.removeCallbacks(it) }
        clearResetRunnable = null
        clearConfirmArmed = false
        clearAppButton?.let { btn ->
            btn.text = "Clear"
            btn.typeface = Typeface.DEFAULT
            btn.background = null
        }
    }

    private fun collapseSheet() {
        resetClearConfirm()
        sheetView?.let {
            try {
                wm.removeView(it)
            } catch (_: Throwable) {
            }
        }
        sheetView = null
        sheetIsDark = null
        sheetParams = null
        entriesContainer = null
        filterButton = null
        pauseButton = null
        clearAppButton = null
        searchInput = null
    }

    private fun collapseSheetAndRestorePill() {
        collapseSheet()
        service.onSheetClosed()
    }

    private fun reloadEntries() {
        val container = entriesContainer ?: return
        val target = currentTarget ?: return
        container.removeAllViews()

        val dark = isDarkMode()
        val bgItem = if (dark) Color.parseColor("#27272A") else Color.parseColor("#F4F4F5")
        val borderColor = if (dark) Color.parseColor("#3F3F46") else Color.parseColor("#E4E4E7")
        val fgPrimary = if (dark) Color.parseColor("#FAFAFA") else Color.parseColor("#09090B")
        val fgMuted = if (dark) Color.parseColor("#A1A1AA") else Color.parseColor("#71717A")

        val appFilter = if (filterCurrentApp) target.appId else null
        val rawJson = DraftkeepNative.searchEntriesJson(currentQuery, appFilter, false, 30, 0)
        val array = try {
            JSONArray(rawJson)
        } catch (_: Throwable) {
            JSONArray()
        }

        if (array.length() == 0) {
            val empty = TextView(service).apply {
                text = if (filterCurrentApp) {
                    "No saved drafts for ${target.appLabel}. Tap the app chip above for All apps."
                } else {
                    "No matching drafts yet."
                }
                textSize = 12f
                setTextColor(fgMuted)
                setPadding(dp(8), dp(20), dp(8), dp(20))
                gravity = Gravity.CENTER
            }
            container.addView(empty)
            return
        }

        val targetEmpty = service.isCurrentTargetEmpty()
        val timeFmt = SimpleDateFormat("HH:mm", Locale.getDefault())

        for (i in 0 until array.length()) {
            val obj = array.getJSONObject(i)
            val id = obj.getLong("id")
            val preview = obj.optString("preview", "")
            val windowTitle = obj.optString("window_title", obj.optString("app_id", ""))
            val isLive = obj.optBoolean("is_live", false)
            val isPinned = obj.optBoolean("is_pinned", false)
            val updatedAt = obj.optLong("updated_at_ms", 0L)

            val item = LinearLayout(service).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(dp(10), dp(8), dp(10), dp(8))
                background = GradientDrawable().apply {
                    cornerRadius = dp(10).toFloat()
                    setColor(bgItem)
                    setStroke(dp(1), borderColor)
                }
                layoutParams = LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.WRAP_CONTENT
                ).apply {
                    bottomMargin = dp(6)
                }
            }

            val meta = TextView(service).apply {
                val flags = buildList {
                    if (isLive) add("Live")
                    if (isPinned) add("Pinned")
                }.joinToString(" • ")
                val timeStr = if (updatedAt > 0) timeFmt.format(Date(updatedAt)) else ""
                text = listOf(windowTitle, timeStr, flags).filter { it.isNotBlank() }.joinToString("  •  ")
                textSize = 10f
                setTextColor(fgMuted)
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
            }
            val body = TextView(service).apply {
                text = preview
                textSize = 13f
                setTextColor(fgPrimary)
                maxLines = 3
                ellipsize = TextUtils.TruncateAt.END
                textDirection = View.TEXT_DIRECTION_ANY_RTL
                layoutParams = LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.WRAP_CONTENT
                ).apply {
                    topMargin = dp(3)
                }
            }

            val actions = LinearLayout(service).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                layoutParams = LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.WRAP_CONTENT
                ).apply {
                    topMargin = dp(6)
                }
            }

            val primaryBtn = Button(service).apply {
                text = if (targetEmpty) "Insert" else "Copy"
                textSize = 11f
                minHeight = dp(30)
                minimumHeight = dp(30)
                setPadding(dp(10), 0, dp(10), 0)
                setOnClickListener {
                    val content = fetchEntryContent(id) ?: preview
                    collapseSheet()
                    service.restoreText(content, forceReplace = targetEmpty)
                    service.onSheetClosed()
                }
            }
            actions.addView(primaryBtn)

            if (!targetEmpty) {
                val replaceBtn = Button(service).apply {
                    text = "Replace"
                    textSize = 11f
                    minHeight = dp(30)
                    minimumHeight = dp(30)
                    setPadding(dp(10), 0, dp(10), 0)
                    setOnClickListener {
                        val content = fetchEntryContent(id) ?: preview
                        collapseSheet()
                        service.restoreText(content, forceReplace = true)
                        service.onSheetClosed()
                    }
                }
                actions.addView(replaceBtn)
            }

            val spacer = View(service).apply {
                layoutParams = LinearLayout.LayoutParams(0, 1, 1f)
            }
            actions.addView(spacer)

            val pinBtn = TextView(service).apply {
                text = if (isPinned) "Unpin" else "Pin"
                textSize = 11f
                setTextColor(fgMuted)
                setPadding(dp(8), dp(4), dp(8), dp(4))
                setOnClickListener {
                    DraftkeepNative.setEntryPinned(id, !isPinned)
                    reloadEntries()
                }
            }
            val delBtn = TextView(service).apply {
                text = "Delete"
                textSize = 11f
                setTextColor(Color.parseColor("#EF4444"))
                setPadding(dp(8), dp(4), dp(4), dp(4))
                setOnClickListener {
                    DraftkeepNative.deleteEntry(id)
                    reloadEntries()
                }
            }
            actions.addView(pinBtn)
            actions.addView(delBtn)

            item.addView(meta)
            item.addView(body)
            item.addView(actions)
            container.addView(item)
        }
    }

    private fun fetchEntryContent(id: Long): String? {
        val raw = DraftkeepNative.getEntryJson(id) ?: return null
        return try {
            val obj = org.json.JSONObject(raw)
            if (obj.has("content") && !obj.isNull("content")) obj.getString("content") else null
        } catch (_: Throwable) {
            null
        }
    }
}
