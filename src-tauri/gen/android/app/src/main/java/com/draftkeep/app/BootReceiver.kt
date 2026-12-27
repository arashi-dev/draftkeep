package com.draftkeep.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log

/**
 * Post-unlock (`directBootAware="false"`) receiver that warms up Draftkeep's shared Rust
 * `CoreRuntime` silently after boot or sideloaded APK replacement when startup is enabled.
 * Never launches an Activity.
 */
class BootReceiver : BroadcastReceiver() {
    companion object {
        private const val TAG = "DraftkeepBoot"
    }

    override fun onReceive(context: Context, intent: Intent?) {
        val action = intent?.action ?: return
        if (action != Intent.ACTION_BOOT_COMPLETED &&
            action != Intent.ACTION_MY_PACKAGE_REPLACED
        ) {
            return
        }
        val appCtx = context.applicationContext
        val pendingResult = goAsync()
        Thread({
            try {
                if (!BootStartupPrefs.isAutostartEnabled(appCtx)) {
                    Log.d(TAG, "Skipping background warmup for $action (autostart disabled)")
                    return@Thread
                }
                val ok = DraftkeepNative.ensureLibraryAndCore(appCtx)
                Log.d(TAG, "Background warmup for $action completed: ok=$ok")
            } catch (t: Throwable) {
                Log.e(TAG, "Background warmup failed for $action", t)
            } finally {
                pendingResult.finish()
            }
        }, "draftkeep-boot-warmup").apply {
            isDaemon = true
            start()
        }
    }
}
