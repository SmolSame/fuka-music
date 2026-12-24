package io.github.smolsame.fuka.ui

import android.annotation.SuppressLint
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import android.text.format.Formatter
import android.util.Log
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.smolsame.fuka.BuildConfig
import io.github.smolsame.fuka.Fuka
import io.github.smolsame.fuka.R
import io.github.smolsame.fuka.Session
import io.github.smolsame.fuka.widget.PlayerWidget
import io.github.smolsame.fuka.work.Errand
import io.github.smolsame.fuka.work.Updates
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.fuka_mobile.Quality
import kotlin.math.roundToInt

/** The longest fade the slider offers, the same as on the desktop. */
private const val LONGEST_FADE = 10

@Composable
fun SettingsPage(padding: PaddingValues) {
    val actions = LocalActions.current
    val context = LocalContext.current
    val session by Fuka.session.collectAsStateWithLifecycle()
    val alone by Fuka.alone.collectAsStateWithLifecycle()
    var settings by remember { mutableStateOf(Fuka.core.settings()) }
    fun change(to: uniffi.fuka_mobile.Settings) {
        settings = to
        Fuka.core.setSettings(to)
    }
    var limited by remember { mutableStateOf(false) }
    LifecycleResumeEffect(Unit) {
        limited = !context.getSystemService(PowerManager::class.java)
            .isIgnoringBatteryOptimizations(context.packageName)
        onPauseOrDispose {}
    }

    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(padding),
    ) {
        Row(Modifier.padding(horizontal = 8.dp)) {
            GlyphButton(R.drawable.ic_chevron_left, stringResource(R.string.back), onClick = actions.back)
        }
        Text(
            stringResource(R.string.settings),
            Modifier.padding(horizontal = EDGE),
            style = MaterialTheme.typography.headlineLarge,
        )

        SectionTitle(stringResource(R.string.appearance))
        val skin by Skins.picked.collectAsStateWithLifecycle()
        Line(stringResource(R.string.theme), skin?.name ?: stringResource(R.string.theme_system)) {
            actions.go(Place.Themes)
        }
        val glass by Glasses.look.collectAsStateWithLifecycle()
        Line(stringResource(R.string.glass), stringResource(if (glass.on) R.string.glass_is_on else R.string.glass_is_off)) {
            actions.go(Place.GlassLook)
        }

        SectionTitle(stringResource(R.string.playback))
        Toggle(R.string.autoplay, R.string.autoplay_detail, settings.autoplay) {
            change(settings.copy(autoplay = it))
        }
        Toggle(R.string.normalisation, R.string.normalisation_detail, settings.normalisation) {
            change(settings.copy(normalisation = it))
        }
        Line(stringResource(R.string.blocked), stringResource(R.string.blocked_detail)) {
            actions.go(Place.Blocked)
        }
        Fade(settings.crossfadeSeconds.toInt()) { change(settings.copy(crossfadeSeconds = it.toUInt())) }
        if (limited) {
            Line(stringResource(R.string.battery), stringResource(R.string.battery_detail)) {
                askForBattery(context)
            }
        }
        if (Build.MANUFACTURER.equals("xiaomi", ignoreCase = true)) {
            Line(stringResource(R.string.autostart), stringResource(R.string.autostart_detail)) {
                openAutostart(context)
            }
        }

        SectionTitle(stringResource(R.string.quality))
        QualityLine(R.string.quality_wifi, settings.wifiQuality) { change(settings.copy(wifiQuality = it)) }
        QualityLine(R.string.quality_metered, settings.meteredQuality) { change(settings.copy(meteredQuality = it)) }

        SectionTitle(stringResource(R.string.downloads))
        Toggle(R.string.wifi_only, R.string.wifi_only_detail, settings.downloadOnWifiOnly) {
            change(settings.copy(downloadOnWifiOnly = it))
            Errand.Downloads.reschedule(context)
        }
        val downloads by Fuka.downloads.collectAsStateWithLifecycle()
        val bytes by produceState<Long?>(null, downloads) {
            value = withContext(Dispatchers.IO) { Fuka.core.downloadedBytes().toLong() }
        }
        Words(
            stringResource(R.string.downloads_size),
            bytes?.let { Formatter.formatShortFileSize(context, it) }.orEmpty(),
            Modifier.padding(horizontal = EDGE, vertical = 12.dp),
        )

        val widgets = AppWidgetManager.getInstance(context)
        if (widgets?.isRequestPinAppWidgetSupported == true) {
            Line(stringResource(R.string.widget_add), stringResource(R.string.widget_detail)) {
                widgets.requestPinAppWidget(ComponentName(context, PlayerWidget::class.java), null, null)
            }
        }

        SectionTitle(stringResource(R.string.account))
        (session as? Session.In)?.profile?.let { profile ->
            Line(
                if (profile.guest) stringResource(R.string.guest) else profile.name,
                stringResource(if (profile.guest) R.string.sign_in else R.string.sign_out),
                Fuka::signOut,
            )
        }
        if (alone) Line(stringResource(R.string.alone), stringResource(R.string.sign_in), Fuka::signOut)

        SectionTitle(stringResource(R.string.about))
        Text(
            stringResource(R.string.about_detail, BuildConfig.VERSION_NAME),
            Modifier.padding(horizontal = EDGE),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Toggle(R.string.updates, R.string.updates_detail, settings.checkUpdates) {
            change(settings.copy(checkUpdates = it))
        }
        val resources = LocalResources.current
        Line(stringResource(R.string.update_now), BuildConfig.VERSION_NAME) {
            Fuka.scope.launch {
                val found = Updates.ask(context.applicationContext)
                actions.say(
                    when {
                        found.isFailure -> resources.getString(R.string.update_failed)
                        else -> found.getOrNull()?.let { resources.getString(R.string.update_found, it.version) }
                            ?: resources.getString(R.string.update_none)
                    },
                )
            }
        }
        UpdateCard()
        var news by remember { mutableStateOf(false) }
        Line(stringResource(R.string.news), stringResource(R.string.news_detail)) { news = true }
        if (news) WhatsNew { news = false }
        Line(stringResource(R.string.source), "github.com/SmolSame/fuka-music") {
            openPage(context, "https://github.com/SmolSame/fuka-music")
        }
        Spacer(Modifier.height(24.dp))
    }
}

/** Opens a page in the browser, when the phone has one. */
fun openPage(context: Context, page: String) {
    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(page))) }
        .onFailure { Log.w("fuka", "settings: there is no browser: $it") }
}

private fun name(quality: Quality) = when (quality) {
    Quality.HIGH -> R.string.quality_high
    Quality.NORMAL -> R.string.quality_normal
    Quality.LOW -> R.string.quality_low
}

private fun detail(quality: Quality) = when (quality) {
    Quality.HIGH -> R.string.quality_high_detail
    Quality.NORMAL -> R.string.quality_normal_detail
    Quality.LOW -> R.string.quality_low_detail
}

@Composable
private fun QualityLine(title: Int, quality: Quality, onChange: (Quality) -> Unit) {
    var choosing by remember { mutableStateOf(false) }
    Line(stringResource(title), stringResource(name(quality))) { choosing = true }
    if (!choosing) return
    AlertDialog(
        onDismissRequest = { choosing = false },
        title = { Text(stringResource(title)) },
        text = {
            Column {
                Quality.entries.forEach { entry ->
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .selectable(entry == quality, role = Role.RadioButton) {
                                onChange(entry)
                                choosing = false
                            }
                            .padding(vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(entry == quality, null)
                        Spacer(Modifier.width(14.dp))
                        Words(stringResource(name(entry)), stringResource(detail(entry)), Modifier.weight(1f))
                    }
                }
            }
        },
        confirmButton = { TextButton({ choosing = false }) { Text(stringResource(R.string.close)) } },
    )
}

@Composable
fun Toggle(title: Int, detail: Int, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .toggleable(on, role = Role.Switch, onValueChange = onChange)
            .padding(horizontal = EDGE, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Words(stringResource(title), stringResource(detail), Modifier.weight(1f))
        Spacer(Modifier.width(16.dp))
        Switch(on, null)
    }
}

@Composable
private fun Line(title: String, detail: String, onClick: () -> Unit) {
    Words(
        title,
        detail,
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = EDGE, vertical = 12.dp),
    )
}

@Composable
private fun Words(title: String, detail: String, modifier: Modifier) {
    Column(modifier) {
        Text(title, style = MaterialTheme.typography.bodyLarge)
        Text(detail, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun Fade(seconds: Int, onChange: (Int) -> Unit) {
    var held by remember(seconds) { mutableStateOf(seconds.toFloat()) }
    val shown = held.roundToInt()
    val title = stringResource(R.string.crossfade)
    val length = if (shown == 0) stringResource(R.string.crossfade_off) else pluralStringResource(R.plurals.seconds, shown, shown)
    Column(Modifier.padding(horizontal = EDGE, vertical = 12.dp)) {
        Row {
            Text(title, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
            Text(length, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Slider(
            held,
            { held = it },
            Modifier.semantics {
                contentDescription = title
                stateDescription = length
            },
            valueRange = 0f..LONGEST_FADE.toFloat(),
            steps = LONGEST_FADE - 1,
            onValueChangeFinished = { onChange(held.roundToInt()) },
        )
    }
}

/** Opens the list where Android lets an app off its battery limits. */
@SuppressLint("BatteryLife")
private fun askForBattery(context: Context) {
    runCatching { context.startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)) }
        .onFailure { openDetails(context) }
}

/** Opens Xiaomi's own list of apps that may start by themselves, or the app's page without one. */
private fun openAutostart(context: Context) {
    val list = Intent().setComponent(
        ComponentName("com.miui.securitycenter", "com.miui.permcenter.autostart.AutoStartManagementActivity"),
    )
    runCatching { context.startActivity(list) }.onFailure { openDetails(context) }
}

private fun openDetails(context: Context) {
    context.startActivity(
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)),
    )
}
