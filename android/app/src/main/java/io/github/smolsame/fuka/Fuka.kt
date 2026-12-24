package io.github.smolsame.fuka

import android.content.Context
import android.os.SystemClock
import androidx.core.content.edit
import io.github.smolsame.fuka.core.Native
import io.github.smolsame.fuka.core.TokenPage
import io.github.smolsame.fuka.play.AudioGuard
import io.github.smolsame.fuka.play.SleepTimer
import io.github.smolsame.fuka.ui.Glasses
import io.github.smolsame.fuka.ui.Skins
import io.github.smolsame.fuka.widget.PlayerWidget
import io.github.smolsame.fuka.work.Errand
import io.github.smolsame.fuka.work.Network
import io.github.smolsame.fuka.work.Updates
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import uniffi.fuka_mobile.Account
import uniffi.fuka_mobile.CardKind
import uniffi.fuka_mobile.CollectionPage
import uniffi.fuka_mobile.Core
import uniffi.fuka_mobile.DownloadsPage
import uniffi.fuka_mobile.Failure
import uniffi.fuka_mobile.ImportOutcome
import uniffi.fuka_mobile.Listener
import uniffi.fuka_mobile.Now
import uniffi.fuka_mobile.Phase
import uniffi.fuka_mobile.Profile
import uniffi.fuka_mobile.QueueRow
import uniffi.fuka_mobile.Shelf
import uniffi.fuka_mobile.Song

/** Who is using the app. */
sealed interface Session {
    /** The stored sign-in is being tried. */
    data object Starting : Session

    /** Nobody is signed in. [failed] says a sign-in was just tried in vain. */
    data class Out(val failed: Boolean = false) : Session

    /** The stored sign-in could not be tried, since there is no network. */
    data object Unreachable : Session

    /** YouTube is out of reach or not wanted, but there is music on the phone to play. */
    data object Offline : Session

    data class In(val profile: Profile) : Session
}

/** What plays, and when the core said so, which the position runs on from. */
data class Playing(val now: Now, val at: Long = SystemClock.elapsedRealtime()) {
    val sounding get() = now.phase == Phase.PLAYING

    /** Whether the play button should offer to pause. */
    val active get() = sounding || now.phase == Phase.LOADING

    fun position(): Long {
        val known = now.positionMs.toLong()
        val length = now.durationMs.toLong()
        val position = if (sounding) known + (SystemClock.elapsedRealtime() - at) * now.speed.toLong() / 100 else known
        return if (length > 0) position.coerceIn(0, length) else position
    }
}

/** A song that would not play. [stopped] says playback gave up with it. */
data class Trouble(val title: String, val stopped: Boolean)

/** What a Spotify import came to. [outcome] is `null` when the network failed it. */
data class Imported(val outcome: ImportOutcome?)

/** How long a sign-in may take before the downloads open without it. */
private const val PATIENCE = 6_000L

/** Where the wish to stay with the music on the phone is kept. */
private const val ALONE = "alone"

/** The core and what it says, for every screen and the playback service alike. */
object Fuka {
    lateinit var core: Core
        private set
    private lateinit var app: Context
    private lateinit var audio: AudioGuard
    private lateinit var tokens: TokenPage

    /** Lives as long as the process, for work that outlives the screen that began it. */
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    private val _session = MutableStateFlow<Session>(Session.Starting)
    val session = _session.asStateFlow()
    private val _playing = MutableStateFlow<Playing?>(null)
    val playing = _playing.asStateFlow()
    private val _queue = MutableStateFlow<List<QueueRow>>(emptyList())
    val queue = _queue.asStateFlow()
    private val _home = MutableStateFlow<List<Shelf>>(emptyList())
    val home = _home.asStateFlow()

    /** The accounts a sign-in under way asks to pick from. */
    private val _accounts = MutableStateFlow<List<Account>>(emptyList())
    val accounts = _accounts.asStateFlow()
    private val _trouble =
        MutableSharedFlow<Trouble>(extraBufferCapacity = 4, onBufferOverflow = BufferOverflow.DROP_OLDEST)
    val trouble = _trouble.asSharedFlow()
    private val _downloads = MutableStateFlow(DownloadsPage(emptyList(), emptyList()))
    val downloads = _downloads.asStateFlow()
    private val _importing = MutableStateFlow(false)
    val importing = _importing.asStateFlow()

    /** What the last Spotify import came to, until the listener has read it. */
    private val _imported = MutableStateFlow<Imported?>(null)
    val imported = _imported.asStateFlow()

    /** Counts the edits to playlists, for the pages that show them to ask again. */
    private val _edits = MutableStateFlow(0)
    val edits = _edits.asStateFlow()

    /** Whether the listener wants the music on the phone alone, without signing in. */
    private val _alone = MutableStateFlow(false)
    val alone = _alone.asStateFlow()

    /** Whether the app is on screen. */
    var visible = false

    fun start(context: Context) {
        app = context
        Skins.load(context)
        Glasses.load(context)
        Native.attach(context)
        core = Core(context.filesDir.path, context.cacheDir.path, Ears)
        audio = AudioGuard(context)
        tokens = TokenPage(context)
        _playing.value = Playing(core.now())
        _queue.value = core.queue()
        _downloads.value = core.downloads()
        _alone.value = kept().getBoolean(ALONE, false)
        Network.watch(context)
        restore()
        Updates.look(context)
        PlayerWidget.follow(context)
    }

    /** Signs back in, or opens the downloads alone when YouTube cannot be reached. */
    fun restore() {
        // what is on the phone goes on playing while this tries in the background
        if (_session.value != Session.Offline) _session.value = Session.Starting
        scope.launch {
            val waiting = launch {
                delay(PATIENCE)
                goOffline()
            }
            val session = try {
                core.restore()?.let(Session::In) ?: Session.Out()
            } catch (_: Failure.Offline) {
                null
            } catch (_: Failure) {
                Session.Out()
            }
            waiting.cancel()
            when {
                session is Session.Out && _alone.value -> openFiles()
                session != null -> _session.value = session
                !goOffline() -> _session.value = Session.Unreachable
            }
        }
    }

    /** Opens what is on the phone without YouTube. Answers whether there is anything to open. */
    private suspend fun goOffline(): Boolean {
        if (_session.value == Session.Offline) return true
        val files = asking { localPlaylists() }.orEmpty().isNotEmpty()
        if (_downloads.value.songs.isEmpty() && !files) return false
        if (!core.openOffline()) return false
        _session.value = Session.Offline
        return true
    }

    /** Opens the app for the music on the phone alone, now and each time it starts. */
    fun stayAlone() {
        wantAlone(true)
        openFiles()
    }

    /** Opens what is on the phone for now, while YouTube cannot be reached. */
    fun openPhone() {
        if (!core.openOffline()) core.openFiles()
        _session.value = Session.Offline
    }

    private fun openFiles() {
        // a song that plays already goes on
        if (_session.value == Session.Offline) return
        core.openFiles()
        _session.value = Session.Offline
    }

    private fun wantAlone(on: Boolean) {
        _alone.value = on
        kept().edit { putBoolean(ALONE, on) }
    }

    private fun kept() = app.getSharedPreferences("session", Context.MODE_PRIVATE)

    /** Says a playlist was made, changed or deleted. */
    fun edited() = _edits.update { it + 1 }

    /** Takes up what the lack of a network stopped, now that there is one. */
    fun reconnected() {
        if (_session.value == Session.Offline || _session.value == Session.Unreachable) restore()
    }

    fun download(songs: List<Song>) {
        core.download(songs)
        Errand.Downloads.run(app)
    }

    fun download(page: CollectionPage, kind: CardKind) {
        core.downloadSet(page, kind)
        Errand.Downloads.run(app)
    }

    /** Brings playlists over from Spotify, from a link or a file's path. It takes minutes. */
    fun importSpotify(source: String) {
        if (_importing.value) return
        _importing.value = true
        scope.launch {
            val outcome = asking { importSpotify(source, app.getString(R.string.import_liked)) }
            _importing.value = false
            if (outcome !is ImportOutcome.Cancelled) _imported.value = Imported(outcome)
            edited()
        }
        Errand.Import.run(app)
    }

    fun importRead() {
        _imported.value = null
    }

    /** Signs in with the cookies of the web view, or as a guest without any. */
    fun signIn(cookies: String?) {
        _session.value = Session.Starting
        scope.launch {
            _session.value = try {
                Session.In(cookies?.let { core.signIn(it) } ?: core.signInAsGuest())
            } catch (_: Failure) {
                Session.Out(failed = true)
            } finally {
                _accounts.value = emptyList()
            }
        }
    }

    fun pickAccount(id: String?) {
        _accounts.value = emptyList()
        core.pickAccount(id)
    }

    fun signOut() {
        audio.release()
        SleepTimer.cancel()
        core.signOut()
        wantAlone(false)
        _home.value = emptyList()
        _session.value = Session.Out()
    }

    /** Plays a whole collection, from the top or shuffled. */
    fun open(songs: List<Song>, shuffle: Boolean, from: String) {
        if (audio.acquire()) core.open(songs, shuffle, from)
    }

    fun play(songs: List<Song>, index: Int, from: String? = null) {
        if (audio.acquire()) core.play(songs, index.toUInt(), from)
    }

    fun jumpTo(uid: String) {
        if (audio.acquire()) core.jumpTo(uid)
    }

    /** Queues songs, which plays them when nothing is there to play after. */
    fun enqueue(songs: List<Song>, next: Boolean) {
        val work = { core.enqueue(songs, next) }
        // another app's music goes on unless this starts some
        if (_playing.value?.now?.song == null) moving(work) else work()
    }

    fun next() = moving(core::next)

    fun previous() = moving(core::previous)

    /** Runs what may start the music, holding the speaker only if it did. */
    private fun moving(work: () -> Unit) {
        if (!audio.acquire()) return
        work()
        val phase = core.now().phase
        if (phase != Phase.PLAYING && phase != Phase.LOADING) audio.release()
    }

    fun resume() {
        if (audio.acquire()) core.resume()
    }

    fun pause() {
        core.pause()
        audio.release()
    }

    fun toggle() {
        if (_playing.value?.active == true) pause() else resume()
    }

    /** Runs [work] and answers its result, or `null` with the failure handed to [onFailure]. */
    suspend fun <T> asking(onFailure: (Failure) -> Unit = {}, work: suspend Core.() -> T): T? =
        try {
            core.work()
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (failure: Failure) {
            onFailure(failure)
            null
        }

    /** Hands the speaker back once the core stopped by itself, as at the end of a last song. */
    private fun hushed(now: Now) {
        val was = _playing.value ?: return
        if (was.now.last && !now.last && now.phase == Phase.PAUSED) scope.launch { audio.release() }
    }

    /** Hears the core from its own threads. */
    private object Ears : Listener {
        override fun onNow(now: Now) {
            hushed(now)
            _playing.value = Playing(now)
        }

        override fun onDownloads() {
            scope.launch(Dispatchers.Default) {
                val page = core.downloads()
                _downloads.update { page }
            }
        }

        override fun onQueue() {
            scope.launch(Dispatchers.Default) {
                val rows = core.queue()
                _queue.update { rows }
            }
        }

        override fun onTrouble(title: String, stopped: Boolean) {
            _trouble.tryEmit(Trouble(title, stopped))
        }

        override fun onTokenWanted(binding: String) {
            scope.launch(Dispatchers.Main) { tokens.mint(binding) }
        }

        override fun onHome(shelves: List<Shelf>) {
            _home.value = shelves
        }

        override fun onAccounts(accounts: List<Account>) {
            _accounts.value = accounts
        }
    }
}
