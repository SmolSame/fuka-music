package io.github.smolsame.fuka.play

import android.os.SystemClock
import io.github.smolsame.fuka.Fuka
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** Pauses the music after a while, turning it down over the last seconds. */
object SleepTimer {
    private const val FADE = 10_000L
    private const val STEP = 200L

    /** When it pauses, on the clock of [SystemClock.elapsedRealtime], or `null` while it is off. */
    private val _end = MutableStateFlow<Long?>(null)
    val end = _end.asStateFlow()
    private var counting: Job? = null

    fun start(minutes: Int) {
        cancel()
        val end = SystemClock.elapsedRealtime() + minutes * 60_000L
        _end.value = end
        counting = Fuka.scope.launch {
            delay(end - SystemClock.elapsedRealtime() - FADE)
            while (true) {
                val left = end - SystemClock.elapsedRealtime()
                if (left <= 0) break
                Fuka.core.setGain(left.toFloat() / FADE)
                delay(STEP)
            }
            _end.value = null
            Fuka.pause()
        }
    }

    /** Stops once the song that plays now is over. */
    fun afterThisSong() {
        cancel()
        Fuka.core.stopAfterThis(true)
    }

    fun cancel() {
        counting?.cancel()
        counting = null
        // it may have been turning the music down already
        if (_end.value != null) Fuka.core.setGain(1f)
        _end.value = null
        if (Fuka.playing.value?.now?.last == true) Fuka.core.stopAfterThis(false)
    }
}
