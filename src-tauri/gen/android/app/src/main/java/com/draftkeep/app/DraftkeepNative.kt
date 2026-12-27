package com.draftkeep.app

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import android.service.quicksettings.TileService
import java.io.File

/**
 * Single Kotlin <-> Rust JNI bridge shared by `MainActivity`, `DraftkeepAccessibilityService`,
 * Quick Settings tiles, and `ProcessTextActivity`.
 */
object DraftkeepNative {
    @Volatile
    private var loaded = false

    @Volatile
    private var initialized = false

    const val VERIFICATION_UNVERIFIED = 0
    const val VERIFICATION_NON_PASSWORD = 1
    const val VERIFICATION_PASSWORD = 2
    const val VERIFICATION_SECURE_INPUT = 3

    @Synchronized
    fun ensureLibraryAndCore(context: Context): Boolean {
        val appCtx = context.applicationContext
        if (!loaded) {
            System.loadLibrary("draftkeep_lib")
            loaded = true
        }
        if (initialized) {
            return true
        }
        val base = appCtx.noBackupFilesDir
        val cfgDir = File(base, "config").apply { mkdirs() }
        val dataDir = File(base, "data").apply { mkdirs() }
        val ok = ensureInitialized(appCtx, cfgDir.absolutePath, dataDir.absolutePath)
        initialized = ok
        return ok
    }

    @JvmStatic
    external fun ensureInitialized(context: Context, configDir: String, dataDir: String): Boolean

    @JvmStatic
    external fun submitTextState(
        appId: String,
        processName: String,
        windowTitle: String,
        windowHandleId: Long,
        elementId: String?,
        text: String,
        verificationCode: Int,
        isSensitive: Boolean,
        timestampMs: Long
    ): Boolean

    @JvmStatic
    external fun submitFocusChanged(
        fromAppId: String?,
        fromWindowId: Long,
        fromElementId: String?,
        toAppId: String,
        toProcessName: String,
        toWindowTitle: String,
        toWindowId: Long,
        toElementId: String?,
        timestampMs: Long
    ): Boolean

    @JvmStatic
    external fun submitServiceStatus(connected: Boolean, notice: String?)

    @JvmStatic
    external fun searchEntriesJson(
        query: String,
        appId: String?,
        pinnedOnly: Boolean,
        limit: Int,
        offset: Int
    ): String

    @JvmStatic
    external fun getEntryJson(id: Long): String?

    @JvmStatic
    external fun setEntryPinned(id: Long, pinned: Boolean): Boolean

    @JvmStatic
    external fun deleteEntry(id: Long): Boolean

    @JvmStatic
    external fun wipeApp(appId: String): Long

    @JvmStatic
    external fun setPaused(paused: Boolean): Boolean

    @JvmStatic
    external fun isPaused(): Boolean

    @JvmStatic
    external fun getThemeMode(): String

    @JvmStatic
    external fun isPillEnabledForApp(appId: String, windowTitle: String): Boolean

    @JvmStatic
    external fun setPendingSharedText(text: String)

    @JvmStatic
    external fun getStatusJson(): String

    // Called from Rust via cached class reference.
    @JvmStatic
    fun keystoreGetSecret(context: Context): String? =
        AndroidKeystoreHelper.getSecret(context)

    @JvmStatic
    fun keystoreSetSecret(context: Context, secret: String) {
        AndroidKeystoreHelper.setSecret(context, secret)
    }

    @JvmStatic
    fun onPauseStateChangedFromRust(context: Context, paused: Boolean) {
        if (!paused) {
            BootStartupPrefs.clearBootGatePause(context)
        }
        DraftkeepAccessibilityService.activeInstance?.onPauseStateChanged(paused)
        try {
            TileService.requestListeningState(
                context,
                ComponentName(context, PauseToggleTileService::class.java)
            )
        } catch (_: Throwable) {
            // Ignore when tile is not added.
        }
    }

    @JvmStatic
    fun onConfigChangedFromRust(context: Context) {
        DraftkeepAccessibilityService.activeInstance?.onConfigChanged()
    }

    @JvmStatic
    fun openSystemSettings(context: Context, kind: String): Boolean {
        val intent = when (kind) {
            "accessibility" -> Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)
            "app_details" -> Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
                data = Uri.fromParts("package", context.packageName, null)
            }
            "battery" -> Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
            else -> return false
        }
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return try {
            context.startActivity(intent)
            true
        } catch (_: Throwable) {
            // Fallback to app details when OEM lacks a direct settings screen.
            try {
                val fallback = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
                    data = Uri.fromParts("package", context.packageName, null)
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                context.startActivity(fallback)
                true
            } catch (_: Throwable) {
                false
            }
        }
    }
}
