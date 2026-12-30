package com.draftkeep.app

import android.accessibilityservice.AccessibilityService
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.service.quicksettings.TileService
import android.text.InputType
import android.util.Log
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.InputMethodManager
import android.widget.Toast

data class TargetFieldRef(
    val appId: String,
    val appLabel: String,
    val windowId: Int,
    val elementId: String,
    val isCurrentlyEmpty: Boolean
)

class DraftkeepAccessibilityService : AccessibilityService() {
    companion object {
        private const val TAG = "DraftKeepA11y"
        private const val EMPTY_DEBOUNCE_MS = 300L
        private const val HIDE_PILL_DEBOUNCE_MS = 180L
        private const val CONTENT_THROTTLE_MS = 180L

        @Volatile
        var activeInstance: DraftkeepAccessibilityService? = null
    }

    private val handler = Handler(Looper.getMainLooper())
    private var pillController: FloatingPillController? = null
    private val appLabelCache = HashMap<String, String>()
    private var imePackages: Set<String> = emptySet()

    private var lastContextKey: String? = null
    private var lastAppId: String? = null
    private var lastWindowId: Long = 0
    private var lastElementId: String? = null
    private var lastNonEmptyKey: String? = null
    private var lastContentEventMs: Long = 0
    private val knownHintsByField = HashMap<String, LinkedHashSet<String>>()
    private val maxHintsPerField = 8

    private var pendingEmptyRunnable: Runnable? = null
    private var pendingEmptyKey: String? = null
    private var pendingHideRunnable: Runnable? = null
    private var currentTargetRef: TargetFieldRef? = null
    private var lastLoggedImeVisible: Boolean? = null
    @Volatile
    private var temporarilyHiddenPkg: String? = null
    @Volatile
    private var temporarilyHiddenContextKey: String? = null

    override fun onCreate() {
        super.onCreate()
        activeInstance = this
        refreshImePackages()
        val shouldBootPause = BootStartupPrefs.markAndCheckBootPause(this)
        try {
            DraftkeepNative.ensureLibraryAndCore(this)
            if (shouldBootPause) {
                DraftkeepNative.setPaused(true)
            }
        } catch (t: Throwable) {
            Log.e(TAG, "Failed to initialize DraftKeep native core", t)
        }
        pillController = FloatingPillController(this)
    }

    override fun onServiceConnected() {
        super.onServiceConnected()
        activeInstance = this
        refreshImePackages()
        try {
            DraftkeepNative.ensureLibraryAndCore(this)
            if (BootStartupPrefs.isPausedByBootGate(this)) {
                DraftkeepNative.setPaused(true)
            }
            DraftkeepNative.submitServiceStatus(true, null)
        } catch (t: Throwable) {
            Log.e(TAG, "Failed to report Accessibility Service connected", t)
        }
        requestTileRefresh()
    }

    override fun onUnbind(intent: Intent?): Boolean {
        teardown("Accessibility Service unbound")
        return super.onUnbind(intent)
    }

    override fun onInterrupt() {
        cancelPendingEmpty()
        pillController?.hide()
    }

    override fun onDestroy() {
        teardown("Accessibility Service destroyed")
        if (activeInstance === this) {
            activeInstance = null
        }
        super.onDestroy()
    }

    private fun teardown(notice: String) {
        cancelPendingEmpty()
        cancelPendingHide()
        clearTemporaryHide()
        pillController?.destroy()
        pillController = null
        try {
            DraftkeepNative.submitServiceStatus(false, notice)
        } catch (_: Throwable) {
            // Core may not be loaded during abrupt shutdown.
        }
        requestTileRefresh()
    }

    private fun clearTemporaryHide() {
        temporarilyHiddenPkg = null
        temporarilyHiddenContextKey = null
    }

    fun isPillTemporarilyHiddenFor(target: TargetFieldRef): Boolean {
        val hiddenKey = temporarilyHiddenContextKey ?: return false
        return hiddenKey == "${target.appId}|${target.windowId}|${target.elementId}"
    }

    fun temporarilyHidePillForApp(target: TargetFieldRef) {
        handler.post {
            temporarilyHiddenPkg = target.appId
            temporarilyHiddenContextKey = "${target.appId}|${target.windowId}|${target.elementId}"
            cancelPendingHide()
            pillController?.hide()
            Toast.makeText(
                this,
                "Pill hidden for this session",
                Toast.LENGTH_SHORT
            ).show()
        }
    }

    fun onMainActivityForegroundChanged(inForeground: Boolean) {
        if (!inForeground) return
        handler.post {
            cancelPendingEmpty()
            cancelPendingHide()
            clearTemporaryHide()
            pillController?.hide()
            currentTargetRef = null
        }
    }

    fun onPauseStateChanged(paused: Boolean) {
        handler.post {
            if (paused) {
                cancelPendingEmpty()
                cancelPendingHide()
                pillController?.hide()
            } else {
                clearTemporaryHide()
                refreshImePackages()
                evaluateCurrentFocusedField()
            }
        }
    }

    fun onConfigChanged() {
        handler.post {
            clearTemporaryHide()
            pillController?.refreshTheme()
            val target = currentTargetRef ?: return@post
            if (pillController?.isExpanded() == true) {
                if (DraftkeepNative.isPaused() || !DraftkeepNative.isPillEnabledForApp(target.appId, target.appLabel)) {
                    pillController?.hide()
                }
                return@post
            }
            syncPillVisibility(target)
        }
    }

    fun onSheetClosed() {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            syncPillVisibility(currentTargetRef)
        } else {
            handler.post { syncPillVisibility(currentTargetRef) }
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        handler.post {
            pillController?.refreshTheme()
        }
    }

    fun refreshCurrentTargetAndExpand() {
        val focused = findEditableFocusedNode(currentTargetRef)
        if (focused != null) {
            val isEmpty = isNodeEffectivelyEmpty(focused)
            currentTargetRef = currentTargetRef?.copy(isCurrentlyEmpty = isEmpty)
        }
    }

    fun isCurrentTargetEmpty(): Boolean {
        val node = findEditableFocusedNode(currentTargetRef)
        return if (node != null) isNodeEffectivelyEmpty(node) else (currentTargetRef?.isCurrentlyEmpty ?: true)
    }

    fun restoreText(text: String, forceReplace: Boolean) {
        val target = currentTargetRef
        val node = if (target != null) findEditableFocusedNode(target) else null

        if (node == null || target == null) {
            copyToClipboard(text)
            Toast.makeText(this, "Copied — tap Paste", Toast.LENGTH_SHORT).show()
            return
        }

        if (isSensitiveNode(node)) {
            Toast.makeText(this, "Refused to insert into sensitive field", Toast.LENGTH_SHORT).show()
            return
        }

        val isEmpty = isNodeEffectivelyEmpty(node)
        if (!isEmpty && !forceReplace) {
            copyToClipboard(text)
            Toast.makeText(this, "Copied — tap Paste", Toast.LENGTH_SHORT).show()
            return
        }

        val args = Bundle().apply {
            putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text)
        }
        val inserted = try {
            node.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args)
        } catch (_: Throwable) {
            false
        }

        if (inserted) {
            currentTargetRef = target.copy(isCurrentlyEmpty = text.isBlank())
            Toast.makeText(this, "Restored", Toast.LENGTH_SHORT).show()
        } else {
            copyToClipboard(text)
            Toast.makeText(this, "Copied — tap Paste", Toast.LENGTH_SHORT).show()
        }
    }

    fun copyToClipboard(text: String) {
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return
        cm.setPrimaryClip(ClipData.newPlainText("DraftKeep", text))
    }

    fun clearAppHistory(appId: String): Long {
        if (pendingEmptyKey?.startsWith("$appId|") == true) {
            cancelPendingEmpty()
        }
        if (lastNonEmptyKey?.startsWith("$appId|") == true) {
            lastNonEmptyKey = null
        }
        return DraftkeepNative.wipeApp(appId)
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event == null) return
        // Handle window-list changes before null-package and IME-package filters so soft-keyboard
        // open/close transitions are observed even when input focus remains unchanged.
        if (event.eventType == AccessibilityEvent.TYPE_WINDOWS_CHANGED) {
            handleWindowsChanged()
            return
        }
        val pkg = event.packageName?.toString() ?: return
        if (pkg.isBlank()) return

        // Ignore events emitted by soft keyboards or our own overlay window so focus stays stable.
        if (imePackages.contains(pkg)) {
            return
        }

        // Self-exclusion: ignore accessibility events emitted by our own floating pill / quick-history
        // overlay window (otherwise showing the pill triggers an event that immediately hides it!).
        if (pkg == packageName) {
            val isMainApp = MainActivity.isInForeground ||
                event.className?.toString()?.contains("MainActivity") == true
            if (!isMainApp) {
                return
            }
            cancelPendingEmpty()
            cancelPendingHide()
            pillController?.hide()
            currentTargetRef = null
            emitFocusTransitionIfChanged(pkg, resolveAppLabel(pkg), event.windowId.toLong(), null)
            return
        }

        val eventType = event.eventType
        if (eventType == AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED) {
            val now = System.currentTimeMillis()
            if (now - lastContentEventMs < CONTENT_THROTTLE_MS) {
                return
            }
            lastContentEventMs = now
        }

        val appLabel = resolveAppLabel(pkg)
        val rawSource = try {
            event.source
        } catch (_: Throwable) {
            null
        }
        var refreshed = false
        val focusedNode = if (rawSource != null && isEditableCandidate(rawSource)) {
            refreshed = try {
                rawSource.refresh()
            } catch (_: Throwable) {
                false
            }
            if (refreshed) {
                rawSource
            } else {
                try {
                    rootInActiveWindow?.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)
                } catch (_: Throwable) {
                    rawSource
                }
            }
        } else {
            val found = try {
                rootInActiveWindow?.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)
            } catch (_: Throwable) {
                null
            }
            if (found != null) {
                refreshed = try {
                    found.refresh()
                } catch (_: Throwable) {
                    false
                }
            }
            found
        }

        if (focusedNode == null || !isEditableCandidate(focusedNode)) {
            if (eventType == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED ||
                eventType == AccessibilityEvent.TYPE_VIEW_FOCUSED
            ) {
                // Leaving the hidden app for another app (e.g. Home launcher or another screen)
                // ends the temporary-hide session immediately; ignore transient SystemUI overlays.
                if (eventType == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED &&
                    temporarilyHiddenPkg != null &&
                    pkg != temporarilyHiddenPkg &&
                    pkg != "com.android.systemui"
                ) {
                    clearTemporaryHide()
                }
                // Debounce transient null-focus churn from popups/tooltips/IME transitions.
                scheduleHidePill()
                emitFocusTransitionIfChanged(pkg, appLabel, event.windowId.toLong(), null)
            }
            return
        }

        val nodePkg = focusedNode.packageName?.toString() ?: pkg
        if (nodePkg == packageName || imePackages.contains(nodePkg)) {
            return
        }
        val nodeLabel = resolveAppLabel(nodePkg)
        val winId = focusedNode.windowId.takeIf { it >= 0 } ?: event.windowId
        val elementId = focusedNode.viewIdResourceName?.takeIf { it.isNotBlank() }
            ?: "${focusedNode.className ?: "edit"}@$winId"
        val contextKey = "$nodePkg|$winId|$elementId"
        val nowMs = System.currentTimeMillis()

        // Mandatory password / sensitive suppression: drop immediately without debounce.
        if (isSensitiveNode(focusedNode)) {
            cancelPendingEmpty()
            cancelPendingHide()
            pillController?.hide()
            currentTargetRef = null
            DraftkeepNative.submitTextState(
                nodePkg,
                nodePkg,
                nodeLabel,
                winId.toLong(),
                elementId,
                "",
                DraftkeepNative.VERIFICATION_PASSWORD,
                true,
                nowMs
            )
            return
        }

        if (DraftkeepNative.isPaused()) {
            cancelPendingEmpty()
            cancelPendingHide()
            pillController?.hide()
            return
        }

        if (temporarilyHiddenContextKey != null && temporarilyHiddenContextKey != contextKey) {
            clearTemporaryHide()
        }
        emitFocusTransitionIfChanged(nodePkg, nodeLabel, winId.toLong(), elementId)

        val hintFieldKey = hintCacheKey(nodePkg, focusedNode)
        val extracted = extractTextSafely(focusedNode, event, hintFieldKey)
        val isEmpty = extracted.trim().isEmpty()

        if (BuildConfig.DEBUG) {
            val liveHint = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                focusedNode.hintText?.toString()
            } else {
                null
            }
            val showingHint = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                focusedNode.isShowingHintText
            } else {
                false
            }
            val evJoined = if (event.text.isNotEmpty()) event.text.joinToString("") else ""
            val nodeTextLen = focusedNode.text?.length ?: 0
            val synthHint = isSyntheticPlaceholderNode(focusedNode, liveHint)
            Log.d(
                TAG,
                "ev=${eventTypeName(eventType)} pkg=$nodePkg id=${focusedNode.viewIdResourceName ?: focusedNode.className} " +
                    "ref=$refreshed editable=${focusedNode.isEditable} focused=${focusedNode.isFocused} " +
                    "showHint=$showingHint hintLen=${liveHint?.length ?: -1} synthHint=$synthHint " +
                    "knownHints=${knownHintsByField[hintFieldKey]?.size ?: 0} " +
                    "sel=${focusedNode.textSelectionStart}:${focusedNode.textSelectionEnd} " +
                    "gran=${focusedNode.movementGranularities} " +
                    "aNext=${hasAction(focusedNode, AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY)} " +
                    "aPrev=${hasAction(focusedNode, AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY)} " +
                    "aSetSel=${hasAction(focusedNode, AccessibilityNodeInfo.ACTION_SET_SELECTION)} " +
                    "nodeLen=$nodeTextLen evLen=${evJoined.length} beforeLen=${event.beforeText?.length ?: -1} " +
                    "add=${event.addedCount} rem=${event.removedCount} outLen=${extracted.length} empty=$isEmpty"
            )
        }

        val targetRef = TargetFieldRef(
            appId = nodePkg,
            appLabel = nodeLabel,
            windowId = winId,
            elementId = elementId,
            isCurrentlyEmpty = isEmpty
        )
        currentTargetRef = targetRef

        syncPillVisibility(targetRef)

        if (isEmpty && lastNonEmptyKey == contextKey) {
            // Debounce transient non-empty -> empty snapshots caused by IME / layout churn.
            if (pendingEmptyKey != contextKey) {
                cancelPendingEmpty()
                pendingEmptyKey = contextKey
                val capturedPkg = nodePkg
                val capturedLabel = nodeLabel
                val capturedWin = winId.toLong()
                val capturedEl = elementId
                val r = Runnable {
                    pendingEmptyRunnable = null
                    pendingEmptyKey = null
                    lastNonEmptyKey = null
                    DraftkeepNative.submitTextState(
                        capturedPkg,
                        capturedPkg,
                        capturedLabel,
                        capturedWin,
                        capturedEl,
                        "",
                        DraftkeepNative.VERIFICATION_NON_PASSWORD,
                        false,
                        System.currentTimeMillis()
                    )
                }
                pendingEmptyRunnable = r
                handler.postDelayed(r, EMPTY_DEBOUNCE_MS)
            }
            return
        }

        if (!isEmpty) {
            if (pendingEmptyKey == contextKey) {
                cancelPendingEmpty()
            }
            lastNonEmptyKey = contextKey
        }

        DraftkeepNative.submitTextState(
            nodePkg,
            nodePkg,
            nodeLabel,
            winId.toLong(),
            elementId,
            extracted,
            DraftkeepNative.VERIFICATION_NON_PASSWORD,
            false,
            nowMs
        )
    }

    private fun evaluateCurrentFocusedField() {
        val node = try {
            rootInActiveWindow?.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)
        } catch (_: Throwable) {
            null
        } ?: return
        val pkg = node.packageName?.toString() ?: return
        if (pkg == packageName || !isEditableCandidate(node) || isSensitiveNode(node)) {
            pillController?.hide()
            return
        }
        val label = resolveAppLabel(pkg)
        val el = node.viewIdResourceName?.takeIf { it.isNotBlank() }
            ?: "${node.className ?: "edit"}@${node.windowId}"
        val ref = TargetFieldRef(pkg, label, node.windowId, el, isNodeEffectivelyEmpty(node))
        currentTargetRef = ref
        syncPillVisibility(ref)
    }

    private fun handleWindowsChanged() {
        if (DraftkeepNative.isPaused() || MainActivity.isInForeground) return
        val controller = pillController ?: return
        if (controller.isExpanded()) return

        val imeVisible = readImeVisibleWithDebugLog(controller)
        if (!imeVisible) {
            if (controller.isPillVisible()) {
                scheduleHidePill()
            }
            return
        }

        cancelPendingHide()
        val live = findLiveInputFocusNode()
        if (live == null || !isEditableCandidate(live)) {
            if (controller.isPillVisible()) {
                scheduleHidePill()
            }
            return
        }
        val livePkg = live.packageName?.toString() ?: return
        if (livePkg == packageName || imePackages.contains(livePkg)) {
            if (controller.isPillVisible()) {
                controller.hide()
                currentTargetRef = null
            }
            return
        }
        if (isSensitiveNode(live)) {
            cancelPendingEmpty()
            cancelPendingHide()
            controller.hide()
            currentTargetRef = null
            return
        }

        val nodeLabel = resolveAppLabel(livePkg)
        val winId = live.windowId.takeIf { it >= 0 } ?: currentTargetRef?.windowId ?: 0
        val elementId = live.viewIdResourceName?.takeIf { it.isNotBlank() }
            ?: "${live.className ?: "edit"}@$winId"
        val contextKey = "$livePkg|$winId|$elementId"
        if (temporarilyHiddenContextKey != null && temporarilyHiddenContextKey != contextKey) {
            clearTemporaryHide()
        }
        val existing = currentTargetRef
        val targetRef = if (existing != null &&
            "${existing.appId}|${existing.windowId}|${existing.elementId}" == contextKey
        ) {
            existing
        } else {
            TargetFieldRef(
                appId = livePkg,
                appLabel = nodeLabel,
                windowId = winId,
                elementId = elementId,
                isCurrentlyEmpty = isNodeEffectivelyEmpty(live)
            )
        }
        currentTargetRef = targetRef
        syncPillVisibility(targetRef, imeVisibleOverride = true)
    }

    private fun readImeVisibleWithDebugLog(controller: FloatingPillController): Boolean {
        if (!BuildConfig.DEBUG) {
            return controller.isImeWindowVisible()
        }
        val (visible, detail) = controller.describeImeState()
        if (visible != lastLoggedImeVisible) {
            lastLoggedImeVisible = visible
            Log.d(TAG, "imeVisible=$visible $detail pill=${controller.isPillVisible()} sheet=${controller.isExpanded()}")
        }
        return visible
    }

    private fun syncPillVisibility(target: TargetFieldRef?, imeVisibleOverride: Boolean? = null) {
        val controller = pillController ?: return
        if (target == null || DraftkeepNative.isPaused() ||
            !DraftkeepNative.isPillEnabledForApp(target.appId, target.appLabel)
        ) {
            cancelPendingHide()
            controller.hide()
            return
        }
        if (isPillTemporarilyHiddenFor(target)) {
            cancelPendingHide()
            controller.hide()
            return
        }
        if (controller.isExpanded()) {
            controller.refreshTheme()
            return
        }
        val imeVisible = imeVisibleOverride ?: readImeVisibleWithDebugLog(controller)
        if (!imeVisible) {
            if (controller.isPillVisible()) {
                scheduleHidePill()
            }
            return
        }
        cancelPendingHide()
        val wasVisible = controller.isPillVisible()
        try {
            controller.showPill(target)
            if (BuildConfig.DEBUG && !wasVisible && controller.isPillVisible()) {
                Log.d(TAG, "pillShown pkg=${target.appId} el=${target.elementId}")
            }
        } catch (t: Throwable) {
            Log.w(TAG, "Failed to update floating pill", t)
        }
    }

    private fun findLiveInputFocusNode(): AccessibilityNodeInfo? {
        val root = try {
            rootInActiveWindow
        } catch (_: Throwable) {
            null
        }
        return if (root != null) {
            try {
                root.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)
            } catch (_: Throwable) {
                null
            }
        } else {
            findEditableFocusedNode(currentTargetRef)
        }
    }

    private fun emitFocusTransitionIfChanged(pkg: String, title: String, winId: Long, elementId: String?) {
        val key = "$pkg|$winId|${elementId ?: ""}"
        if (key == lastContextKey) return
        val prevApp = lastAppId
        val prevWin = lastWindowId
        val prevEl = lastElementId
        lastContextKey = key
        lastAppId = pkg
        lastWindowId = winId
        lastElementId = elementId
        DraftkeepNative.submitFocusChanged(
            prevApp,
            prevWin,
            prevEl,
            pkg,
            pkg,
            title,
            winId,
            elementId,
            System.currentTimeMillis()
        )
    }

    private fun isEditableCandidate(node: AccessibilityNodeInfo): Boolean {
        if (node.isEditable) return true
        val cls = node.className?.toString()?.lowercase() ?: return false
        return cls.contains("edittext") || cls.contains("autocompletetextview")
    }

    private fun isSensitiveNode(node: AccessibilityNodeInfo): Boolean {
        if (node.isPassword) return true
        return isPasswordInputType(node.inputType)
    }

    private fun isPasswordInputType(inputType: Int): Boolean {
        if (inputType == 0) return false
        val klass = inputType and InputType.TYPE_MASK_CLASS
        val variation = inputType and InputType.TYPE_MASK_VARIATION
        return (klass == InputType.TYPE_CLASS_TEXT && (
            variation == InputType.TYPE_TEXT_VARIATION_PASSWORD ||
                variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD ||
                variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
            )) || (klass == InputType.TYPE_CLASS_NUMBER &&
            variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD)
    }

    private fun hintCacheKey(pkg: String, node: AccessibilityNodeInfo): String {
        val fieldId = node.viewIdResourceName?.takeIf { it.isNotBlank() }
            ?: node.className?.toString()?.takeIf { it.isNotBlank() }
            ?: "edit"
        return "$pkg|$fieldId"
    }

    private fun recordAndReadHint(node: AccessibilityNodeInfo, hintKey: String): String? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return null
        val hint = node.hintText?.toString()?.takeIf { it.isNotEmpty() } ?: return null
        val set = knownHintsByField.getOrPut(hintKey) { LinkedHashSet() }
        if (!set.contains(hint)) {
            if (set.size >= maxHintsPerField) {
                val iter = set.iterator()
                if (iter.hasNext()) {
                    iter.next()
                    iter.remove()
                }
            }
            set.add(hint)
        }
        return hint
    }

    private fun isKnownHintText(hintKey: String, liveHint: String?, candidate: String): Boolean {
        if (candidate.isEmpty()) return false
        if (!liveHint.isNullOrEmpty() && candidate == liveHint) return true
        return knownHintsByField[hintKey]?.contains(candidate) == true
    }

    private fun hasAction(node: AccessibilityNodeInfo, actionId: Int): Boolean {
        val actions = node.actionList ?: return false
        return actions.any { it.id == actionId }
    }

    /**
     * Detects custom `EditText` subclasses (such as Telegram's `EditTextBoldCursor`) that render
     * their own placeholder and call `info.setText(hint)` in `onInitializeAccessibilityNodeInfo`
     * after `super` saw an empty `mText`, without setting `hintText` or `isShowingHintText`.
     *
     * Because AOSP `TextView.onInitializeAccessibilityNodeInfoInternal` populates movement
     * granularities, movement actions, and `ACTION_SET_SELECTION` strictly from the underlying
     * `mText`, an empty field exhibits none of those capabilities even though `node.text` holds
     * the placeholder string (in any language).
     */
    private fun isSyntheticPlaceholderNode(node: AccessibilityNodeInfo, liveHint: String?): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && node.isShowingHintText) return true
        if (!liveHint.isNullOrEmpty()) return false
        val text = node.text ?: return false
        if (text.isEmpty()) return false
        if (node.movementGranularities != 0) return false
        if (hasAction(node, AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY)) return false
        if (hasAction(node, AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY)) return false
        if (hasAction(node, AccessibilityNodeInfo.ACTION_SET_SELECTION)) return false
        if (node.textSelectionStart > 0 || node.textSelectionEnd > 0) return false
        return true
    }

    private fun isNodeEffectivelyEmpty(node: AccessibilityNodeInfo): Boolean {
        val pkg = node.packageName?.toString() ?: ""
        val hintKey = hintCacheKey(pkg, node)
        val liveHint = recordAndReadHint(node, hintKey)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && node.isShowingHintText) {
            return true
        }
        val text = node.text?.toString() ?: ""
        if (text.isBlank()) return true
        if (isSyntheticPlaceholderNode(node, liveHint)) return true
        return isKnownHintText(hintKey, liveHint, text)
    }

    private fun extractTextSafely(
        node: AccessibilityNodeInfo,
        event: AccessibilityEvent,
        hintKey: String
    ): String {
        val liveHint = recordAndReadHint(node, hintKey)
        val showingHint = Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && node.isShowingHintText
        val nodeText = node.text?.toString() ?: ""

        if (event.eventType == AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED) {
            val evText = if (event.text.isNotEmpty()) event.text.joinToString("") else ""
            // Definitive clear event: never fall back to node.text, which custom EditTexts
            // (e.g. Telegram's EditTextBoldCursor) replace with placeholder text when empty.
            if (evText.isEmpty() && event.addedCount == 0 &&
                (event.removedCount > 0 || !event.beforeText.isNullOrEmpty())
            ) {
                return ""
            }
            if (showingHint && evText.isEmpty()) {
                return ""
            }
            if (evText.isNotEmpty()) {
                val nodeIsHint = showingHint ||
                    isSyntheticPlaceholderNode(node, liveHint) ||
                    isKnownHintText(hintKey, liveHint, nodeText)
                if (event.addedCount > 0) {
                    // User actively inserted characters: prefer non-hint nodeText if it carries
                    // more content than eventText (defends against truncated event payloads).
                    return if (!nodeIsHint && nodeText.length > evText.length) nodeText else evText
                }
                if (isKnownHintText(hintKey, liveHint, evText)) {
                    return ""
                }
                return if (!nodeIsHint && nodeText.length > evText.length) nodeText else evText
            }
        }

        if (showingHint || nodeText.isEmpty()) {
            return ""
        }
        if (isSyntheticPlaceholderNode(node, liveHint)) {
            return ""
        }
        if (isKnownHintText(hintKey, liveHint, nodeText)) {
            return ""
        }
        return nodeText
    }

    private fun eventTypeName(eventType: Int): String = when (eventType) {
        AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED -> "TEXT"
        AccessibilityEvent.TYPE_VIEW_FOCUSED -> "FOCUS"
        AccessibilityEvent.TYPE_VIEW_CLICKED -> "CLICK"
        AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED -> "WIN_STATE"
        AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED -> "CONTENT"
        else -> eventType.toString()
    }

    private fun findEditableFocusedNode(target: TargetFieldRef?): AccessibilityNodeInfo? {
        if (target == null) return null
        val rootFocused = try {
            rootInActiveWindow?.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)
        } catch (_: Throwable) {
            null
        }
        if (rootFocused != null && isEditableCandidate(rootFocused) &&
            rootFocused.packageName?.toString() == target.appId
        ) {
            return rootFocused
        }
        val allWindows = try {
            windows
        } catch (_: Throwable) {
            emptyList()
        }
        for (win in allWindows) {
            if (win.id != target.windowId) continue
            val root = win.root ?: continue
            val focused = root.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)
            if (focused != null && isEditableCandidate(focused) &&
                focused.packageName?.toString() == target.appId
            ) {
                return focused
            }
        }
        return null
    }

    private fun resolveAppLabel(pkg: String): String {
        appLabelCache[pkg]?.let { return it }
        val label = try {
            val info = packageManager.getApplicationInfo(pkg, 0)
            packageManager.getApplicationLabel(info).toString()
        } catch (_: PackageManager.NameNotFoundException) {
            pkg
        } catch (_: Throwable) {
            pkg
        }
        appLabelCache[pkg] = label
        return label
    }

    private fun refreshImePackages() {
        try {
            val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
            val enabled = imm?.enabledInputMethodList?.map { it.packageName }?.toMutableSet() ?: mutableSetOf()
            val defaultIme = Settings.Secure.getString(contentResolver, Settings.Secure.DEFAULT_INPUT_METHOD)
            defaultIme?.substringBefore('/')?.takeIf { it.isNotBlank() }?.let { enabled.add(it) }
            imePackages = enabled
        } catch (_: Throwable) {
            // Keep existing set.
        }
    }

    private fun cancelPendingEmpty() {
        pendingEmptyRunnable?.let { handler.removeCallbacks(it) }
        pendingEmptyRunnable = null
        pendingEmptyKey = null
    }

    private fun scheduleHidePill() {
        if (pendingHideRunnable != null) return
        val r = Runnable {
            pendingHideRunnable = null
            val controller = pillController ?: return@Runnable
            if (controller.isExpanded()) {
                return@Runnable
            }
            // Double-check live focus before hiding so transient transitions never flicker.
            val live = findLiveInputFocusNode()
            val focusInvalid = live == null || !isEditableCandidate(live) || isSensitiveNode(live) ||
                live.packageName?.toString() == packageName
            if (focusInvalid) {
                clearTemporaryHide()
                if (BuildConfig.DEBUG && controller.isOverlayVisible()) {
                    Log.d(TAG, "pillHidden reason=focus_lost")
                }
                controller.hide()
                currentTargetRef = null
                return@Runnable
            }
            if (!readImeVisibleWithDebugLog(controller)) {
                if (BuildConfig.DEBUG && controller.isPillVisible()) {
                    Log.d(TAG, "pillHidden reason=ime_hidden pkg=${currentTargetRef?.appId}")
                }
                // Focus stayed on the same editable input; keep target and session-hide intact.
                controller.hidePillOnly()
            }
        }
        pendingHideRunnable = r
        handler.postDelayed(r, HIDE_PILL_DEBOUNCE_MS)
    }

    private fun cancelPendingHide() {
        pendingHideRunnable?.let { handler.removeCallbacks(it) }
        pendingHideRunnable = null
    }

    private fun requestTileRefresh() {
        try {
            TileService.requestListeningState(this, ComponentName(this, PauseToggleTileService::class.java))
        } catch (_: Throwable) {
            // Ignore when tile is not added.
        }
    }
}
