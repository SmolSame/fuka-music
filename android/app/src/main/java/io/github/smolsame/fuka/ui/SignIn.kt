package io.github.smolsame.fuka.ui

import android.annotation.SuppressLint
import android.webkit.CookieManager
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.R
import io.github.smolsame.fuka.Session

/** The wave of the icon in its own paint. */
@Composable
fun Mark(modifier: Modifier = Modifier) {
    val paint = wavePaint()
    Icon(
        painterResource(R.drawable.ic_fuka),
        null,
        modifier
            .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
            .drawWithCache {
                onDrawWithContent {
                    drawContent()
                    drawRect(paint, blendMode = BlendMode.SrcIn)
                }
            },
    )
}

/** What stands in for the app until somebody is signed in. */
@Composable
fun SignIn(session: Session) {
    var browsing by remember { mutableStateOf(false) }
    val accounts by Fuka.accounts.collectAsStateWithLifecycle()

    if (browsing) {
        BackHandler { browsing = false }
        GooglePage { cookies ->
            browsing = false
            Fuka.signIn(cookies)
        }
        return
    }

    Column(
        Modifier
            .fillMaxSize()
            .systemBarsPadding()
            .padding(horizontal = 28.dp, vertical = 24.dp),
    ) {
        Spacer(Modifier.weight(1f))
        Mark(Modifier.size(112.dp))
        Spacer(Modifier.height(28.dp))
        Text(stringResource(R.string.app_name), style = MaterialTheme.typography.displayLarge)
        Text(
            stringResource(R.string.slogan),
            style = MaterialTheme.typography.titleLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.weight(1.4f))
        Box(Modifier.fillMaxWidth().height(236.dp), Alignment.BottomCenter) {
            when (session) {
                Session.Starting -> CircularProgressIndicator(Modifier.align(Alignment.Center), strokeWidth = 3.dp)
                Session.Unreachable -> Choices(stringResource(R.string.failed_offline)) {
                    Button(Fuka::restore, Modifier.fillMaxWidth().height(52.dp)) {
                        Text(stringResource(R.string.retry))
                    }
                    TextButton(Fuka::openPhone, Modifier.fillMaxWidth().height(52.dp)) {
                        Text(stringResource(R.string.sign_in_alone))
                    }
                }
                else -> Choices(
                    if ((session as? Session.Out)?.failed == true) stringResource(R.string.sign_in_failed) else null,
                ) {
                    Button({ browsing = true }, Modifier.fillMaxWidth().height(52.dp)) {
                        Text(stringResource(R.string.sign_in))
                    }
                    TextButton({ Fuka.signIn(null) }, Modifier.fillMaxWidth().height(52.dp)) {
                        Text(stringResource(R.string.sign_in_guest))
                    }
                    TextButton(Fuka::stayAlone, Modifier.fillMaxWidth().height(52.dp)) {
                        Text(stringResource(R.string.sign_in_alone))
                    }
                }
            }
        }
    }

    if (accounts.isNotEmpty()) {
        AlertDialog(
            onDismissRequest = { Fuka.pickAccount(null) },
            title = { Text(stringResource(R.string.sign_in_pick)) },
            text = {
                Column {
                    accounts.forEach { account ->
                        Column(
                            Modifier
                                .fillMaxWidth()
                                .clickable { Fuka.pickAccount(account.id) }
                                .padding(vertical = 12.dp),
                        ) {
                            Text(account.name, style = MaterialTheme.typography.bodyLarge)
                            account.detail?.let { detail ->
                                Text(
                                    detail,
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton({ Fuka.pickAccount(null) }) { Text(stringResource(R.string.cancel)) }
            },
        )
    }
}

@Composable
private fun Choices(note: String?, buttons: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (note != null) {
            Text(
                note,
                Modifier.fillMaxWidth().padding(bottom = 8.dp),
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodyMedium,
                textAlign = TextAlign.Center,
            )
        }
        buttons()
    }
}

/** Google's own sign-in page, closed as soon as YouTube Music has its cookies. */
@SuppressLint("SetJavaScriptEnabled")
@Composable
private fun GooglePage(onCookies: (String) -> Unit) {
    var view by remember { mutableStateOf<WebView?>(null) }
    DisposableEffect(Unit) {
        onDispose {
            view?.destroy()
            // the core keeps the session from here on, and the token page has to stay a stranger
            CookieManager.getInstance().removeAllCookies(null)
            WebStorage.getInstance().deleteAllData()
        }
    }
    AndroidView(
        factory = { context ->
            WebView(context).apply {
                view = this
                settings.javaScriptEnabled = true
                settings.domStorageEnabled = true
                // Google turns the sign-in away when the agent names a web view
                settings.userAgentString = settings.userAgentString.replace("; wv", "")
                CookieManager.getInstance().setAcceptThirdPartyCookies(this, true)
                var done = false
                webViewClient = object : WebViewClient() {
                    override fun onPageFinished(view: WebView, url: String) {
                        if (done || !url.startsWith(LANDING)) return
                        val cookies = CookieManager.getInstance().getCookie(LANDING) ?: return
                        if (!Fuka.core.signedInWith(cookies)) return
                        done = true
                        onCookies(cookies)
                    }
                }
                loadUrl(Fuka.core.signInUrl())
            }
        },
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background)
            .systemBarsPadding()
            .imePadding(),
    )
}

private const val LANDING = "https://music.youtube.com"
