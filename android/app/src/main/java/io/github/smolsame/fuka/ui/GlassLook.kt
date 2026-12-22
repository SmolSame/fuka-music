package io.github.smolsame.fuka.ui

import android.content.Context
import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.graphics.Color
import androidx.core.content.edit
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow

/** Where liquid glass takes its colour from. */
enum class GlassTint(val color: Color? = null) {
    Cover,
    Clear,
    Blue(Color(0xFF3D8BFF)),
    Pink(Color(0xFFFF5FA2)),
    Orange(Color(0xFFFF9A3D)),
    Violet(Color(0xFF9B7BFF)),
}

/**
 * What liquid glass is made of, with the same measures and levels as on the desktop. Every one but
 * [blur], in dp, runs from 0 to 1.
 */
data class GlassLook(
    val on: Boolean = false,
    val clear: Float = 0.84f,
    val blur: Float = 5f,
    val bend: Float = 0.78f,
    val rim: Float = 0.85f,
    val rainbow: Boolean = true,
    val wash: Float = 0.52f,
    val tint: GlassTint = GlassTint.Cover,
) {
    /** How much of its colour a pane keeps. One that holds many words keeps more. */
    fun fill(wordy: Boolean) = if (wordy) 0.24f + 0.74f * (1 - clear) else 0.08f + 0.86f * (1 - clear)

    /** Whether the glass itself is made as [other] is, whatever lies behind it. */
    fun madeAs(other: GlassLook) =
        clear == other.clear && blur == other.blur && bend == other.bend && rim == other.rim && rainbow == other.rainbow

    /** This look with the glass of [other]. */
    fun made(other: GlassLook) = copy(
        clear = other.clear,
        blur = other.blur,
        bend = other.bend,
        rim = other.rim,
        rainbow = other.rainbow,
    )

    companion object {
        const val MOST_BLUR = 24f

        val Soft = GlassLook(clear = 0.4f, blur = 18f, bend = 0f, rim = 0.4f, rainbow = false)
        val Medium = GlassLook(clear = 0.66f, blur = 11f, bend = 0.4f, rim = 0.6f, rainbow = false)
        val Full = GlassLook()

        /** Android draws a blur from 12 on, and an edge that bends what is behind it from 13 on. */
        val BLURS = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
        val BENDS = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
    }
}

/** The look of the glass, kept over restarts. */
object Glasses {
    private val _look = MutableStateFlow(GlassLook())
    val look = _look.asStateFlow()

    private fun kept(context: Context) = context.getSharedPreferences("glass", Context.MODE_PRIVATE)

    fun load(context: Context) {
        val kept = kept(context)
        val own = GlassLook.Full
        _look.value = GlassLook(
            on = kept.getBoolean("on", false),
            clear = kept.getFloat("clear", own.clear).coerceIn(0f, 1f),
            blur = kept.getFloat("blur", own.blur).coerceIn(0f, GlassLook.MOST_BLUR),
            bend = kept.getFloat("bend", own.bend).coerceIn(0f, 1f),
            rim = kept.getFloat("rim", own.rim).coerceIn(0f, 1f),
            rainbow = kept.getBoolean("rainbow", own.rainbow),
            wash = kept.getFloat("wash", own.wash).coerceIn(0f, 1f),
            tint = GlassTint.entries.find { it.name == kept.getString("tint", null) } ?: own.tint,
        )
    }

    fun set(context: Context, look: GlassLook) {
        _look.value = look
        kept(context).edit {
            putBoolean("on", look.on)
            putFloat("clear", look.clear)
            putFloat("blur", look.blur)
            putFloat("bend", look.bend)
            putFloat("rim", look.rim)
            putBoolean("rainbow", look.rainbow)
            putFloat("wash", look.wash)
            putString("tint", look.tint.name)
        }
    }

    /** The look to draw in now, or `null` while liquid glass is off. */
    @Composable
    fun current(): GlassLook? {
        val look by look.collectAsStateWithLifecycle()
        return look.takeIf { it.on }
    }
}
