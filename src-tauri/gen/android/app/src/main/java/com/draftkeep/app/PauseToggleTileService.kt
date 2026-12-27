package com.draftkeep.app

import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService

class PauseToggleTileService : TileService() {
    override fun onStartListening() {
        super.onStartListening()
        refreshTile()
    }

    override fun onClick() {
        super.onClick()
        DraftkeepNative.ensureLibraryAndCore(this)
        val currentlyPaused = DraftkeepNative.isPaused()
        DraftkeepNative.setPaused(!currentlyPaused)
        refreshTile()
    }

    private fun refreshTile() {
        val paused = try {
            DraftkeepNative.ensureLibraryAndCore(this)
            DraftkeepNative.isPaused()
        } catch (_: Throwable) {
            true
        }
        qsTile?.apply {
            state = if (paused) Tile.STATE_INACTIVE else Tile.STATE_ACTIVE
            label = getString(R.string.tile_pause_label)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                subtitle = if (paused) "Paused" else "Active"
            }
            updateTile()
        }
    }
}
