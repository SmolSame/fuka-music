package io.github.smolsame.fuka.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.smolsame.fuka.R

/** The themes to pick from, each as a small picture of the app in it. */
@Composable
fun ThemesPage(padding: PaddingValues) {
    val actions = LocalActions.current
    val context = LocalContext.current
    val picked by Skins.picked.collectAsStateWithLifecycle()
    LazyVerticalGrid(
        GridCells.Adaptive(150.dp),
        Modifier.fillMaxSize().selectableGroup(),
        contentPadding = padding,
    ) {
        item(span = { GridItemSpan(maxLineSpan) }) {
            Column {
                Row(Modifier.padding(horizontal = 8.dp)) {
                    GlyphButton(R.drawable.ic_chevron_left, stringResource(R.string.back), onClick = actions.back)
                }
                Text(
                    stringResource(R.string.theme),
                    Modifier.padding(horizontal = EDGE),
                    style = MaterialTheme.typography.headlineLarge,
                )
                Spacer(Modifier.height(16.dp))
                SkinTile(
                    Skins.own(isSystemInDarkTheme()),
                    stringResource(R.string.theme_system),
                    picked == null,
                    Modifier.padding(horizontal = EDGE - GAP),
                ) { Skins.pick(context, null) }
            }
        }
        items(Skins.all, key = Skin::id) { skin ->
            SkinTile(skin, skin.name, skin == picked, Modifier.padding(horizontal = GAP)) { Skins.pick(context, skin) }
        }
        item(span = { GridItemSpan(maxLineSpan) }) { Spacer(Modifier.height(24.dp)) }
    }
}

/** The room on either side of a picture. */
private val GAP = 10.dp

@Composable
private fun SkinTile(skin: Skin, name: String, on: Boolean, modifier: Modifier, onPick: () -> Unit) {
    val colors = skin.colors
    val edge = if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
    val shape = RoundedCornerShape(18.dp)
    Column(
        modifier
            .clip(RoundedCornerShape(22.dp))
            .selectable(on, role = Role.RadioButton, onClick = onPick)
            .padding(4.dp),
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .height(96.dp)
                .clip(shape)
                .background(colors.background)
                .border(if (on) 3.dp else 1.dp, edge, shape)
                .padding(13.dp),
            Arrangement.SpaceBetween,
        ) {
            Row(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                Swatch(colors.primary)
                Swatch(colors.surfaceContainerHigh)
                Swatch(colors.surfaceContainerHigh)
            }
            WaveSample(skin, Modifier.fillMaxWidth())
        }
        Text(
            name,
            Modifier.padding(horizontal = 4.dp, vertical = 8.dp).align(Alignment.Start),
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = if (on) FontWeight.SemiBold else FontWeight.Normal,
        )
    }
}

@Composable
private fun Swatch(color: Color) = Box(Modifier.size(34.dp).clip(RoundedCornerShape(9.dp)).background(color))
