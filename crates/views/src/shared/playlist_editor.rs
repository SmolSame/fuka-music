use gpui::prelude::*;
use gpui::{
    App, Context, Div, Entity, Focusable as _, Global, PathPromptOptions, Render, SharedString,
    Task, Window, div,
};
use i18n::t;
use music::features::{FixedCovers, FolderEdits, PlaylistCovers};
use music::{CoverOrigin, Filed, ItemId, Playlist, TrackId};
use state::{
    Addition, CoverEdit, Leaving, Outcome, Shelf, Sonora, SpotifySource, Toasts, cover_problem,
};
use ui::{
    ActiveTheme as _, Artwork, Button, Checkbox, Field, Form, Input, Modal, ModalFocus, PinKind,
    TabBar,
};

use crate::shared::overlay::Overlay;

#[derive(Clone)]
pub(crate) enum Edit {
    Create {
        addition: Addition,
        shelf: Shelf,
    },
    /// The name and the cover of an owned playlist.
    Details(Playlist),
    Delete(Playlist),
    Again {
        playlist: Playlist,
        track: TrackId,
        leaving: Option<Leaving>,
    },
    /// A new playlist folder on `shelf`, inside `parent` or at the top level, with `filing`
    /// moved into it once it is made.
    CreateFolder {
        shelf: Shelf,
        parent: Option<ItemId>,
        filing: Option<Filed>,
    },
    RenameFolder {
        id: ItemId,
        name: String,
    },
    DeleteFolder {
        id: ItemId,
        name: String,
    },
    /// A Spotify playlist or album to bring over to the streaming account, from a pasted link
    /// or a file picked from Spotify's data export or a CSV.
    Spotify,
}

impl Edit {
    fn title(&self) -> SharedString {
        match self {
            Self::Create { .. } => t!("playlist-create-title"),
            Self::Details(_) => t!("playlist-edit-title"),
            Self::Delete(_) => t!("playlist-delete-title"),
            Self::Again { .. } => t!("playlist-again-title"),
            Self::CreateFolder { .. } => t!("folder-create-title"),
            Self::RenameFolder { .. } => t!("folder-rename-title"),
            Self::DeleteFolder { .. } => t!("folder-delete-title"),
            Self::Spotify => t!("spotify-import-title"),
        }
    }

    /// The question under the title of a dialog that only asks to go ahead.
    fn detail(&self) -> Option<SharedString> {
        match self {
            Self::Delete(playlist) => Some(t!("confirm-delete-named", name = &playlist.name)),
            Self::Again { playlist, .. } => {
                Some(t!("playlist-again-confirm", name = &playlist.name))
            }
            Self::DeleteFolder { name, .. } => Some(t!("folder-delete-confirm", name = name)),
            Self::Spotify => Some(t!("spotify-import-detail")),
            _ => None,
        }
    }

    /// The name the field starts with and the Fluent key of its hint.
    fn name(&self) -> (String, &'static str) {
        match self {
            Self::Details(playlist) => (playlist.name.clone(), "playlist-name-placeholder"),
            Self::CreateFolder { .. } => (String::new(), "folder-name-placeholder"),
            Self::RenameFolder { name, .. } => (name.clone(), "folder-name-placeholder"),
            Self::Spotify => (String::new(), "spotify-import-link-placeholder"),
            _ => (String::new(), "playlist-name-placeholder"),
        }
    }

    /// Whether the dialog only asks to go ahead, with no field to fill.
    fn plain(&self) -> bool {
        matches!(
            self,
            Self::Delete(_) | Self::Again { .. } | Self::DeleteFolder { .. }
        )
    }

    fn deletes(&self) -> bool {
        matches!(self, Self::Delete(_) | Self::DeleteFolder { .. })
    }

    fn confirm(&self) -> SharedString {
        match self {
            Self::Again { .. } => t!("playlist-again-add"),
            Self::Spotify => t!("spotify-import-start"),
            _ if self.deletes() => t!("common-delete"),
            _ => t!("common-save"),
        }
    }
}

pub(crate) struct PlaylistEditor {
    edit: Option<Edit>,
    name: Entity<Input>,
    /// What saving does to the cover, which the preview already shows.
    cover: CoverEdit,
    /// Whether a playlist brought over from Spotify is kept up to date from then on.
    follow: bool,
    picking: Option<Task<()>>,
    focus: ModalFocus,
}

struct Installed(Entity<PlaylistEditor>);

impl Global for Installed {}

impl PlaylistEditor {
    pub fn entity(cx: &mut App) -> Entity<Self> {
        if cx.try_global::<Installed>().is_none() {
            let editor = cx.new(|cx| Self {
                edit: None,
                name: cx.new(|cx| Input::new("playlist-name-placeholder", cx)),
                cover: CoverEdit::Keep,
                follow: false,
                picking: None,
                focus: ModalFocus::new(cx),
            });
            cx.set_global(Installed(editor));
        }
        cx.global::<Installed>().0.clone()
    }

    pub fn open(edit: Edit, window: &mut Window, cx: &mut App) {
        let editor = Self::entity(cx);
        editor.update(cx, |this, cx| this.show(edit, window, cx));
    }

    fn show(&mut self, mut edit: Edit, window: &mut Window, cx: &mut Context<Self>) {
        // a guest keeps no playlists on the service, so a blank one starts out as a local one
        if let Edit::Create { addition, shelf } = &mut edit
            && addition.is_empty()
            && Sonora::global(cx).session.read(cx).guest()
        {
            *shelf = Shelf::Local;
        }
        let (name, hint) = edit.name();
        self.cover = CoverEdit::Keep;
        self.picking = None;
        self.name.update(cx, |input, cx| {
            input.set_text(name, cx);
            input.set_hint(hint, cx);
        });
        match edit.plain() {
            true => self.focus.take_own(window, cx),
            false => {
                let target = self.name.read(cx).focus_handle(cx);
                self.focus.take(&target, window, cx);
            }
        }
        self.edit = Some(edit);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edit = None;
        self.picking = None;
        self.focus.release(window, cx);
        cx.notify();
    }

    /// Asks for a picture and shows it in the preview once it passes a quick check. A file
    /// that fails says why in a toast and leaves the cover as it was.
    fn choose_cover(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        self.picking = Some(cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let checked = cx
                .background_spawn({
                    let path = path.clone();
                    async move { music::cover::check_file(&path) }
                })
                .await;
            this.update(cx, |this, cx| {
                match checked {
                    Ok(()) => this.cover = CoverEdit::Replace(path),
                    Err(unusable) => Toasts::show(Outcome::Failed, cover_problem(unusable), cx),
                }
                this.picking = None;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Asks for Spotify's data export, one of its JSON files or a CSV, and starts bringing what
    /// it holds over once one is picked.
    fn choose_spotify_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        self.close(window, cx);
        self.picking = Some(cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |this, cx| {
                this.picking = None;
                let library = Sonora::global(cx).library.clone();
                library.update(cx, |library, cx| {
                    library.import_spotify(SpotifySource::File(path), false, cx);
                });
            })
            .ok();
        }));
    }

    fn choose_shelf(&mut self, chosen: Shelf, cx: &mut Context<Self>) {
        if let Some(Edit::Create { shelf, .. }) = &mut self.edit {
            *shelf = chosen;
            cx.notify();
        }
    }

    /// Takes the cover off on saving, or only drops the picked picture when the playlist shows
    /// the provider's own cover, since there is nothing of the listener's to take off then.
    fn remove_cover(&mut self, origin: &CoverOrigin, cx: &mut Context<Self>) {
        self.cover = match origin.removable() {
            true => CoverEdit::Remove,
            false => CoverEdit::Keep,
        };
        cx.notify();
    }

    /// The cover the preview shows for `playlist` as the library knows it now: the picked file,
    /// the cover the playlist falls back to once its own is removed, and otherwise its current
    /// cover. A fallback the provider only reveals on saving shows as no cover.
    fn preview(&self, playlist: &Playlist) -> Option<SharedString> {
        match (&self.cover, &playlist.cover_origin) {
            (CoverEdit::Replace(path), _) => Some(format!("file://{}", path.display()).into()),
            (CoverEdit::Remove, CoverOrigin::Own { fallback }) => fallback.clone().map(Into::into),
            (CoverEdit::Remove, _) => None,
            (CoverEdit::Keep, _) => playlist.cover.clone().map(Into::into),
        }
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.edit.take() else {
            return;
        };
        self.focus.release(window, cx);
        let name = self.name.read(cx).text().trim().to_owned();
        let library = Sonora::global(cx).library.clone();

        match edit {
            Edit::Create {
                addition,
                shelf: Shelf::Local,
            } if !name.is_empty() => crate::shared::local::create_playlist(name, addition, cx),
            Edit::Create { addition, shelf } if !name.is_empty() => {
                library.update(cx, |library, cx| {
                    library.create_playlist(name, addition, shelf, cx);
                })
            }
            Edit::Details(playlist) => {
                let renamed = (!name.is_empty() && name != playlist.name).then_some(name);
                let cover = std::mem::replace(&mut self.cover, CoverEdit::Keep);
                library.update(cx, |library, cx| {
                    library.edit_playlist(playlist.id, renamed, cover, cx);
                })
            }
            Edit::Delete(playlist) => library.update(cx, |library, cx| {
                library.delete_playlist(playlist.id, cx);
            }),
            Edit::Again {
                playlist,
                track,
                leaving,
            } => library.update(cx, |library, cx| match leaving {
                Some(leaving) => library.move_to_playlist(playlist.id, track, leaving, cx),
                None => library.add_to_playlist(playlist.id, track, cx),
            }),
            Edit::CreateFolder {
                shelf,
                parent,
                filing,
            } if !name.is_empty() => library.update(cx, |library, cx| {
                library.create_folder(shelf, name, parent, filing, cx);
            }),
            Edit::RenameFolder { id, name: was } if !name.is_empty() && name != was => {
                library.update(cx, |library, cx| library.rename_folder(id, name, cx))
            }
            Edit::DeleteFolder { id, .. } => {
                library.update(cx, |library, cx| library.delete_folder(id, cx))
            }
            Edit::Spotify if !name.is_empty() => match SpotifySource::link(&name) {
                Some(source) => {
                    let follow = self.follow;
                    library.update(cx, |library, cx| library.import_spotify(source, follow, cx))
                }
                None => {
                    Toasts::show(Outcome::Failed, "spotify-import-not-a-list", cx);
                    // The dialog stays open with what was pasted, so it can be fixed.
                    self.show(Edit::Spotify, window, cx);
                    self.name.update(cx, |input, cx| input.set_text(name, cx));
                }
            },
            _ => {}
        }
        cx.notify();
    }
}

impl PlaylistEditor {
    /// The cover preview with its buttons beside the name field. The cover buttons show only
    /// where the provider takes a cover.
    /// The playlist's name as a form of one field. Enter and Escape go on to the dialog around it.
    fn name_form(&self, cx: &App) -> Form {
        Form::new("playlist-name-form").field(Field::new(&self.name, cx))
    }

    /// Where a blank new playlist goes, the streaming account or the local files. It shows only
    /// for one that is blank, since songs already picked decide it for themselves.
    fn shelves(&self, edit: &Edit, cx: &mut Context<Self>) -> Option<Div> {
        let Edit::Create { addition, shelf } = edit else {
            return None;
        };
        let session = Sonora::global(cx).session.read(cx);
        let provider = session
            .provider_name()
            .filter(|_| session.authenticated())?;
        if !addition.is_empty() {
            return None;
        }
        let chosen = *shelf;
        let options = [
            (SharedString::from(provider), Shelf::Streaming),
            (t!("common-local-files"), Shelf::Local),
        ];
        let bar = TabBar::segmented(
            "playlist-shelf",
            options.map(|(label, option)| (option, label)),
            chosen,
            cx.listener(|this, option: &Shelf, _, cx| this.choose_shelf(*option, cx)),
        )
        .name(t!("playlist-create-shelf"))
        .flex_none();
        // The modal sets each child in a block that would stretch the bar to its full width.
        Some(div().flex().child(bar))
    }

    /// What else the dialog for a blank new playlist offers. The local shelf takes a playlist
    /// from a folder of music, and from a playlist file once a music folder is there. When the
    /// dialog offers a choice of shelf, they show only while the local one is chosen. A streaming shelf
    /// whose provider files playlists into folders takes a new folder instead, and a streaming
    /// account other than Spotify takes a playlist brought over from Spotify. The dialog that
    /// brings one over offers a file instead of a link. The buttons take a row of their own that
    /// wraps, so a long translation never squeezes the title.
    fn imports(&self, edit: &Edit, choosing: bool, cx: &mut Context<Self>) -> Option<Div> {
        let button = |id, icon, label| Button::new(id).outline().small().icon(icon).label(label);
        if let Edit::Spotify = edit {
            let file = button(
                "spotify-import-file",
                "icons/file-music.svg",
                t!("spotify-import-file"),
            )
            .on_click(cx.listener(|this, _, window, cx| this.choose_spotify_file(window, cx)));
            let on = self.follow;
            let follow = Checkbox::new("spotify-import-follow", on)
                .label(t!("spotify-import-follow"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.follow = !on;
                    cx.notify();
                }));
            return Some(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_3()
                    .child(follow)
                    .child(file),
            );
        }
        let Edit::Create { addition, shelf } = edit else {
            return None;
        };
        if !addition.is_empty() {
            return None;
        }
        let shelf = *shelf;
        let session = Sonora::global(cx).session.read(cx);
        let set_up = !session.local_paths().is_empty();
        let importable = shelf.local() || (set_up && !choosing);
        let filing = session.features_of(shelf).has::<dyn FolderEdits>();
        let spotify = !shelf.local()
            && session.authenticated()
            && !session.guest()
            && session.provider_slug() != Some("spotify");
        let import = |id, icon, label, run: fn(&mut App)| {
            button(id, icon, label).on_click(cx.listener(move |this, _, window, cx| {
                this.close(window, cx);
                run(cx);
            }))
        };
        let mut offered = match (importable, filing) {
            (true, _) => set_up
                .then(|| {
                    import(
                        "import-playlist",
                        "icons/file-music.svg",
                        t!("menu-import-playlist"),
                        crate::shared::local::import_playlist,
                    )
                })
                .into_iter()
                .chain([import(
                    "playlist-from-folder",
                    "icons/folder-open.svg",
                    t!("menu-playlist-from-folder"),
                    crate::shared::local::playlist_from_folder,
                )])
                .collect(),
            (false, true) => vec![
                button(
                    "create-folder",
                    "icons/folder-plus.svg",
                    t!("menu-new-folder"),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    let edit = Edit::CreateFolder {
                        shelf,
                        parent: None,
                        filing: None,
                    };
                    this.show(edit, window, cx);
                })),
            ],
            (false, false) => Vec::new(),
        };
        if spotify {
            offered.push(
                button(
                    "spotify-import",
                    "icons/download.svg",
                    t!("spotify-import-open"),
                )
                .on_click(cx.listener(|this, _, window, cx| this.show(Edit::Spotify, window, cx))),
            );
        }
        if offered.is_empty() {
            return None;
        }
        Some(div().flex().flex_wrap().gap_2().children(offered))
    }

    fn details(&self, playlist: &Playlist, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let features = Sonora::global(cx)
            .session
            .read(cx)
            .features_of(Shelf::of(&playlist.id));
        let covers = features.has::<dyn PlaylistCovers>();
        let library = Sonora::global(cx).library.read(cx);
        let current = library.playlist(&playlist.id).unwrap_or(playlist);
        let preview = self.preview(current);
        let origin = current.cover_origin.clone();
        let removable = !features.has::<FixedCovers>()
            && match self.cover {
                CoverEdit::Keep => origin.removable(),
                CoverEdit::Replace(_) => true,
                CoverEdit::Remove => false,
            };
        div()
            .flex()
            .gap(theme.metrics.pad)
            .child(
                Artwork::new(preview)
                    .size(theme.metrics.cover)
                    .corner_radius(theme.radius)
                    .fallback(PinKind::Playlist.icon())
                    .flex_none(),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(self.name_form(cx))
                    .when(covers, |column| {
                        column.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    Button::new("choose-playlist-cover")
                                        .outline()
                                        .small()
                                        .icon("icons/image.svg")
                                        .label(t!("playlist-cover-choose"))
                                        .disabled(self.picking.is_some())
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.choose_cover(cx)),
                                        ),
                                )
                                .when(removable, |row| {
                                    row.child(
                                        Button::new("remove-playlist-cover")
                                            .ghost()
                                            .small()
                                            .icon("icons/image-off.svg")
                                            .label(t!("playlist-cover-remove"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.remove_cover(&origin, cx)
                                            })),
                                    )
                                }),
                        )
                    }),
            )
    }
}

impl Overlay for PlaylistEditor {
    fn open(&self, _: &Window, _: &App) -> bool {
        self.edit.is_some()
    }
}

impl Render for PlaylistEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(edit) = self.edit.clone() else {
            return div().into_any_element();
        };
        let theme = *cx.theme();
        let shelves = self.shelves(&edit, cx);
        let imports = self.imports(&edit, shelves.is_some(), cx);
        let width = theme.metrics.cover * 2.8;
        // The cover preview sits beside the name field, so the dialog widens by the preview and
        // its gap to keep the field as wide as the one in the dialog that creates a playlist.
        let width = match &edit {
            Edit::Details(_) => width + theme.metrics.cover + theme.metrics.pad,
            _ => width,
        };

        Modal::new("playlist-editor", edit.title())
            .focus(self.focus.handle())
            .w(width)
            .when_some(edit.detail(), Modal::detail)
            .when_some(shelves, Modal::child)
            .map(|modal| match &edit {
                Edit::Details(playlist) => modal.child(self.details(playlist, cx)),
                _ if edit.plain() => modal,
                _ => modal.child(self.name_form(cx)),
            })
            .when_some(imports, Modal::child)
            .action(
                Button::new("cancel-playlist-edit")
                    .ghost()
                    .label(t!("common-cancel"))
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .action(
                Button::new("apply-playlist-edit")
                    .when_else(
                        edit.deletes(),
                        |button| button.destructive(),
                        |button| button.primary(),
                    )
                    .label(edit.confirm())
                    .on_click(cx.listener(|this, _, window, cx| this.apply(window, cx))),
            )
            .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .on_submit(cx.listener(|this, _, window, cx| this.apply(window, cx)))
            .into_any_element()
    }
}
