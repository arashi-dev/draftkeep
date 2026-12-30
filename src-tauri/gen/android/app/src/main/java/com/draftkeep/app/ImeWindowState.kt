package com.draftkeep.app

internal data class IntBounds(
    val left: Int,
    val top: Int,
    val right: Int,
    val bottom: Int
)

internal data class ImeLayout(
    val isVisible: Boolean,
    val imeTop: Int
)

/**
 * Classifies `AccessibilityWindowInfo.TYPE_INPUT_METHOD` rectangles against usable screen bounds.
 *
 * A window counts as a visible soft keyboard when its intersection with `[0, topInset, width, bottomBoundary]`
 * has positive width and clipped height >= [minImeHeightPx]. This filters out empty, off-screen, or thin
 * nav-bar/suggestion-strip windows while recognizing both docked and floating keyboards.
 *
 * Only docked keyboards (bottom edge within [dockedBottomTolerancePx] of [bottomBoundary]) pull [ImeLayout.imeTop]
 * upward so floating keyboards do not artificially displace the side-docked pill.
 */
internal fun evaluateImeWindows(
    imeRects: List<IntBounds>,
    width: Int,
    topInset: Int,
    bottomBoundary: Int,
    minImeHeightPx: Int,
    dockedBottomTolerancePx: Int,
    minTopClearancePx: Int
): ImeLayout {
    if (width <= 0 || bottomBoundary <= topInset) {
        return ImeLayout(isVisible = false, imeTop = bottomBoundary)
    }

    var isVisible = false
    var imeTop = bottomBoundary
    val minDockedTop = topInset + minTopClearancePx
    val dockedBottomThreshold = bottomBoundary - dockedBottomTolerancePx

    for (rect in imeRects) {
        val visLeft = maxOf(rect.left, 0)
        val visRight = minOf(rect.right, width)
        val visTop = maxOf(rect.top, topInset)
        val visBottom = minOf(rect.bottom, bottomBoundary)

        if (visRight <= visLeft || visBottom <= visTop) continue
        val visHeight = visBottom - visTop
        if (visHeight < minImeHeightPx) continue

        isVisible = true
        if (rect.bottom >= dockedBottomThreshold && rect.top in minDockedTop until imeTop) {
            imeTop = rect.top
        }
    }

    return ImeLayout(isVisible = isVisible, imeTop = imeTop)
}
