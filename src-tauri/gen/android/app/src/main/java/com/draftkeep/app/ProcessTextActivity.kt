package com.draftkeep.app

import android.app.Activity
import android.content.Intent
import android.os.Bundle

/**
 * Handles Android `ACTION_PROCESS_TEXT` selections by forwarding highlighted text into Draftkeep
 * for inspection, search against history, or copying without altering the source text.
 */
class ProcessTextActivity : Activity() {
    companion object {
        const val EXTRA_SHARED_TEXT = "com.draftkeep.app.EXTRA_SHARED_TEXT"
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val selected = intent?.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)?.toString()
        if (!selected.isNullOrBlank()) {
            try {
                DraftkeepNative.ensureLibraryAndCore(this)
                DraftkeepNative.setPendingSharedText(selected)
            } catch (_: Throwable) {
                // Fall back to intent extra delivered to MainActivity.
            }
            val launch = Intent(this, MainActivity::class.java).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                putExtra(EXTRA_SHARED_TEXT, selected)
            }
            startActivity(launch)
        }
        finish()
    }
}
