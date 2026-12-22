//! How the search page lays its results out: the best match beside a few songs and one row of
//! each other kind under them, or one kind alone in full. The arrow keys walk the same blocks the
//! page draws, so both ask here what stands where.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Pixels, ScrollHandle, SharedString, Window, canvas, div};
use i18n::t;
use state::{Hit, Kind};
use ui::{ActiveTheme as _, Button, Label, Room, Scroller, TabBar, VAST, snapped};

use super::{FADE, ListSeat, ROW_GAP, SearchView};
use crate::chrome::{Chrome, Sides};
use crate::shared::album_grid::CardGrid;
use crate::shared::page::Page;
use crate::shared::shelves::PagedHead;

/// How many songs stand beside the best match.
const SONGS_BESIDE: usize = 4;
/// How much of the page the best match takes when the songs stand beside it.
const BEST_SHARE: f32 = 0.4;
/// The most of the best match its cover takes across, so a long title keeps room to read.
const COVER_SHARE: f32 = 0.45;

/// What the page shows of a search: a little of everything, or all of one kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Showing {
    #[default]
    All,
    Only(Group),
}

/// The kinds of result the page keeps apart. A radio station stands with the songs, since both
/// play rather than open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group {
    Songs,
    Artists,
    Albums,
    Playlists,
}

impl Group {
    const ALL: [Self; 4] = [Self::Songs, Self::Artists, Self::Albums, Self::Playlists];

    fn of(kind: Kind) -> Self {
        match kind {
            Kind::Song | Kind::Station => Self::Songs,
            Kind::Artist => Self::Artists,
            Kind::Album => Self::Albums,
            Kind::Playlist => Self::Playlists,
        }
    }

    fn title(self) -> SharedString {
        match self {
            Self::Songs => t!("nav-songs"),
            Self::Artists => t!("search-artists"),
            Self::Albums => t!("nav-albums"),
            Self::Playlists => t!("nav-playlists"),
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Self::Songs => "search-songs",
            Self::Artists => "search-artists",
            Self::Albums => "search-albums",
            Self::Playlists => "search-playlists",
        }
    }
}

/// The results of one group as they stand on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Block {
    pub(super) group: Group,
    /// Where each result shown is among the hits.
    pub(super) seats: Vec<usize>,
    /// How many results stand side by side: one in a list, a row of cards otherwise.
    across: usize,
    /// How many results the group has, those the page leaves out counted in.
    total: usize,
}

/// Where the arrow keys are: a block and a result in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Spot {
    pub(super) block: usize,
    pub(super) at: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// The blocks `kinds` make up, in the order the page draws them. `columns` is how many cards fit
/// across. Everything together shows a few songs and one row of each other group, and a group
/// alone shows all it has.
pub(super) fn blocks(kinds: &[Kind], showing: Showing, columns: usize) -> Vec<Block> {
    let columns = columns.max(1);
    Group::ALL
        .into_iter()
        .filter(|group| match showing {
            Showing::All => true,
            Showing::Only(only) => *group == only,
        })
        .filter_map(|group| {
            let across = match group {
                Group::Songs => 1,
                _ => columns,
            };
            let most = match (showing, group) {
                (Showing::Only(_), _) => usize::MAX,
                (Showing::All, Group::Songs) => SONGS_BESIDE,
                (Showing::All, _) => columns,
            };
            let mut seats: Vec<usize> = kinds
                .iter()
                .enumerate()
                .filter_map(|(at, kind)| (Group::of(*kind) == group).then_some(at))
                .collect();
            let total = seats.len();
            seats.truncate(most);
            (total > 0).then_some(Block {
                group,
                seats,
                across,
                total,
            })
        })
        .collect()
}

/// The spot one press of `way` from `from` leads to, or `None` past the edge. Up and down keep to
/// the column where the next block has one, and left and right stay in their row.
pub(super) fn step(blocks: &[Block], from: Spot, way: Way) -> Option<Spot> {
    let here = blocks.get(from.block)?;
    let across = here.across;
    let column = from.at % across;
    let last = here.seats.len().checked_sub(1)?;
    let inside = |at: usize| {
        Some(Spot {
            block: from.block,
            at,
        })
    };
    match way {
        Way::Left => (column > 0).then(|| inside(from.at - 1)).flatten(),
        Way::Right => (column + 1 < across && from.at < last)
            .then(|| inside(from.at + 1))
            .flatten(),
        Way::Down if from.at / across < last / across => inside((from.at + across).min(last)),
        Way::Down => {
            let block = from.block + 1;
            let next = blocks.get(block)?;
            Some(Spot {
                block,
                at: column.min(next.across - 1).min(next.seats.len() - 1),
            })
        }
        Way::Up if from.at >= across => inside(from.at - across),
        Way::Up => {
            let block = from.block.checked_sub(1)?;
            let next = &blocks[block];
            let last = next.seats.len() - 1;
            let row = last / next.across * next.across;
            Some(Spot {
                block,
                at: (row + column.min(next.across - 1)).min(last),
            })
        }
    }
}

/// How wide the results stand, with the page's gutters left out.
fn span(window: &Window, cx: &App) -> Pixels {
    Page::content_width(window, cx.theme().metrics.inset * 2., cx).min(VAST)
}

/// Whether the best match has the songs beside it rather than under it.
fn paired(window: &Window, cx: &App) -> bool {
    Chrome::room(window, cx).fits(Room::Wide)
}

impl SearchView {
    /// The hits the blocks draw from: without the best match where it stands on its own above
    /// them, and with it where one kind is shown alone.
    pub(super) fn pool<'a>(&self, cx: &'a App) -> &'a [Hit] {
        let search = self.search.read(cx);
        match self.showing {
            Showing::All => search.column_hits(),
            Showing::Only(_) => search.landed(),
        }
    }

    pub(super) fn blocks(&self, window: &Window, cx: &App) -> Vec<Block> {
        let columns = CardGrid::layout(span(window, cx), window, cx).columns;
        let kinds: Vec<Kind> = self.pool(cx).iter().map(Hit::kind).collect();
        blocks(&kinds, self.showing, columns)
    }

    /// Whether the page shows the best match on its own, which the arrow keys then stop at.
    pub(super) fn leads(&self, cx: &App) -> bool {
        self.showing == Showing::All && self.search.read(cx).best().is_some()
    }

    /// Whether the best match stands beside the songs, which are then the first block.
    pub(super) fn pairs(&self, blocks: &[Block], window: &Window, cx: &App) -> bool {
        self.leads(cx)
            && paired(window, cx)
            && blocks
                .first()
                .is_some_and(|block| block.group == Group::Songs)
    }

    /// Shows everything, or one kind alone, from its top.
    fn show(&mut self, showing: Showing, cx: &mut Context<Self>) {
        if self.showing == showing {
            return;
        }
        self.showing = showing;
        self.rewind(cx);
        cx.notify();
    }

    /// Puts the results back to their top with no result under the arrow keys.
    pub(super) fn rewind(&mut self, cx: &App) {
        self.cursor = None;
        self.on_best = false;
        let scroll = self.mixed.read(cx).scroll().clone();
        scroll.set_offset(gpui::point(scroll.offset().x, Pixels::ZERO));
    }

    /// The tabs over the results: everything first, then each kind alone.
    pub(super) fn tabs(&self, cx: &Context<Self>) -> impl IntoElement {
        let options = std::iter::once((Showing::All, t!("search-everything"))).chain(
            Group::ALL
                .into_iter()
                .map(|group| (Showing::Only(group), group.title())),
        );
        div().flex().child(
            TabBar::segmented(
                "search-tabs",
                options,
                self.showing,
                cx.listener(|this, showing: &Showing, _, cx| this.show(*showing, cx)),
            )
            .name(t!("search-results"))
            .max_w_full(),
        )
    }

    /// The results themselves, in one scroller under the tabs.
    pub(super) fn board(&self, gutter: Sides, window: &Window, cx: &Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let blocks = self.blocks(window, cx);
        let leads = self.leads(cx);
        let body = div().flex().flex_col().gap_8();
        let body = match (blocks.is_empty() && !leads, self.showing) {
            (true, _) => body.child(
                Label::new(t!("search-no-matches"))
                    .vacant()
                    .status("search-empty"),
            ),
            (false, Showing::Only(_)) => body.children(
                blocks
                    .iter()
                    .enumerate()
                    .map(|(at, block)| self.cells(at, block, window, cx)),
            ),
            (false, Showing::All) => {
                let songs = blocks
                    .iter()
                    .position(|block| block.group == Group::Songs)
                    .map(|at| self.section(at, &blocks[at], window, cx));
                let rest = blocks
                    .iter()
                    .enumerate()
                    .filter(|(_, block)| block.group != Group::Songs)
                    .map(|(at, block)| self.section(at, block, window, cx))
                    .collect::<Vec<_>>();
                body.child(self.top(songs, window, cx)).children(rest)
            }
        };

        div()
            .flex_1()
            .min_h_0()
            // The results sit right under the tabs, so their fade spends the gap above them.
            .mt(-FADE)
            .child(
                Scroller::new("search-results", &self.mixed)
                    .bottom_inset(Chrome::track_bottom(cx))
                    .top_inset(Chrome::sheet_corners(cx).top_right)
                    .fade_top(FADE)
                    .map(|this| gutter.pad(this))
                    .pt(FADE)
                    .pb(theme.metrics.inset)
                    .child(body),
            )
            .into_any_element()
    }

    /// The best match and the songs, side by side where the page is wide enough.
    fn top(&self, songs: Option<AnyElement>, window: &Window, cx: &Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let row = snapped(theme.metrics.list_row, window);
        let tall =
            row * SONGS_BESIDE as f32 + theme.font_size * ROW_GAP * (SONGS_BESIDE - 1) as f32;
        let paired = paired(window, cx) && songs.is_some();
        let best = self.search.read(cx).best().is_some().then(|| {
            let art = match paired {
                true => {
                    let room = span(window, cx) * BEST_SHARE * COVER_SHARE;
                    Some((tall - theme.metrics.pad * 2.).min(room))
                }
                false => None,
            };
            div()
                .flex()
                .flex_col()
                .gap_3()
                .min_w_0()
                .child(PagedHead::new("search-best", t!("search-best-match")))
                .children(self.best(art.map(|art| (tall, art)), cx))
        });

        match paired {
            true => div()
                .flex()
                .items_start()
                .gap(theme.metrics.inset)
                .children(best.map(|best| best.flex_none().w(span(window, cx) * BEST_SHARE)))
                .children(songs.map(|songs| div().flex_1().min_w_0().child(songs)))
                .into_any_element(),
            false => div()
                .flex()
                .flex_col()
                .gap_8()
                .children(best)
                .children(songs)
                .into_any_element(),
        }
    }

    /// A block under its title, with the way to all of its kind when the page shows only some.
    fn section(&self, at: usize, block: &Block, window: &Window, cx: &Context<Self>) -> AnyElement {
        let group = block.group;
        let title = group.title();
        let more = (block.total > block.seats.len()).then(|| {
            Button::new(SharedString::from(format!("{}-more", group.tag())))
                .label(t!("common-show-all"))
                .aria_label(t!("search-show-all", kind = title.as_ref()))
                .small()
                .ghost()
                .on_click(cx.listener(move |this, _, _, cx| this.show(Showing::Only(group), cx)))
        });
        div()
            .flex()
            .flex_col()
            .gap_3()
            .min_w_0()
            .child(PagedHead::new(group.tag(), title).action(more))
            .child(self.cells(at, block, window, cx))
            .into_any_element()
    }

    /// The results of a block: a list of songs, or cards in rows.
    fn cells(&self, at: usize, block: &Block, window: &Window, cx: &Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let pool = self.pool(cx);
        let total = block.seats.len();
        let me = cx.entity().downgrade();
        let card = |place: usize| {
            let hit = pool.get(block.seats[place])?;
            let chosen = self.cursor
                == Some(Spot {
                    block: at,
                    at: place,
                });
            let seat = ListSeat::new(place, total, chosen);
            Some((self.row(hit, place, seat, false, &me, cx), chosen))
        };
        let list = div()
            .id(block.group.tag())
            .role(gpui::accesskit::Role::ListBox)
            .aria_label(block.group.title())
            .flex()
            .flex_col();

        if block.group == Group::Songs {
            let height = snapped(theme.metrics.list_row, window);
            return list
                .gap(theme.font_size * ROW_GAP)
                .children((0..total).filter_map(card).map(|(card, chosen)| {
                    div()
                        .relative()
                        .h(height)
                        .child(card)
                        .when(chosen, |this| this.child(self.follow(cx)))
                }))
                .into_any_element();
        }

        let layout = CardGrid::layout(span(window, cx), window, cx);
        let rows = (0..total).collect::<Vec<_>>();
        list.gap(theme.metrics.inset)
            .children(rows.chunks(block.across).map(|row| {
                let cards = row.iter().copied().filter_map(card).map(|(card, chosen)| {
                    div()
                        .relative()
                        .w(layout.card)
                        .child(card.tile(layout.card).flat())
                        .when(chosen, |this| this.child(self.follow(cx)))
                        .into_any_element()
                });
                CardGrid::new(layout).children(cards)
            }))
            .into_any_element()
    }

    /// Lies over the result the arrow keys are on and scrolls the page just far enough to show it,
    /// once after each press.
    pub(super) fn follow(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let scroll: ScrollHandle = self.mixed.read(cx).scroll().clone();
        let wanted: Rc<Cell<bool>> = self.follows.clone();
        let above = FADE;
        let below = Chrome::track_bottom(cx);
        let me = cx.entity().downgrade();
        canvas(
            move |bounds, window, _| {
                if !wanted.replace(false) {
                    return;
                }
                let view = scroll.bounds();
                let (top, bottom) = (view.top() + above, view.bottom() - below);
                let by = if bounds.top() < top {
                    top - bounds.top()
                } else if bounds.bottom() > bottom {
                    (bottom - bounds.bottom()).max(top - bounds.top())
                } else {
                    return;
                };
                let offset = scroll.offset();
                scroll.set_offset(gpui::point(offset.x, (offset.y + by).min(Pixels::ZERO)));
                window.on_next_frame(move |_, cx| {
                    me.update(cx, |_, cx| cx.notify()).ok();
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [Kind; 12] = [
        Kind::Song,
        Kind::Album,
        Kind::Song,
        Kind::Playlist,
        Kind::Song,
        Kind::Album,
        Kind::Station,
        Kind::Song,
        Kind::Album,
        Kind::Playlist,
        Kind::Album,
        Kind::Song,
    ];

    fn spot(block: usize, at: usize) -> Spot {
        Spot { block, at }
    }

    #[test]
    fn everything_shows_a_few_songs_and_a_row_of_the_rest_with_playlists_apart() {
        let shown = blocks(&KINDS, Showing::All, 3);
        let groups: Vec<_> = shown.iter().map(|block| block.group).collect();
        assert_eq!(groups, [Group::Songs, Group::Albums, Group::Playlists]);
        assert_eq!(shown[0].seats, [0, 2, 4, 6]);
        assert_eq!(shown[0].total, 6);
        assert_eq!(shown[1].seats, [1, 5, 8]);
        assert_eq!(shown[2].seats, [3, 9]);
    }

    #[test]
    fn a_kind_alone_shows_all_it_has() {
        let shown = blocks(&KINDS, Showing::Only(Group::Albums), 3);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].seats, [1, 5, 8, 10]);
        assert!(blocks(&KINDS, Showing::Only(Group::Artists), 3).is_empty());
    }

    #[test]
    fn arrows_walk_the_blocks_and_stop_at_the_edges() {
        let shown = blocks(&KINDS, Showing::All, 3);
        assert_eq!(step(&shown, spot(0, 0), Way::Up), None);
        assert_eq!(step(&shown, spot(0, 0), Way::Right), None);
        assert_eq!(step(&shown, spot(0, 3), Way::Down), Some(spot(1, 0)));
        assert_eq!(step(&shown, spot(1, 2), Way::Right), None);
        // two playlists under the third album
        assert_eq!(step(&shown, spot(1, 2), Way::Down), Some(spot(2, 1)));
        assert_eq!(step(&shown, spot(2, 1), Way::Down), None);
        assert_eq!(step(&shown, spot(1, 1), Way::Up), Some(spot(0, 3)));
    }

    #[test]
    fn arrows_reach_the_short_last_row_of_a_grid() {
        let shown = blocks(&KINDS, Showing::Only(Group::Albums), 3);
        assert_eq!(step(&shown, spot(0, 2), Way::Down), Some(spot(0, 3)));
        assert_eq!(step(&shown, spot(0, 3), Way::Right), None);
        assert_eq!(step(&shown, spot(0, 3), Way::Up), Some(spot(0, 0)));
    }
}
