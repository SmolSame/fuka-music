package io.github.smolsame.fuka.core

import android.annotation.SuppressLint
import android.content.Context
import android.net.Uri
import android.util.Log
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import io.github.smolsame.fuka.Fuka
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONObject

/**
 * The web page that mints YouTube's proof-of-origin tokens, opened off the screen when the core
 * asks for one and closed a little after its last answer. `potoken.js`, shared with the desktop
 * app, does the minting and leaves each answer in a cookie.
 *
 * Every call has to come from the main thread.
 */
class TokenPage(private val context: Context) {
    private var page: WebView? = null
    private var minting: Job? = null
    private var closing: Job? = null

    fun mint(binding: String) {
        minting?.cancel()
        closing?.cancel()
        minting = Fuka.scope.launch {
            val open = page
            val patience = if (open == null) PATIENCE else ANSWER
            when (open) {
                null -> if (!open(binding)) return@launch failed(binding, "there is no web view to mint in")
                else -> open.evaluateJavascript(
                    "window.sonoraPoToken && window.sonoraPoToken(${JSONObject.quote(binding)})",
                    null,
                )
            }
            val answer = withTimeoutOrNull(patience) {
                var found = answer(binding)
                while (found == null) {
                    delay(TICK)
                    found = answer(binding)
                }
                found
            }
            when {
                answer == null -> failed(binding, "the page did not answer")
                answer.startsWith(FAILED) -> failed(binding, answer.drop(1))
                else -> {
                    Fuka.core.giveToken(binding, answer)
                    closing = Fuka.scope.launch {
                        delay(LINGER)
                        close()
                    }
                }
            }
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun open(binding: String): Boolean {
        // a phone can have its web view missing or being updated, which throws
        val view = runCatching { WebView(context) }.getOrNull() ?: return false
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            view.destroy()
            return false
        }
        view.settings.javaScriptEnabled = true
        view.settings.domStorageEnabled = true
        view.settings.mediaPlaybackRequiresUserGesture = true
        view.webViewClient = object : WebViewClient() {
            override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                close()
                return true
            }
        }
        val script = context.assets.open("potoken.js").bufferedReader().use { it.readText() }
        WebViewCompat.addDocumentStartJavaScript(view, script, setOf("https://www.youtube.com"))
        view.loadUrl("$PAGE?binding=${Uri.encode(binding)}")
        page = view
        return true
    }

    /** The page's answer for [binding], or `null` while the cookie holds none or an older one. */
    private fun answer(binding: String): String? {
        val prefix = Uri.encode(binding) + ":"
        return CookieManager.getInstance().getCookie("https://www.youtube.com")
            ?.split(';')
            ?.map(String::trim)
            ?.firstOrNull { it.startsWith("$COOKIE=") }
            ?.substringAfter('=')
            ?.takeIf { it.startsWith(prefix) }
            ?.removePrefix(prefix)
    }

    private fun failed(binding: String, why: String) {
        Log.w("fuka", "potoken: no token was minted: $why")
        close()
        Fuka.core.giveToken(binding, null)
    }

    private fun close() {
        page?.destroy()
        page = null
        Fuka.core.tokenPageClosed()
    }

    private companion object {
        /** The embed player of the first video on YouTube, the lightest page with the minter. */
        const val PAGE = "https://www.youtube.com/embed/jNQXAC9IVRw"
        const val COOKIE = "SONORA_POT"
        const val FAILED = "!"
        const val TICK = 100L
        const val PATIENCE = 45_000L
        const val ANSWER = 10_000L
        const val LINGER = 20_000L
    }
}
