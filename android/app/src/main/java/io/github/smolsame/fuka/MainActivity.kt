package io.github.smolsame.fuka

import android.Manifest
import android.content.ComponentName
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.Surface
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import io.github.smolsame.fuka.play.PlaybackService
import io.github.smolsame.fuka.ui.FukaTheme
import io.github.smolsame.fuka.ui.LocalSkin
import io.github.smolsame.fuka.ui.Shell
import io.github.smolsame.fuka.ui.SignIn
import io.github.smolsame.fuka.ui.Skins

class MainActivity : ComponentActivity() {
    // Holding a controller is what keeps the playback service up while the app is on screen.
    private var controller: ListenableFuture<MediaController>? = null

    private val notify = registerForActivityResult(ActivityResultContracts.RequestPermission()) {}

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        dressBars()
        setContent {
            FukaTheme {
                val skin = LocalSkin.current
                LaunchedEffect(skin) {
                    dressBars()
                    window.setBackgroundDrawable(ColorDrawable(skin.colors.background.toArgb()))
                }
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    val session by Fuka.session.collectAsStateWithLifecycle()
                    when (session) {
                        is Session.In, Session.Offline -> Shell()
                        else -> SignIn(session)
                    }
                }
            }
        }
        // the controls in the notification need this from Android 13 on
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            notify.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    /**
     * Has the clock and the battery drawn to read on the theme, whatever the phone's is. The first
     * style given is the one that comes back each time the screen turns, so it looks the theme up.
     */
    private fun dressBars() {
        val bars = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT, Skins::dark)
        enableEdgeToEdge(bars, bars)
    }

    override fun onStart() {
        super.onStart()
        Fuka.visible = true
        val token = SessionToken(this, ComponentName(this, PlaybackService::class.java))
        controller = MediaController.Builder(this, token).buildAsync()
    }

    override fun onStop() {
        Fuka.visible = false
        controller?.let(MediaController::releaseFuture)
        controller = null
        super.onStop()
    }
}
