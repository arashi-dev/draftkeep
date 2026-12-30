package com.draftkeep.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ImeWindowStateTest {
    private val width = 1080
    private val topInset = 90
    private val bottomBoundary = 2200
    private val minImeHeight = 300 // ~100dp at xxhdpi
    private val dockedTolerance = 72 // ~24dp at xxhdpi
    private val minTopClearance = 360 // ~120dp at xxhdpi

    private fun eval(rects: List<IntBounds>): ImeLayout = evaluateImeWindows(
        imeRects = rects,
        width = width,
        topInset = topInset,
        bottomBoundary = bottomBoundary,
        minImeHeightPx = minImeHeight,
        dockedBottomTolerancePx = dockedTolerance,
        minTopClearancePx = minTopClearance
    )

    @Test
    fun emptyWindowListIsHidden() {
        val result = eval(emptyList())
        assertFalse(result.isVisible)
        assertEquals(bottomBoundary, result.imeTop)
    }

    @Test
    fun zeroHeightInvertedAndOffscreenRectsAreHidden() {
        val rects = listOf(
            IntBounds(0, 0, 0, 0),
            IntBounds(0, 1800, 1080, 1800),
            IntBounds(0, 1900, 1080, 1500),
            IntBounds(0, 2200, 1080, 2400),
            IntBounds(0, 0, 1080, 90),
            IntBounds(1080, 1400, 1600, 2200),
            IntBounds(-600, 1400, 0, 2200)
        )
        val result = eval(rects)
        assertFalse(result.isVisible)
        assertEquals(bottomBoundary, result.imeTop)
    }

    @Test
    fun thinNavOrSuggestionStripBelowThresholdIsHidden() {
        val result = eval(listOf(IntBounds(0, bottomBoundary - 168, width, bottomBoundary)))
        assertFalse(result.isVisible)
        assertEquals(bottomBoundary, result.imeTop)
    }

    @Test
    fun exactHeightThresholdBoundary() {
        val justBelow = eval(listOf(IntBounds(0, bottomBoundary - (minImeHeight - 1), width, bottomBoundary)))
        assertFalse(justBelow.isVisible)

        val exact = eval(listOf(IntBounds(0, bottomBoundary - minImeHeight, width, bottomBoundary)))
        assertTrue(exact.isVisible)
        assertEquals(bottomBoundary - minImeHeight, exact.imeTop)
    }

    @Test
    fun dockedKeyboardIsVisibleAndUpdatesImeTop() {
        val result = eval(listOf(IntBounds(0, 1380, width, bottomBoundary)))
        assertTrue(result.isVisible)
        assertEquals(1380, result.imeTop)
    }

    @Test
    fun dockedKeyboardExtendingIntoNavBarChecksClippedHeight() {
        val visibleResult = eval(listOf(IntBounds(0, 1450, width, 2340)))
        assertTrue(visibleResult.isVisible)
        assertEquals(1450, visibleResult.imeTop)

        val navOnlyResult = eval(listOf(IntBounds(0, bottomBoundary - 120, width, 2340)))
        assertFalse(navOnlyResult.isVisible)
        assertEquals(bottomBoundary, navOnlyResult.imeTop)
    }

    @Test
    fun floatingKeyboardIsVisibleWithoutDistortingDockedImeTop() {
        val result = eval(listOf(IntBounds(120, 900, 960, 1600)))
        assertTrue(result.isVisible)
        assertEquals(bottomBoundary, result.imeTop)
    }

    @Test
    fun partiallyClippedKeyboardChecksUsableIntersection() {
        val visibleHoriz = eval(listOf(IntBounds(900, 1500, 1500, 2200)))
        assertTrue(visibleHoriz.isVisible)
        assertEquals(1500, visibleHoriz.imeTop)

        val tallFullscreen = eval(listOf(IntBounds(0, 200, width, 2200)))
        assertTrue(tallFullscreen.isVisible)
        // Too close to topInset (< topInset + minTopClearance), so imeTop stays at bottomBoundary.
        assertEquals(bottomBoundary, tallFullscreen.imeTop)
    }

    @Test
    fun multipleImeWindowsPickVisibleDockedTop() {
        val result = eval(
            listOf(
                IntBounds(0, bottomBoundary - 90, width, bottomBoundary),
                IntBounds(0, 1420, width, bottomBoundary),
                IntBounds(100, 950, 900, 1300)
            )
        )
        assertTrue(result.isVisible)
        assertEquals(1420, result.imeTop)
    }

    @Test
    fun invalidScreenBoundsReturnHidden() {
        val zeroWidth = evaluateImeWindows(
            imeRects = listOf(IntBounds(0, 1400, 1080, 2200)),
            width = 0,
            topInset = topInset,
            bottomBoundary = bottomBoundary,
            minImeHeightPx = minImeHeight,
            dockedBottomTolerancePx = dockedTolerance,
            minTopClearancePx = minTopClearance
        )
        assertFalse(zeroWidth.isVisible)

        val invertedScreen = evaluateImeWindows(
            imeRects = listOf(IntBounds(0, 1400, 1080, 2200)),
            width = width,
            topInset = 2200,
            bottomBoundary = 2200,
            minImeHeightPx = minImeHeight,
            dockedBottomTolerancePx = dockedTolerance,
            minTopClearancePx = minTopClearance
        )
        assertFalse(invertedScreen.isVisible)
    }
}
