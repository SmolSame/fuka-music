//! The colours of the cover that is playing, for what wears them whatever the theme does: the
//! water of the seek bar and the screen that shows while the app is left alone.

use std::sync::Arc;

use gpui::prelude::*;
use gpui::{App, Context, Entity, Global, Hsla, Task};
use state::{Playback, Sonora};
use ui::{CoverPalette, Theme};

/// The lightness a cover's hue is drawn at to stand out from a dark background and a light one.
const ON_DARK: f32 = 0.68;
const ON_LIGHT: f32 = 0.38;
/// The least and most saturation it keeps. A pale cover still gives a colour, and a loud one
/// does not glare.
const PALE: f32 = 0.42;
const LOUD: f32 = 0.82;

struct Installed(Entity<CoverHue>);

impl Global for Installed {}

/// Follows the track that is shown and samples its cover. The views that use it observe it.
pub(crate) struct CoverHue {
    cover: Option<Arc<str>>,
    palette: CoverPalette,
    sampling: Option<Task<()>>,
}

impl CoverHue {
    /// The one there is, made at the first use.
    pub(crate) fn shared(cx: &mut App) -> Entity<Self> {
        if let Some(installed) = cx.try_global::<Installed>() {
            return installed.0.clone();
        }
        let playback = Sonora::global(cx).playback.clone();
        let hue = cx.new(|cx| Self::new(playback, cx));
        cx.set_global(Installed(hue.clone()));
        hue
    }

    fn new(playback: Entity<Playback>, cx: &mut Context<Self>) -> Self {
        cx.observe(&playback, |this: &mut Self, playback, cx| {
            this.follow(&playback, cx)
        })
        .detach();
        let mut hue = Self {
            cover: None,
            palette: CoverPalette::default(),
            sampling: None,
        };
        hue.follow(&playback, cx);
        hue
    }

    fn follow(&mut self, playback: &Entity<Playback>, cx: &mut Context<Self>) {
        let cover = playback
            .read(cx)
            .shown_track(cx)
            .and_then(|track| track.cover);
        if cover == self.cover {
            return;
        }
        self.cover = cover.clone();
        let Some(cover) = cover else {
            self.sampling = None;
            self.wear(CoverPalette::default(), cx);
            return;
        };
        // the last cover's colours stay until these have come, so nothing blinks in between
        let palette = ui::palette(cover, cx);
        self.sampling = Some(cx.spawn(async move |this, cx| {
            let palette = palette.await;
            this.update(cx, |this, cx| {
                this.wear(palette, cx);
            })
            .ok();
        }));
    }

    fn wear(&mut self, palette: CoverPalette, cx: &mut Context<Self>) {
        self.palette = palette;
        ui::LiquidGlow::set(palette.primary.map(|hue| lit(hue, ON_DARK)), cx);
        cx.notify();
    }

    pub(crate) fn palette(&self) -> CoverPalette {
        self.palette
    }

    /// The cover's leading colour as ink that reads on `theme`'s background, or `None` for a
    /// cover with no colour to it.
    pub(crate) fn ink(&self, theme: &Theme) -> Option<Hsla> {
        self.palette.primary.map(|hue| ink(hue, theme.background))
    }
}

fn ink(hue: Hsla, background: Hsla) -> Hsla {
    let lightness = match background.l < 0.5 {
        true => ON_DARK,
        false => ON_LIGHT,
    };
    lit(hue, lightness)
}

fn lit(hue: Hsla, lightness: f32) -> Hsla {
    Hsla {
        h: hue.h,
        s: hue.s.clamp(PALE, LOUD),
        l: lightness,
        a: 1.,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::hsla;

    #[test]
    fn the_ink_stands_apart_from_either_background() {
        for hue in [hsla(0.1, 0.05, 0.9, 1.), hsla(0.6, 1., 0.1, 1.)] {
            assert!(ink(hue, hsla(0., 0., 0.05, 1.)).l > 0.6);
            let dark = ink(hue, hsla(0., 0., 0.96, 1.));
            assert!(dark.l < 0.45);
            assert!((PALE..=LOUD).contains(&dark.s));
        }
    }
}
