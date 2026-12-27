package com.draftkeep.app

import android.content.Context
import android.provider.Settings
import org.json.JSONObject
import java.io.File

/**
 * Coordinates Android launch-on-boot and the once-per-boot paused capture gate
 * without requiring Rust/Keystore initialization when autostart is disabled.
 */
object BootStartupPrefs {
    private const val PREFS_NAME = "draftkeep_boot_prefs"
    private const val KEY_LAST_HANDLED_BOOT_COUNT = "last_handled_boot_count"
    private const val KEY_PAUSED_BY_BOOT_GATE = "paused_by_boot_gate"

    private fun prefs(context: Context) =
        context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    fun isAutostartEnabled(context: Context): Boolean {
        return try {
            val cfgFile = File(context.applicationContext.noBackupFilesDir, "config/config.json")
            if (!cfgFile.exists()) {
                true
            } else {
                JSONObject(cfgFile.readText(Charsets.UTF_8)).optBoolean("autostart", true)
            }
        } catch (_: Throwable) {
            // Match Rust AppConfig::load_or_default safe default (autostart = true).
            true
        }
    }

    fun currentBootCount(context: Context): Int {
        return try {
            Settings.Global.getInt(
                context.applicationContext.contentResolver,
                Settings.Global.BOOT_COUNT,
                -1
            )
        } catch (_: Throwable) {
            -1
        }
    }

    fun isPausedByBootGate(context: Context): Boolean =
        prefs(context).getBoolean(KEY_PAUSED_BY_BOOT_GATE, false)

    /**
     * Returns `true` when the Accessibility Service bound on a new boot while
     * launch-on-startup is disabled and must hold capture paused for this boot.
     */
    @Synchronized
    fun markAndCheckBootPause(context: Context): Boolean {
        val p = prefs(context)
        if (p.getBoolean(KEY_PAUSED_BY_BOOT_GATE, false)) {
            return true
        }
        val bootCount = currentBootCount(context)
        if (bootCount < 0) {
            return false
        }
        val lastBoot = p.getInt(KEY_LAST_HANDLED_BOOT_COUNT, -1)
        if (bootCount == lastBoot) {
            return false
        }
        if (!isAutostartEnabled(context)) {
            p.edit()
                .putInt(KEY_LAST_HANDLED_BOOT_COUNT, bootCount)
                .putBoolean(KEY_PAUSED_BY_BOOT_GATE, true)
                .apply()
            return true
        }
        p.edit()
            .putInt(KEY_LAST_HANDLED_BOOT_COUNT, bootCount)
            .apply()
        return false
    }

    /**
     * Records the current boot so disabling autostart mid-boot never triggers a false
     * boot pause on rebind. Returns `true` if a boot-gated pause should be cleared now.
     */
    @Synchronized
    fun onMainActivityOpened(context: Context): Boolean {
        val p = prefs(context)
        val bootCount = currentBootCount(context)
        val wasBootPaused = p.getBoolean(KEY_PAUSED_BY_BOOT_GATE, false)
        val editor = p.edit().putBoolean(KEY_PAUSED_BY_BOOT_GATE, false)
        if (bootCount >= 0) {
            editor.putInt(KEY_LAST_HANDLED_BOOT_COUNT, bootCount)
        }
        editor.apply()
        return wasBootPaused
    }

    @Synchronized
    fun clearBootGatePause(context: Context) {
        val p = prefs(context)
        val bootCount = currentBootCount(context)
        val editor = p.edit().putBoolean(KEY_PAUSED_BY_BOOT_GATE, false)
        if (bootCount >= 0) {
            editor.putInt(KEY_LAST_HANDLED_BOOT_COUNT, bootCount)
        }
        editor.apply()
    }
}
