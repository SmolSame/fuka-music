package io.github.smolsame.fuka.ui

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.IOException

/** Asks for a Spotify link or a file, and starts bringing it over. */
@Composable
fun SpotifyImport(onClose: () -> Unit) {
    val context = LocalContext.current.applicationContext
    val actions = LocalActions.current
    val unreadable = stringResource(R.string.import_file)
    var link by rememberSaveable { mutableStateOf("") }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        onClose()
        Fuka.scope.launch {
            val path = try {
                withContext(Dispatchers.IO) { copied(context, uri) }
            } catch (_: IOException) {
                return@launch actions.say(unreadable)
            }
            Fuka.importSpotify(path)
        }
    }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.import_spotify)) },
        text = {
            Column {
                Text(stringResource(R.string.import_detail))
                OutlinedTextField(
                    link,
                    { link = it },
                    Modifier.fillMaxWidth().padding(top = 16.dp),
                    label = { Text(stringResource(R.string.import_link)) },
                    singleLine = true,
                )
                TextButton({ pick.launch(arrayOf("*/*")) }, Modifier.padding(top = 8.dp)) {
                    Text(stringResource(R.string.import_pick_file))
                }
            }
        },
        confirmButton = {
            TextButton(
                {
                    onClose()
                    // a path would be read as a file
                    Fuka.importSpotify(link.trim().trimStart('/'))
                },
                enabled = link.isNotBlank(),
            ) { Text(stringResource(R.string.import_start)) }
        },
        dismissButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

/** Copies what `uri` names to where the core can read it, under its own name. */
private fun copied(context: Context, uri: Uri): String {
    val name = context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
        ?.use { row -> if (row.moveToFirst()) row.getString(0) else null }
        .orEmpty()
        .replace('/', '_')
        .trimStart('.')
        .ifBlank { "spotify" }
    val folder = context.cacheDir.resolve("import").apply {
        deleteRecursively()
        mkdirs()
    }
    val file = folder.resolve(name)
    val from = context.contentResolver.openInputStream(uri) ?: throw IOException("cannot open the file")
    from.use { input -> file.outputStream().use { input.copyTo(it) } }
    return file.path
}
