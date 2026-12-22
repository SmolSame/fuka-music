//! What a new version brought, shown once after an update and again from About. It names only
//! what a listener would notice, in the language of the app. `CHANGELOG.md` has the rest.

use gpui::prelude::*;
use gpui::{App, Context, Entity, FontWeight, Global, Render, SharedString, Window, div, svg};
use i18n::t;
use state::{Item, Sonora};
use ui::{ActiveTheme as _, Button, Modal, ModalFocus, Text};

use crate::shared::overlay::Overlay;

/// The version the notes below are about. A fix release that keeps them does not show them
/// again to someone who has read them.
const NOTED: &str = "1.3.0";
/// How many covers wide the sheet is.
const WIDTH: f32 = 3.;
/// How much of the accent the square behind an icon keeps.
const TILE_FILL: f32 = 0.16;

/// One line of the sheet.
struct Note {
    icon: &'static str,
    title: SharedString,
    detail: SharedString,
}

fn notes() -> Vec<Note> {
    let note = |icon, title, detail| Note {
        icon,
        title,
        detail,
    };
    let paste = match cfg!(target_os = "macos") {
        true => "⌘V",
        false => "Ctrl+V",
    };
    let mut notes = vec![
        note(
            "icons/sparkles.svg",
            t!("whats-new-glass"),
            t!("whats-new-glass-detail"),
        ),
        note(
            "icons/settings.svg",
            t!("whats-new-settings"),
            t!("whats-new-settings-detail"),
        ),
        note(
            "icons/gauge.svg",
            t!("whats-new-speed"),
            t!("whats-new-speed-detail"),
        ),
        note(
            "icons/ban.svg",
            t!("whats-new-block"),
            t!("whats-new-block-detail"),
        ),
        note(
            "icons/refresh-cw.svg",
            t!("whats-new-follow"),
            t!("whats-new-follow-detail"),
        ),
        note(
            "icons/link.svg",
            t!("whats-new-paste"),
            t!("whats-new-paste-detail", keys = paste),
        ),
        note(
            "icons/headphones.svg",
            t!("whats-new-unplug"),
            t!("whats-new-unplug-detail"),
        ),
        note(
            "icons/search.svg",
            t!("whats-new-search"),
            t!("whats-new-search-detail"),
        ),
    ];
    // what is handed back is handed back on Linux alone
    if cfg!(target_os = "linux") {
        notes.push(note(
            "icons/check.svg",
            t!("whats-new-lighter"),
            t!("whats-new-lighter-detail"),
        ));
    }
    notes
}

struct Installed(Entity<WhatsNew>);

impl Global for Installed {}

pub(crate) struct WhatsNew {
    shown: bool,
    focus: ModalFocus,
}

impl WhatsNew {
    /// The one sheet there is. Made at the first use, when it finds out whether this launch is
    /// the first of a version with something to tell.
    pub(crate) fn entity(cx: &mut App) -> Entity<Self> {
        if let Some(installed) = cx.try_global::<Installed>() {
            return installed.0.clone();
        }
        let settings = Sonora::global(cx).settings.clone();
        let before = settings.update(cx, |settings, cx| settings.arrive(state::version(), cx));
        let news = before.is_some_and(|before| state::before(&before, NOTED));
        if news {
            settings.update(cx, |settings, cx| settings.introduce(Item::Speed, cx));
        }
        let sheet = cx.new(|cx| Self {
            shown: news,
            focus: ModalFocus::new(cx),
        });
        cx.set_global(Installed(sheet.clone()));
        sheet
    }

    pub(crate) fn open(cx: &mut App) {
        Self::entity(cx).update(cx, |this, cx| {
            this.shown = true;
            cx.notify();
        });
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = false;
        self.focus.release(window, cx);
        cx.notify();
    }
}

impl Overlay for WhatsNew {
    fn open(&self, _: &Window, _: &App) -> bool {
        self.shown
    }
}

impl Render for WhatsNew {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.shown {
            return div().into_any_element();
        }
        self.focus.enter(window, cx);

        let theme = *cx.theme();
        let tile = theme.metrics.control;
        let rows = notes().into_iter().map(|note| {
            div()
                .flex()
                .items_start()
                .gap(theme.metrics.pad)
                .child(
                    div()
                        .flex_none()
                        .size(tile)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme.radius)
                        .bg(theme.primary.opacity(TILE_FILL))
                        .child(
                            svg()
                                .path(icons::path(note.icon))
                                .size(theme.text(Text::Title))
                                .text_color(theme.primary),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().font_weight(FontWeight::MEDIUM).child(note.title))
                        .child(
                            div()
                                .text_size(theme.text(Text::Small))
                                .text_color(theme.muted_foreground)
                                .child(note.detail),
                        ),
                )
        });

        Modal::new(
            "whats-new",
            t!("whats-new-title", version = state::version()),
        )
        .focus(self.focus.handle())
        .w(theme.metrics.cover * WIDTH)
        .close_button()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme.metrics.pad * 1.5)
                .children(rows),
        )
        .action(
            Button::new("close-whats-new")
                .primary()
                .label(t!("whats-new-done"))
                .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
        )
        .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)))
        .on_submit(cx.listener(|this, _, window, cx| this.close(window, cx)))
        .into_any_element()
    }
}
