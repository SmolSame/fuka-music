package io.github.smolsame.fuka.ui

import android.content.Context
import android.content.res.Configuration
import android.content.res.Resources
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow

/** A theme of the app. The ones beside Fuka's own two take their colours from the desktop's files. */
class Skin(val id: String, val name: String, val colors: ColorScheme, val water: Brush = SolidColor(colors.primary)) {
    val dark = colors.background.luminance() < 0.5f
}

/** The other colours a theme needs, from the six that tell it apart. */
private fun skin(id: String, name: String, ground: Long, ink: Long, soft: Long, bars: Long, surface: Long, primary: Long): Skin {
    val back = Color(ground)
    val front = Color(ink)
    val quiet = Color(soft)
    val low = Color(bars)
    val high = Color(surface)
    val lead = Color(primary)
    val dark = back.luminance() < 0.5f
    val highest = lerp(high, front, 0.07f)
    val well = lerp(high, lead, if (dark) 0.22f else 0.16f)
    val onLead = if (dark) lerp(back, Color.Black, 0.5f) else Color.White
    val base = if (dark) darkColorScheme() else lightColorScheme()
    return Skin(
        id,
        name,
        base.copy(
            primary = lead,
            onPrimary = onLead,
            primaryContainer = well,
            onPrimaryContainer = front,
            secondary = lead,
            onSecondary = onLead,
            secondaryContainer = well,
            onSecondaryContainer = front,
            tertiary = lead,
            onTertiary = onLead,
            background = back,
            onBackground = front,
            surface = back,
            onSurface = front,
            surfaceVariant = high,
            onSurfaceVariant = quiet,
            surfaceTint = lead,
            inverseSurface = front,
            inverseOnSurface = back,
            inversePrimary = lerp(lead, back, 0.4f),
            surfaceBright = highest,
            surfaceDim = low,
            surfaceContainerLowest = low,
            surfaceContainerLow = low,
            surfaceContainer = lerp(back, high, 0.6f),
            surfaceContainerHigh = high,
            surfaceContainerHighest = highest,
            outline = lerp(quiet, back, 0.4f),
            outlineVariant = lerp(high, front, 0.1f),
        ),
    )
}

/** Which theme the app wears, kept over restarts. */
object Skins {
    private val night = Skin(
        "fuka-night",
        "Fuka Night",
        Night,
        Brush.verticalGradient(listOf(Color(0xFF2BE4FF), Color(0xFF1C8DFF))),
    )
    private val day = Skin("fuka-day", "Fuka Day", Paper, SolidColor(Color(0xFF111418)))

    val all = listOf(
        night,
        day,
        skin("catppuccin-latte", "Catppuccin Latte", 0xFFEFF1F5, 0xFF484B64, 0xFF53556D, 0xFFE6E9EF, 0xFFDCE0E8, 0xFF8839EF),
        skin("catppuccin-mocha", "Catppuccin Mocha", 0xFF1E1E2E, 0xFFCDD6F4, 0xFFB4BBD6, 0xFF181825, 0xFF313244, 0xFFCBA6F7),
        skin("dracula", "Dracula", 0xFF282A36, 0xFFF8F8F2, 0xFFB4BCCF, 0xFF21222C, 0xFF343746, 0xFFBD93F9),
        skin("nord", "Nord", 0xFF2E3440, 0xFFEDF0F5, 0xFFCBD0D8, 0xFF272C36, 0xFF3B4252, 0xFF88C0D0),
        skin("gruvbox-dark", "Gruvbox Dark", 0xFF282828, 0xFFEBDBB2, 0xFFC0B197, 0xFF1D2021, 0xFF3C3836, 0xFFFE8019),
        skin("rose-pine-dawn", "Rosé Pine Dawn", 0xFFFAF4ED, 0xFF514C71, 0xFF5D5976, 0xFFF2E9E1, 0xFFEADFD5, 0xFF82699E),
        skin("rose-pine-moon", "Rosé Pine Moon", 0xFF232136, 0xFFEEEDF9, 0xFFC4C2D3, 0xFF1F1D30, 0xFF393552, 0xFFC4A7E7),
        skin("solarized-light", "Solarized Light", 0xFFFDF6E3, 0xFF405055, 0xFF4B5B60, 0xFFEEE8D5, 0xFFE4DCC3, 0xFF2076B2),
    )

    /** The theme that was picked, or `null` to go by the phone's light and dark. */
    private val _picked = MutableStateFlow<Skin?>(null)
    val picked = _picked.asStateFlow()

    private fun kept(context: Context) = context.getSharedPreferences("look", Context.MODE_PRIVATE)

    fun load(context: Context) {
        val id = kept(context).getString("skin", null)
        _picked.value = all.find { it.id == id }
    }

    fun pick(context: Context, skin: Skin?) {
        _picked.value = skin
        kept(context).edit().putString("skin", skin?.id).apply()
    }

    fun own(dark: Boolean) = if (dark) night else day

    /** Whether that is a dark one, for whoever asks from outside the drawing. */
    fun dark(resources: Resources): Boolean {
        val night = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
        return _picked.value?.dark ?: (night == Configuration.UI_MODE_NIGHT_YES)
    }

    /** The theme to draw in now. */
    @Composable
    fun current(): Skin {
        val picked by picked.collectAsState()
        return picked ?: own(isSystemInDarkTheme())
    }
}

/** The theme around a page. */
val LocalSkin = staticCompositionLocalOf<Skin> { error("no theme around this page") }
