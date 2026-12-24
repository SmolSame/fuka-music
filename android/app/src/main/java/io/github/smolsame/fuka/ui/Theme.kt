package io.github.smolsame.fuka.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp

// The two palettes of the icon: the night sea in the dark, ink on paper in the light.
internal val Night = darkColorScheme(
    primary = Color(0xFF2BC4FF),
    onPrimary = Color(0xFF00131F),
    primaryContainer = Color(0xFF123247),
    onPrimaryContainer = Color(0xFFCBEEFF),
    secondary = Color(0xFF2BC4FF),
    secondaryContainer = Color(0xFF1B2532),
    onSecondaryContainer = Color(0xFFD9E6F2),
    background = Color(0xFF0B0E13),
    onBackground = Color(0xFFE8EDF2),
    surface = Color(0xFF0B0E13),
    onSurface = Color(0xFFE8EDF2),
    surfaceVariant = Color(0xFF1A212B),
    onSurfaceVariant = Color(0xFF9AA8B6),
    surfaceContainerLowest = Color(0xFF080A0E),
    surfaceContainerLow = Color(0xFF10151C),
    surfaceContainer = Color(0xFF141A22),
    surfaceContainerHigh = Color(0xFF1A212B),
    surfaceContainerHighest = Color(0xFF222B37),
    outline = Color(0xFF51606F),
    outlineVariant = Color(0xFF26303C),
)

internal val Paper = lightColorScheme(
    primary = Color(0xFF0068B8),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFD5EAFB),
    onPrimaryContainer = Color(0xFF00304F),
    secondary = Color(0xFF0068B8),
    secondaryContainer = Color(0xFFE1E8EF),
    onSecondaryContainer = Color(0xFF111418),
    background = Color(0xFFF6F8FA),
    onBackground = Color(0xFF111418),
    surface = Color(0xFFF6F8FA),
    onSurface = Color(0xFF111418),
    surfaceVariant = Color(0xFFE6EBF0),
    onSurfaceVariant = Color(0xFF52606D),
    surfaceContainerLowest = Color.White,
    surfaceContainerLow = Color(0xFFF0F3F6),
    surfaceContainer = Color(0xFFEAEEF2),
    surfaceContainerHigh = Color(0xFFE4E9EE),
    surfaceContainerHighest = Color(0xFFDDE3E9),
    outline = Color(0xFF7C8996),
    outlineVariant = Color(0xFFCFD7DF),
)

private val Type = Typography().run {
    fun TextStyle.tight() = copy(fontWeight = FontWeight.SemiBold, letterSpacing = (-0.02).em)
    copy(
        headlineLarge = headlineLarge.tight(),
        headlineMedium = headlineMedium.tight(),
        headlineSmall = headlineSmall.tight(),
        titleLarge = titleLarge.copy(fontSize = 20.sp).tight(),
        titleMedium = titleMedium.copy(letterSpacing = 0.sp),
        bodyLarge = bodyLarge.copy(letterSpacing = 0.sp),
        // the theme's own is in sp, and text that moves between the two units crashes
        bodyMedium = bodyMedium.copy(letterSpacing = 0.sp),
    )
}

/** The paint of the water: the cover's colour where there is one, or the theme's own. */
@Composable
fun wavePaint(): Brush {
    val skin = LocalSkin.current
    val accent = LocalAccent.current ?: return skin.water
    val shown by animateColorAsState(accent, tween(700), label = "water")
    return SolidColor(shown)
}

@Composable
fun FukaTheme(content: @Composable () -> Unit) {
    val skin = Skins.current()
    MaterialTheme(colorScheme = skin.colors, typography = Type) {
        CompositionLocalProvider(LocalSkin provides skin, content = content)
    }
}
