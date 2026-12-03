package ink.penroam.app

import android.view.MotionEvent

/**
 * Makes a stylus held down with its side button pressed erase on the web canvas.
 *
 * Android WebView never passes such a stroke to the page: Chromium hands touch events whose
 * stylus button is pressed to its own stylus text selection, which consumes them. On a Samsung
 * tablet the pen then neither draws nor erases while the S Pen button is held.
 *
 * So [MainActivity] runs every touch event through [rewrite] before the WebView sees it. When a
 * stylus touches down with its button pressed, that whole contact is passed on as an eraser tip
 * (`TOOL_TYPE_ERASER`) with the button bits cleared. Chromium reports an eraser tip as a pen
 * pressing button 5 (`buttons` bit 32), which `penErases` in `editor/input.ts` already treats as
 * erasing. When the button is pressed or released in the middle of a contact, only the button bits
 * are cleared: the contact keeps the tool it started with, because Chromium gives an eraser a
 * different pointer id from a pen, and switching mid-stroke would end one stroke and start another.
 *
 * Fingers and mice pass through untouched, and so does a stylus with no button pressed.
 */
internal class StylusButtonEraser {
  /** Whether the stylus contact in progress started with its button pressed. */
  private var erasing = false

  /**
   * Returns the event to hand to the WebView: [e] itself when nothing needs changing, otherwise a
   * rewritten copy that the caller must recycle after dispatching. Returns null for a button
   * press or release that belongs to a stylus contact, which the caller should consume.
   */
  fun rewrite(e: MotionEvent): MotionEvent? {
    val stylus = stylusIndex(e)
    when (e.actionMasked) {
      MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN ->
        if (e.actionIndex == stylus) erasing = (e.buttonState and SIDE_BUTTON) != 0
      MotionEvent.ACTION_BUTTON_PRESS, MotionEvent.ACTION_BUTTON_RELEASE ->
        if (stylus >= 0) return null
    }
    val out = if (stylus < 0 || (!erasing && (e.buttonState and SIDE_BUTTON) == 0)) e else copy(e)
    // The contact ends with the stylus pointer's up or a cancel; the next one decides afresh.
    when (e.actionMasked) {
      MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> erasing = false
      MotionEvent.ACTION_POINTER_UP -> if (e.actionIndex == stylus) erasing = false
    }
    return out
  }

  /**
   * Copies [e] with the side button cleared and, while erasing, the stylus pointer turned into an
   * eraser. Batched history is kept, since it carries most of a fast stroke's samples.
   *
   * The copy is built from window coordinates and has no raw-coordinate offset, so its `rawX`
   * equals its `x`. Chromium uses that offset only for screen coordinates, not for the client
   * coordinates the editor reads.
   */
  private fun copy(e: MotionEvent): MotionEvent {
    val n = e.pointerCount
    val props = Array(n) { i ->
      MotionEvent.PointerProperties().also { p ->
        e.getPointerProperties(i, p)
        if (erasing && p.toolType == MotionEvent.TOOL_TYPE_STYLUS) p.toolType = MotionEvent.TOOL_TYPE_ERASER
      }
    }
    // `h` is a history index, or -1 for the current sample.
    fun coords(h: Int) = Array(n) { i ->
      MotionEvent.PointerCoords().also { c ->
        if (h < 0) e.getPointerCoords(i, c) else e.getHistoricalPointerCoords(i, h, c)
      }
    }
    val history = e.historySize
    val out = MotionEvent.obtain(
      e.downTime, if (history > 0) e.getHistoricalEventTime(0) else e.eventTime,
      e.action, n, props, coords(if (history > 0) 0 else -1), e.metaState,
      e.buttonState and SIDE_BUTTON.inv(), e.xPrecision, e.yPrecision, e.deviceId, e.edgeFlags,
      e.source, e.flags,
    )
    for (h in 1 until history) out.addBatch(e.getHistoricalEventTime(h), coords(h), e.metaState)
    if (history > 0) out.addBatch(e.eventTime, coords(-1), e.metaState)
    return out
  }

  private fun stylusIndex(e: MotionEvent): Int =
    (0 until e.pointerCount).firstOrNull { e.getToolType(it) == MotionEvent.TOOL_TYPE_STYLUS } ?: -1

  private companion object {
    /**
     * The S Pen reports its button as `BUTTON_STYLUS_PRIMARY`. Some pens and older Android
     * versions report `BUTTON_SECONDARY` instead, and Chromium treats both the same.
     */
    const val SIDE_BUTTON = MotionEvent.BUTTON_STYLUS_PRIMARY or MotionEvent.BUTTON_SECONDARY
  }
}
