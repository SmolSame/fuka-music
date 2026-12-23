package io.github.smolsame.fuka.play

import android.app.PendingIntent
import android.content.Intent
import android.net.wifi.WifiManager
import android.os.PowerManager
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.CacheBitmapLoader
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.MainActivity
import io.github.smolsame.fuka.R
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/** Keeps the music going with the app closed, behind the notification with its controls. */
@OptIn(UnstableApi::class)
class PlaybackService : MediaSessionService() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var session: MediaSession? = null

    // The sound is made by native code, which Android does not know to stay awake for.
    private val awake by lazy {
        getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "fuka:playback")
            .apply { setReferenceCounted(false) }
    }
    private val online by lazy {
        applicationContext.getSystemService(WifiManager::class.java)
            .createWifiLock(WifiManager.WIFI_MODE_FULL_LOW_LATENCY, "fuka:playback")
            .apply { setReferenceCounted(false) }
    }

    override fun onCreate() {
        super.onCreate()
        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        setMediaNotificationProvider(
            DefaultMediaNotificationProvider.Builder(this).build().apply {
                setSmallIcon(R.drawable.ic_fuka)
            },
        )
        session = MediaSession.Builder(this, CorePlayer(scope))
            .setSessionActivity(open)
            .setBitmapLoader(CacheBitmapLoader(CoverLoader(this, scope)))
            .build()
        scope.launch {
            Fuka.playing.map { it?.active == true }.distinctUntilChanged().collect(::stayAwake)
        }
    }

    private fun stayAwake(playing: Boolean) {
        if (playing) {
            awake.acquire(LONGEST)
            online.acquire()
        } else {
            if (awake.isHeld) awake.release()
            if (online.isHeld) online.release()
        }
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo) = session

    /** Swiping the app away stops the service only when nothing plays. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        if (Fuka.playing.value?.active != true) stopSelf()
    }

    override fun onDestroy() {
        stayAwake(false)
        scope.cancel()
        session?.run {
            player.release()
            release()
        }
        session = null
        super.onDestroy()
    }

    private companion object {
        /** The longest the phone is kept awake without a pause in between. */
        const val LONGEST = 12 * 60 * 60 * 1000L
    }
}
