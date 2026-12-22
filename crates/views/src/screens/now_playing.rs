//! Now playing as a page between the sidebars: the cover as large as it fits, the song under it
//! along the cover's left edge, and the cover again behind it all, softened. The fullscreen
//! player is the same song with everything else out of the way.

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    App, ClickEvent, Context, Entity, FontWeight, MouseButton, MouseDownEvent, Pixels, Point,
    Render, SharedString, Window, div, px, rems,
};
use i18n::t;
use music::{Track, TrackId};
use router::{back, navigate};
use state::{Cover, Playback, Sonora};
use ui::{ActiveTheme as _, Artwork, Button, Label, Motion, Motioned as _, Popup, Scrollbar, Text};

use crate::chrome::{Chrome, PlayerBar, floats};
use crate::screensaver::Screensaver;
use crate::shared::artist_links::ArtistLinks as _;
use crate::shared::backstage::Backstage;
use crate::shared::menus::ItemMenu;
use crate::shared::now_playing::{quiet_ink, title_page};
use crate::shared::transport::LikeButton;

/// The most the cover measures, and the least before the page lets go of its edges instead.
const LARGEST: Pixels = px(680.);
const SMALLEST: Pixels = px(160.);
/// The room around the cover and the words, in rems.
const AROUND: f32 = 1.5;
/// The gap between the cover and the words under it, in rems.
const UNDER: f32 = 1.1;
/// How tall the words under it stand, in lines of the title and the artists.
const LEADING: f32 = 1.35;
/// How large the title is against a page's usual title.
const TITLE: f32 = 1.15;
/// How round the cover is, against the theme's corners.
const ROUND: f32 = 1.25;
/// The size the cover is decoded at to be softened behind the page.
const BACKDROP: Pixels = px(64.);
/// How much of the theme's background lies over it, under a dark theme and a light one, so the
/// words read on any cover.
const VEIL_DARK: f32 = 0.66;
const VEIL_LIGHT: f32 = 0.7;
/// The same with liquid glass on, whose cover colors run on through the window around the page.
const CLEAR_DARK: f32 = 0.48;
const CLEAR_LIGHT: f32 = 0.68;

pub(crate) struct NowPlayingView {
    playback: Entity<Playback>,
    cover: Entity<Cover>,
    /// The covers laid over the thumbnail as they come, and a count of their changes that starts
    /// each one's fade.
    large: Option<SharedString>,
    full: Option<SharedString>,
    revision: usize,
    track_menu: ItemMenu,
    menu: Option<(Track, Point<Pixels>)>,
}

impl NowPlayingView {
    pub(crate) fn new(playback: Entity<Playback>, cx: &mut Context<Self>) -> Self {
        let cover = Sonora::global(cx).cover.clone();
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        cx.observe(&cover, |_, _, cx| cx.notify()).detach();
        let me = cx.entity_id();
        let playlists = cx.new(|_| Scrollbar::inset().watching(me));
        Self {
            playback,
            cover,
            large: None,
            full: None,
            revision: 0,
            track_menu: ItemMenu::new(playlists, cx),
            menu: None,
        }
    }

    /// Takes up the larger covers the provider has for `track`, which a file's own cover needs
    /// none of.
    fn upgrade(&mut self, track: &Track, cx: &Context<Self>) {
        let small = track.cover.as_deref();
        let local = track.id.as_ref().is_some_and(TrackId::is_local)
            || small.is_some_and(|url| url.starts_with("file://"));
        let (large, full) = match (&track.album_id, small) {
            (Some(album), Some(small)) if !local => {
                let cover = self.cover.read(cx);
                let large = cover.large_for(album).filter(|url| *url != small);
                let full = cover
                    .full_for(album)
                    .filter(|url| *url != small && Some(*url) != large);
                (large, full)
            }
            _ => (None, None),
        };
        if self.large.as_deref() != large || self.full.as_deref() != full {
            self.large = large.map(|url| SharedString::from(url.to_owned()));
            self.full = full.map(|url| SharedString::from(url.to_owned()));
            self.revision += 1;
        }
    }

    /// The cover `side` wide, the larger ones fading in over the small one it starts as.
    fn artwork(&self, track: &Track, side: Pixels, round: Pixels) -> impl IntoElement {
        let small = track.cover.as_ref().map(|url| url.to_string());
        let revision = self.revision;
        let over = [
            ("now-playing-large", &self.large),
            ("now-playing-full", &self.full),
        ]
        .into_iter()
        .filter_map(|(layer, url)| Some((layer, url.clone()?)));
        div()
            .id("now-playing-cover-page")
            .role(Role::Image)
            .aria_label(SharedString::from(track.album.to_string()))
            .relative()
            .flex_none()
            .size(side)
            .rounded(round)
            .shadow_lg()
            .child(Artwork::new(small).size(side).corner_radius(round))
            .children(over.map(|(layer, url)| {
                div()
                    .absolute()
                    .inset_0()
                    .child(
                        Artwork::new(Some(url))
                            .size(side)
                            .corner_radius(round)
                            .overlay(),
                    )
                    .motion((layer, revision), Motion::Slow, |art, t| art.opacity(t))
            }))
    }

    /// The title and the artists along the cover's left edge, the buttons along its right one.
    fn words(&self, track: &Track, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let title = SharedString::from(track.name.clone());
        let page = title_page(track, cx);
        div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .id("now-playing-title")
                            .map(|this| match page.is_some() {
                                true => this.role(Role::Link).aria_label(title.clone()),
                                false => this.role(Role::Label).aria_value(title.clone()),
                            })
                            .min_w_0()
                            .text_size(theme.text(Text::Title) * TITLE)
                            .line_height(rems(LEADING * TITLE) * scale(&theme, Text::Title))
                            .font_weight(FontWeight::BOLD)
                            .when_some(page, |this, page| {
                                this.cursor_pointer()
                                    .hover(|style| style.underline())
                                    .on_click(move |_, _, cx| navigate(page.clone(), cx))
                            })
                            .child(ui::ClippedText::new("text", title)),
                    )
                    .child(
                        ui::InlineLinks::artists(
                            "now-playing-artists",
                            &track.artist_refs,
                            track.artists.clone(),
                            quiet_ink(cx),
                        )
                        .text_size(theme.text(Text::Heading))
                        .truncate(),
                    ),
            )
            .child(LikeButton::new(Some(track), &self.playback, cx).pane())
            .child(
                Button::new("now-playing-more")
                    .ghost()
                    .glass_pane()
                    .icon("icons/ellipsis.svg")
                    .name(t!("now-playing-more"))
                    .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                        this.open_menu(event.position(), cx);
                    })),
            )
    }

    fn open_menu(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(track) = self.playback.read(cx).shown_track(cx) else {
            return;
        };
        self.track_menu.reset(cx);
        self.menu = Some((track, position));
        cx.notify();
    }

    /// The cover behind the page, softened, with enough of the theme over it for the words.
    fn backdrop(track: &Track, size: gpui::Size<Pixels>, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let corners = Chrome::sheet_corners(cx);
        let cover = track.cover.as_ref().map(|url| url.to_string());
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .rounded_tl(corners.top_left)
            .rounded_tr(corners.top_right)
            .child(
                Artwork::new(cover)
                    .size(size.width)
                    .wide(size.height)
                    .sampled_at(BACKDROP)
                    .corner_radius(Pixels::ZERO)
                    .soft(true)
                    .overlay(),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_tl(corners.top_left)
                    .rounded_tr(corners.top_right)
                    .bg(theme.ground().opacity(veil(cx))),
            )
    }
}

/// How much of the theme's ground lies over the softened cover.
fn veil(cx: &App) -> f32 {
    match (cx.theme().background.l < 0.5, ui::liquid(cx)) {
        (true, false) => VEIL_DARK,
        (false, false) => VEIL_LIGHT,
        (true, true) => CLEAR_DARK,
        (false, true) => CLEAR_LIGHT,
    }
}

/// How large `step` is in rems, for a line height that follows the interface size.
fn scale(theme: &ui::Theme, step: Text) -> f32 {
    theme.text(step) / theme.font_size
}

impl Render for NowPlayingView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let track = self.playback.read(cx).shown_track(cx);
        let wide = Chrome::content(window, cx);
        // a page runs on under a see-through bar, but what it shows stays clear of it
        let bar = PlayerBar::height(window, cx);
        let under = Chrome::bottom(cx);
        let tall = window.viewport_size().height - theme.metrics.title_bar - bar;
        let rem = window.rem_size();
        let close = Button::new("now-playing-close")
            .ghost()
            .glass_pane()
            .icon("icons/chevron-down.svg")
            .tooltip("now-playing-close")
            .on_click(|_, _, cx| back(cx));
        let page = div()
            .id("now-playing-page")
            .role(Role::Group)
            .aria_label(t!("now-playing-page"))
            .relative()
            .size_full()
            .min_h_0()
            .min_w_0();
        let Some(track) = track else {
            Backstage::clear(cx);
            return page
                .flex()
                .flex_col()
                .pb(under)
                .child(Label::new(t!("player-nothing-playing")).vacant().flex_1())
                .child(div().absolute().top_3().left_4().child(close))
                .into_any_element();
        };
        self.upgrade(&track, cx);

        let words = theme.text(Text::Title) * TITLE * LEADING
            + theme.text(Text::Heading) * LEADING
            + rem * 0.5;
        let room = tall - rem * (AROUND * 2. + UNDER) - words;
        let side = room
            .min(wide - rem * AROUND * 4.)
            .clamp(SMALLEST, LARGEST)
            .floor();
        let backdrop = gpui::size(wide, tall + under);
        let menu = self.menu.clone().map(|(track, position)| {
            Popup::new(position, self.track_menu.for_track(&track, cx)).on_close(cx.listener(
                |this, _, _, cx| {
                    this.menu = None;
                    cx.notify();
                },
            ))
        });

        // the panes float over the same ground as the page, so it runs under all of them
        let floating = floats(cx);
        if floating {
            let cover = track.cover.as_ref().map(|url| url.to_string());
            Backstage::soften(cover, veil(cx), window, cx);
        }

        page.when(!floating, |this| {
            this.child(Self::backdrop(&track, backdrop, cx))
        })
        .child(
            div()
                .relative()
                .size_full()
                .pb(under)
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        window.prevent_default();
                        this.open_menu(event.position, cx);
                    }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .w(side)
                        .gap(rems(UNDER))
                        .child(self.artwork(&track, side, theme.radius * ROUND))
                        .child(self.words(&track, cx)),
                ),
        )
        .child(div().absolute().top_3().left_4().child(close))
        .child(
            div().absolute().top_3().right_4().child(
                Button::new("now-playing-screensaver")
                    .ghost()
                    .glass_pane()
                    .icon("icons/moon.svg")
                    .tooltip("screensaver-open")
                    .on_click(|_, _, cx| Screensaver::open(cx)),
            ),
        )
        .children(menu)
        .into_any_element()
    }
}
