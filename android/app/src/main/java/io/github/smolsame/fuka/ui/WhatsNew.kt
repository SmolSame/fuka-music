package io.github.smolsame.fuka.ui

import android.content.Context
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.content.edit
import io.github.smolsame.fuka.BuildConfig
import io.github.smolsame.fuka.R

/** The version the notes below are about. A fix release that keeps them does not show them again. */
private const val NOTED = "1.3.0"
private const val READ = "read"

private class Note(@param:DrawableRes val icon: Int, @param:StringRes val title: Int, @param:StringRes val detail: Int)

private val NOTES = listOf(
    Note(R.drawable.ic_palette, R.string.glass, R.string.news_glass),
    Note(R.drawable.ic_gauge, R.string.speed, R.string.news_speed),
    Note(R.drawable.ic_ban, R.string.news_block, R.string.news_block_detail),
)

/** Shows once, after an update, what the new version brought. A new install has nothing to compare. */
@Composable
fun WhatsNewOnce() {
    val context = LocalContext.current
    var shown by remember { mutableStateOf(unread(context)) }
    if (shown) WhatsNew { shown = false }
}

/** The notes themselves, which the settings open too. */
@Composable
fun WhatsNew(onClose: () -> Unit) {
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.news_title, BuildConfig.VERSION_NAME)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(16.dp)) {
                NOTES.forEach { note ->
                    Row {
                        Glyph(note.icon, null)
                        Spacer(Modifier.width(14.dp))
                        Column {
                            Text(stringResource(note.title), style = MaterialTheme.typography.titleSmall)
                            Text(stringResource(note.detail), style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClose) { Text(stringResource(R.string.news_done)) } },
    )
}

/** Whether these notes are new to someone who had the app before them. Asking marks them read. */
private fun unread(context: Context): Boolean {
    val kept = context.getSharedPreferences("news", Context.MODE_PRIVATE)
    if (kept.getString(READ, null) == NOTED) return false
    kept.edit { putString(READ, NOTED) }
    val app = context.packageManager.getPackageInfo(context.packageName, 0)
    return app.lastUpdateTime > app.firstInstallTime
}
