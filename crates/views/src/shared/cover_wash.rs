//! The colours of the cover that is playing, washed over the whole window behind liquid glass.
//! `Root` owns the one there is and draws it under everything while the look is on. A new cover
//! fades in over the last one, and in between nothing here moves.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{Context, Entity, ImageSource, ObjectFit, Render, RenderImage, Task, Window, div, img};
use state::{Playback, Sonora};
use ui::ActiveTheme as _;

/// How long a new cover takes to wash in.
const FADE: Duration = Duration::from_millis(900);
/// How many ticks of the shared 120 Hz clock pass between frames of the fade, which makes 30 Hz.
const FADE_TICKS: u32 = 4;

pub(crate) struct CoverWash {
    playback: Entity<Playback>,
    /// The cover `image` was made from or is being made from, and whether for a dark theme.
    source: Option<(Arc<str>, bool)>,
    image: Option<Arc<RenderImage>>,
    /// What `image` fades in over.
    under: Option<Arc<RenderImage>>,
    since: Instant,
    on: bool,
    load: Option<Task<()>>,
    pacing: Option<Task<()>>,
}

impl CoverWash {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let playback = Sonora::global(cx).playback.clone();
        cx.observe(&playback, |this, _, cx| this.follow(cx))
            .detach();
        Self {
            playback,
            source: None,
            image: None,
            under: None,
            since: Instant::now(),
            on: false,
            load: None,
            pacing: None,
        }
    }

    /// Turns the wash on or off with the look. Off, it holds nothing.
    pub(crate) fn turn(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.on != on {
            self.on = on;
            self.follow(cx);
        } else if on
            && self
                .source
                .as_ref()
                .is_some_and(|(_, dark)| *dark != dark_theme(cx))
        {
            self.follow(cx);
        }
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let source = self
            .on
            .then(|| self.playback.read(cx).shown_track(cx))
            .flatten()
            .and_then(|track| track.cover)
            .map(|cover| (cover, dark_theme(cx)));
        if source == self.source {
            return;
        }
        self.source = source.clone();
        let Some((cover, dark)) = source else {
            self.load = None;
            self.lay(None, cx);
            return;
        };
        // the last cover's colours stay until these have come
        let wash = ui::wash(cover, dark, cx);
        self.load = Some(cx.spawn(async move |this, cx| {
            let image = wash.await;
            this.update(cx, |this, cx| this.lay(image, cx)).ok();
        }));
    }

    fn lay(&mut self, image: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        if image.is_none() && self.image.is_none() {
            return;
        }
        let last = std::mem::replace(&mut self.image, image);
        if let Some(buried) = std::mem::replace(&mut self.under, last) {
            cx.drop_image(buried, None);
        }
        self.since = Instant::now();
        cx.notify();
    }

    /// How far the fade has come. Asks for its next frame until it is over, then lets go of what
    /// was under it.
    fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) -> f32 {
        let passed = self.since.elapsed().as_secs_f32() / FADE.as_secs_f32();
        if passed >= 1. || !ui::motion::animates(cx) {
            if let Some(under) = self.under.take() {
                cx.drop_image(under, Some(window));
            }
            return 1.;
        }
        if self.pacing.is_none() {
            let timer = super::animation::next(FADE_TICKS, cx);
            self.pacing = Some(cx.spawn(async move |this, cx| {
                timer.await;
                this.update(cx, |this, cx| {
                    this.pacing = None;
                    cx.notify();
                })
                .ok();
            }));
        }
        // eased at both ends
        passed * passed * (3. - 2. * passed)
    }
}

fn dark_theme(cx: &gpui::App) -> bool {
    cx.theme().background.l < 0.5
}

impl Render for CoverWash {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.step(window, cx);
        let radius = super::window_radius(window, cx);
        let layer = |id: &'static str, image: Arc<RenderImage>, opacity: f32| {
            img(ImageSource::Render(image))
                .id(id)
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Fill)
                .opacity(opacity)
                .when_some(radius, |this, radius| this.rounded(radius))
        };
        // a cover that goes without another to follow fades out on its own
        let leaving = match self.image {
            Some(_) => 1.,
            None => 1. - shown,
        };
        div()
            .absolute()
            .inset_0()
            .children(
                self.under
                    .clone()
                    .map(|image| layer("wash-under", image, leaving)),
            )
            .children(self.image.clone().map(|image| layer("wash", image, shown)))
    }
}
