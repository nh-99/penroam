package ink.penroam.app

import android.os.Bundle
import android.view.MotionEvent
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

/**
 * The app's only activity.
 *
 * The app draws edge to edge, but Android WebView does not reliably report the system bars
 * through CSS `env(safe-area-inset-*)`, and it never reports the bottom gesture area. Without
 * that, the bottom toolbar sits on top of the gesture navigation strip, and swiping along it
 * switches apps instead of scrolling the toolbar. So this activity measures the insets itself
 * and hands them to the page as CSS variables (`--pr-native-inset-top|right|bottom|left`, in
 * CSS pixels). `main.css` takes the larger of those and `env()`.
 *
 * Drawing edge to edge also means the window is not resized for the on-screen keyboard, which
 * would cover the bottom toolbar while typing. The keyboard's height is passed as `keyboard`
 * (`--pr-native-keyboard`) so the toolbar can sit above it.
 */
class MainActivity : TauriActivity() {
  @Volatile private var insetsJson = """{"top":0,"right":0,"bottom":0,"left":0,"keyboard":0}"""
  private val stylusButton = StylusButtonEraser()

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }

  // A stylus pressed with its side button held erases; see StylusButtonEraser for why the
  // WebView can't be left to handle it.
  override fun dispatchTouchEvent(ev: MotionEvent): Boolean {
    val out = stylusButton.rewrite(ev) ?: return true
    if (out === ev) return super.dispatchTouchEvent(ev)
    try {
      return super.dispatchTouchEvent(out)
    } finally {
      out.recycle()
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    // Wry calls this before it loads the first page, so the interface is present from the
    // start. The page reads it once at startup, which also covers reloads: a value pushed
    // with evaluateJavascript before the document exists is lost.
    webView.addJavascriptInterface(InsetsBridge(), "PenroamInsets")

    ViewCompat.setOnApplyWindowInsetsListener(webView) { view, insets ->
      val bars = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
      )
      // With gesture navigation the bottom gesture zone is taller than the handle drawn in
      // the navigation bar, and apps can't opt out of it, so keep controls above it.
      val gestures = insets.getInsets(WindowInsetsCompat.Type.mandatorySystemGestures())
      val density = view.resources.displayMetrics.density
      fun css(px: Int) = px / density
      val top = css(bars.top)
      val right = css(bars.right)
      val bottom = css(maxOf(bars.bottom, gestures.bottom))
      val left = css(bars.left)
      // Measured from the bottom of the window, so it already includes the navigation bar.
      val keyboard = if (insets.isVisible(WindowInsetsCompat.Type.ime()))
        css(insets.getInsets(WindowInsetsCompat.Type.ime()).bottom) else 0f
      insetsJson = """{"top":$top,"right":$right,"bottom":$bottom,"left":$left,"keyboard":$keyboard}"""
      view.post {
        (view as WebView).evaluateJavascript(
          "window.__penroamApplyInsets && window.__penroamApplyInsets($insetsJson)", null
        )
      }
      // Leave the insets unconsumed so the WebView still sees them.
      insets
    }
    ViewCompat.requestApplyInsets(webView)
  }

  private inner class InsetsBridge {
    @JavascriptInterface
    fun get(): String = insetsJson
  }
}
