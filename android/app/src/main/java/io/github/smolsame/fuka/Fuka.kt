package io.github.smolsame.fuka

import android.content.Context
import android.os.SystemClock
import io.github.smolsame.fuka.core.Native
import io.github.smolsame.fuka.core.TokenPage
import io.github.smolsame.fuka.play.AudioGuard
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import uniffi.fuka_mobile.Account
import uniffi.fuka_mobile.Core
import uniffi.fuka_mobile.Failure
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
        val position = if (sounding) known + SystemClock.elapsedRealtime() - at else known
        return if (length > 0) position.coerceIn(0, length) else position
    }
}

/** A song that would not play. [stopped] says playback gave up with it. */
data class Trouble(val title: String, val stopped: Boolean)

/** The core and what it says, for every screen and the playback service alike. */
object Fuka {
    lateinit var core: Core
        private set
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

    fun start(context: Context) {
        Native.attach(context)
        core = Core(context.filesDir.path, context.cacheDir.path, Ears)
        audio = AudioGuard(context)
        tokens = TokenPage(context)
        _playing.value = Playing(core.now())
        _queue.value = core.queue()
        restore()
    }

    fun restore() {
        _session.value = Session.Starting
        scope.launch {
            _session.value = try {
                core.restore()?.let(Session::In) ?: Session.Out()
            } catch (_: Failure.Offline) {
                Session.Unreachable
            } catch (_: Failure) {
                Session.Out()
            }
        }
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
        core.signOut()
        _home.value = emptyList()
        _session.value = Session.Out()
    }

    fun play(songs: List<Song>, index: Int, from: String? = null) {
        if (audio.acquire()) core.play(songs, index.toUInt(), from)
    }

    fun jumpTo(uid: String) {
        if (audio.acquire()) core.jumpTo(uid)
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

    /** Hears the core from its own threads. */
    private object Ears : Listener {
        override fun onNow(now: Now) {
            _playing.value = Playing(now)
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
