package com.draftkeep.app

import android.content.Intent
import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
    companion object {
        @Volatile
        var isInForeground = false
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        // Initialize the shared Rust CoreRuntime + Android Keystore bridge before Tauri boots.
        DraftkeepNative.ensureLibraryAndCore(this)
        handleIncomingText(intent)
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
    }

    override fun onResume() {
        super.onResume()
        isInForeground = true
        DraftkeepAccessibilityService.activeInstance?.onMainActivityForegroundChanged(true)
    }

    override fun onPause() {
        isInForeground = false
        super.onPause()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIncomingText(intent)
    }

    private fun handleIncomingText(intent: Intent?) {
        val text = intent?.getStringExtra(ProcessTextActivity.EXTRA_SHARED_TEXT) ?: return
        if (text.isNotBlank()) {
            DraftkeepNative.setPendingSharedText(text)
            intent.removeExtra(ProcessTextActivity.EXTRA_SHARED_TEXT)
        }
    }
}
