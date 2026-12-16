package io.github.smolsame.fuka.play

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Handler
import android.os.Looper
import androidx.core.content.ContextCompat
import io.github.smolsame.fuka.Fuka

/**
 * Shares the speaker with the rest of the phone: asks for it before playing, pauses for a call,
 * turns down under a notification, and pauses when the headphones come out.
 */
class AudioGuard(private val context: Context) {
    private val manager = context.getSystemService(AudioManager::class.java)
    private var held = false

    /** Whether something else interrupted the music, which then goes on by itself after it. */
    private var interrupted = false

    private val request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(
            AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build(),
        )
        .setWillPauseWhenDucked(false)
        .setOnAudioFocusChangeListener(::changed, Handler(Looper.getMainLooper()))
        .build()

    private val unplugged = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) Fuka.pause()
        }
    }

    /** Takes the speaker, and answers whether the phone let it. */
    fun acquire(): Boolean {
        interrupted = false
        if (held) return true
        held = manager.requestAudioFocus(request) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
        if (held) {
            Fuka.core.setGain(1f)
            ContextCompat.registerReceiver(
                context,
                unplugged,
                IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY),
                ContextCompat.RECEIVER_NOT_EXPORTED,
            )
        }
        return held
    }

    fun release() {
        interrupted = false
        if (!held) return
        held = false
        manager.abandonAudioFocusRequest(request)
        context.unregisterReceiver(unplugged)
    }

    private fun changed(change: Int) {
        when (change) {
            AudioManager.AUDIOFOCUS_GAIN -> {
                Fuka.core.setGain(1f)
                if (interrupted) {
                    interrupted = false
                    Fuka.core.resume()
                }
            }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> Fuka.core.setGain(DUCKED)
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                interrupted = Fuka.playing.value?.active == true
                Fuka.core.pause()
            }
            AudioManager.AUDIOFOCUS_LOSS -> Fuka.pause()
        }
    }

    private companion object {
        const val DUCKED = 0.25f
    }
}
