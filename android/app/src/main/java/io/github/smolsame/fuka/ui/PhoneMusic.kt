package io.github.smolsame.fuka.ui

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.provider.MediaStore.Audio.Media
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.triStateToggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TriStateCheckbox
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.fuka_mobile.CollectionPage
import java.io.File
import java.text.Collator
import java.text.Normalizer

private val AUDIO = when {
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU -> Manifest.permission.READ_MEDIA_AUDIO
    else -> Manifest.permission.READ_EXTERNAL_STORAGE
}

/** One music file on the phone, as Android's own list of them has it. */
private class PhoneSong(val path: String, val title: String, val artist: String) {
    val folder: String = File(path).parent.orEmpty()
    val words = plain("$title $artist ${File(path).name}")
}

/** `text` as a search compares it, without case or accents. */
private fun plain(text: String) = Normalizer.normalize(text, Normalizer.Form.NFD)
    .filter { Character.getType(it) != Character.NON_SPACING_MARK.toInt() }
    .lowercase()
    .replace('đ', 'd')

/** Reads the music on the phone, ringtones and recordings left out, by title. */
private suspend fun phoneMusic(context: Context): List<PhoneSong> = withContext(Dispatchers.IO) {
    val columns = arrayOf(Media.DATA, Media.TITLE, Media.ARTIST)
    context.contentResolver
        .query(Media.EXTERNAL_CONTENT_URI, columns, "${Media.IS_MUSIC} != 0", null, null)
        ?.use { row ->
            buildList {
                while (row.moveToNext()) {
                    val path = row.getString(0) ?: continue
                    val artist = row.getString(2)?.takeIf { it != MediaStore.UNKNOWN_STRING }
                    add(PhoneSong(path, row.getString(1) ?: File(path).name, artist.orEmpty()))
                }
            }
        }
        .orEmpty()
        // Android takes no sorting by the language of the phone in the query itself
        .sortedWith(compareBy(Collator.getInstance(), PhoneSong::title))
}

/** Picks music files on the phone, one by one or a folder at a time, for the local [playlist]. */
@Composable
fun AddMusicPage(playlist: String, padding: PaddingValues) {
    val context = LocalContext.current
    val activity = LocalActivity.current
    val actions = LocalActions.current
    val resources = LocalResources.current
    var allowed by remember { mutableStateOf(context.checkSelfPermission(AUDIO) == PackageManager.PERMISSION_GRANTED) }
    var songs by remember { mutableStateOf<List<PhoneSong>?>(null) }
    var round by remember { mutableIntStateOf(0) }
    // in the order they were picked, which is the order they go in
    var picked by rememberSaveable(stateSaver = listSaver({ it.toList() }, { LinkedHashSet(it) })) {
        mutableStateOf(LinkedHashSet<String>())
    }
    var query by rememberSaveable { mutableStateOf("") }
    var whole by rememberSaveable { mutableStateOf(false) }
    val request = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        allowed = granted
        // once it was refused for good, only the phone's settings can give it
        if (!granted && activity?.shouldShowRequestPermissionRationale(AUDIO) == false) {
            context.startActivity(
                Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)),
            )
        }
    }
    LifecycleResumeEffect(Unit) {
        allowed = context.checkSelfPermission(AUDIO) == PackageManager.PERMISSION_GRANTED
        round++
        onPauseOrDispose {}
    }
    LaunchedEffect(allowed, round) { if (allowed) songs = phoneMusic(context.applicationContext) }

    val keyboard = LocalFocusManager.current
    val list = rememberLazyListState()
    // the button that adds stands under the keyboard
    LaunchedEffect(list.isScrollInProgress) { if (list.isScrollInProgress) keyboard.clearFocus() }

    fun toggle(paths: List<String>) {
        keyboard.clearFocus()
        val next = LinkedHashSet(picked)
        if (next.containsAll(paths)) next.removeAll(paths.toSet()) else next.addAll(paths)
        picked = next
    }

    fun add() {
        val paths = picked.toList()
        actions.back()
        actions.say(resources.getString(R.string.adding))
        Fuka.scope.launch {
            val done = Fuka.asking({ actions.say(resources.getString(R.string.failed_here)) }) { addFiles(playlist, paths) }
                ?: return@launch
            Fuka.edited()
            val said = resources.getQuantityString(R.plurals.added_songs, done.added.toInt(), done.added.toInt())
            val left = done.skipped.toInt()
            actions.say(if (left == 0) said else "$said ${resources.getQuantityString(R.plurals.skipped_songs, left, left)}")
        }
    }

    Column(Modifier.fillMaxSize().padding(top = padding.calculateTopPadding(), bottom = padding.calculateBottomPadding())) {
        Row(Modifier.padding(start = 8.dp, end = EDGE, top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            GlyphButton(R.drawable.ic_chevron_left, stringResource(R.string.back), onClick = actions.back)
            Text(stringResource(R.string.add_music), style = MaterialTheme.typography.headlineSmall)
        }
        if (!allowed) {
            Message(
                stringResource(R.string.music_access),
                icon = R.drawable.ic_file_music,
                action = stringResource(R.string.allow),
                onAction = { request.launch(AUDIO) },
            )
            return@Column
        }
        val all = songs ?: return@Column Waiting()
        if (all.isEmpty()) return@Column Message(stringResource(R.string.music_none), icon = R.drawable.ic_file_music)
        SearchField(query, { query = it }, stringResource(R.string.music_search), Modifier.padding(horizontal = EDGE, vertical = 8.dp))
        Row(Modifier.padding(horizontal = EDGE), Arrangement.spacedBy(8.dp)) {
            FilterChip(!whole, { whole = false }, { Text(stringResource(R.string.songs)) }, shape = CircleShape)
            FilterChip(whole, { whole = true }, { Text(stringResource(R.string.folders)) }, shape = CircleShape)
        }
        val sought = plain(query.trim())
        val found = remember(all, sought) { if (sought.isEmpty()) all else all.filter { sought in it.words } }
        val folders = remember(all, sought) {
            all.groupBy(PhoneSong::folder)
                .filterKeys { sought in plain(it) }
                .mapValues { (_, inside) -> inside.map(PhoneSong::path).sorted() }
                .toSortedMap()
                .toList()
        }
        if (if (whole) folders.isEmpty() else found.isEmpty()) {
            Message(stringResource(R.string.search_nothing, query.trim()), Modifier.weight(1f))
        } else if (whole) {
            LazyColumn(Modifier.weight(1f).fillMaxWidth()) {
                items(folders, { it.first }) { (folder, paths) ->
                    val count = paths.count(picked::contains)
                    PickRow(
                        File(folder).name,
                        "${pluralStringResource(R.plurals.songs_in, paths.size, paths.size)} · ${shortened(folder)}",
                        when (count) {
                            0 -> ToggleableState.Off
                            paths.size -> ToggleableState.On
                            else -> ToggleableState.Indeterminate
                        },
                    ) { toggle(paths) }
                }
            }
        } else {
            LazyColumn(Modifier.weight(1f).fillMaxWidth(), list) {
                items(found, PhoneSong::path) { song ->
                    PickRow(song.title, song.artist.ifEmpty { File(song.path).name }, ToggleableState(song.path in picked)) {
                        toggle(listOf(song.path))
                    }
                }
            }
        }
        Button(
            ::add,
            Modifier.fillMaxWidth().padding(horizontal = EDGE, vertical = 10.dp).height(48.dp),
            enabled = picked.isNotEmpty(),
        ) {
            Text(
                when (picked.size) {
                    0 -> stringResource(R.string.add_none)
                    else -> pluralStringResource(R.plurals.add_songs, picked.size, picked.size)
                },
            )
        }
    }
}

/** A folder without the part every folder of the phone shares. */
private fun shortened(folder: String) = folder.removePrefix("/storage/emulated/0").trim('/').ifEmpty { "/" }

@Composable
private fun PickRow(title: String, detail: String, state: ToggleableState, onClick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .triStateToggleable(state, role = Role.Checkbox, onClick = onClick)
            .padding(horizontal = EDGE, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                detail,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.width(12.dp))
        TriStateCheckbox(state, null)
    }
}

/** What can be done with a local playlist as a whole. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PlaylistMenu(page: CollectionPage, onClose: () -> Unit, onArrange: () -> Unit) {
    val actions = LocalActions.current
    val failed = stringResource(R.string.failed_here)
    var renaming by rememberSaveable { mutableStateOf(false) }
    var deleting by rememberSaveable { mutableStateOf(false) }
    if (renaming) {
        var name by rememberSaveable { mutableStateOf(page.title) }
        AlertDialog(
            onDismissRequest = onClose,
            title = { Text(stringResource(R.string.rename)) },
            text = {
                OutlinedTextField(name, { name = it }, label = { Text(stringResource(R.string.playlist_name)) }, singleLine = true)
            },
            confirmButton = {
                TextButton(
                    {
                        onClose()
                        Fuka.scope.launch {
                            Fuka.asking({ actions.say(failed) }) { renameLocalPlaylist(page.id, name.trim()) } ?: return@launch
                            Fuka.edited()
                        }
                    },
                    enabled = name.isNotBlank(),
                ) { Text(stringResource(R.string.rename)) }
            },
            dismissButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
        )
        return
    }
    if (deleting) {
        AlertDialog(
            onDismissRequest = onClose,
            title = { Text(stringResource(R.string.delete_playlist)) },
            text = { Text(stringResource(R.string.delete_playlist_detail, page.title)) },
            confirmButton = {
                TextButton({
                    onClose()
                    Fuka.scope.launch {
                        Fuka.asking({ actions.say(failed) }) { deleteLocalPlaylist(page.id) } ?: return@launch
                        actions.back()
                        Fuka.edited()
                    }
                }) { Text(stringResource(R.string.delete)) }
            },
            dismissButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
        )
        return
    }
    ModalBottomSheet(onClose, sheetState = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded))) {
        Text(
            page.title,
            Modifier.padding(horizontal = EDGE).padding(bottom = 16.dp),
            style = MaterialTheme.typography.titleLarge,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        HorizontalDivider()
        Choice(R.drawable.ic_plus, stringResource(R.string.add_music)) {
            onClose()
            actions.go(Place.AddMusic(page.id))
        }
        if (page.songs.size > 1) {
            Choice(R.drawable.ic_grip_vertical, stringResource(R.string.arrange)) {
                onClose()
                onArrange()
            }
        }
        Choice(R.drawable.ic_pencil, stringResource(R.string.rename)) { renaming = true }
        Choice(R.drawable.ic_trash_2, stringResource(R.string.delete_playlist)) { deleting = true }
        Spacer(Modifier.height(16.dp))
    }
}

/** Keeps the moves of a playlist in the order they were made. */
private val moving = Mutex()

/** The songs of a local playlist to put in order or take out. */
@Composable
fun ArrangePage(page: CollectionPage, padding: PaddingValues, onDone: () -> Unit) {
    val actions = LocalActions.current
    val failed = stringResource(R.string.failed_here)
    var songs by remember(page) { mutableStateOf(page.songs) }
    val list = rememberLazyListState()
    val dragging = remember(list) { Dragging(list) }
    fun save(work: suspend uniffi.fuka_mobile.Core.() -> Unit) {
        Fuka.scope.launch {
            moving.withLock { Fuka.asking({ actions.say(failed) }, work) }
            Fuka.edited()
        }
    }
    val move = { from: Int, to: Int ->
        val seen = songs.mapNotNull { it.id }
        songs = songs.toMutableList().apply { add(to, removeAt(from)) }
        val wanted = songs.mapNotNull { it.id }
        save { reorderLocalPlaylist(page.id, seen, wanted) }
    }
    BackHandler(onBack = onDone)
    LazyColumn(Modifier.fillMaxSize(), list, padding) {
        item {
            Row(Modifier.padding(start = EDGE, end = 12.dp, top = 12.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(page.title, style = MaterialTheme.typography.headlineSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        stringResource(R.string.move),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                TextButton(onDone) { Text(stringResource(R.string.done)) }
            }
        }
        itemsIndexed(songs, { index, song -> song.id ?: index }) { index, song ->
            SongRow(song, {}, Modifier.movable(dragging, index, songs.lastIndex, move)) {
                GlyphButton(R.drawable.ic_x, stringResource(R.string.remove), tint = MaterialTheme.colorScheme.onSurfaceVariant) {
                    val id = song.id ?: return@GlyphButton
                    songs = songs - song
                    save { removeFromPlaylist(page.id, id) }
                }
                Grip(dragging, song.id ?: index, index, songs.lastIndex, move)
            }
        }
    }
}
