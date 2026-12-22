mod link;
mod navigation;

pub use link::Link;
pub use navigation::{Navigation, NavigationEvent};

use gpui::{App, AppContext as _, Entity, Global, SharedString};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryTab {
    Songs,
    Albums,
    Playlists,
    Artists,
}

impl LibraryTab {
    /// The glyph of what the tab lists, the same one a pin of that kind falls back to.
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Songs => ui::PinKind::Song.icon(),
            Self::Albums => ui::PinKind::Album.icon(),
            Self::Playlists => ui::PinKind::Playlist.icon(),
            Self::Artists => ui::PinKind::Artist.icon(),
        }
    }
}

/// A row the sidebar can hide from Settings. The four library pages are rows of their own,
/// each opening its page of the merged streaming and local library. History and Settings always
/// sit in the account menu, so their rows are optional and stay out of the sidebar until asked for.
/// Radio follows the library rows, but only while there is a station to play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavEntry {
    Home,
    /// The provider's page of what its editors picked as new, labelled Editors' Picks and shown
    /// only where the provider has one.
    New,
    Search,
    Songs,
    Albums,
    Artists,
    Playlists,
    Radio,
    History,
    Releases,
    Settings,
    Pins,
}

impl NavEntry {
    pub const ALL: [Self; 12] = [
        Self::Home,
        Self::Search,
        Self::New,
        Self::Releases,
        Self::History,
        Self::Settings,
        Self::Songs,
        Self::Albums,
        Self::Artists,
        Self::Playlists,
        Self::Radio,
        Self::Pins,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::New => "new",
            Self::Search => "search",
            Self::Songs => "songs",
            Self::Albums => "albums",
            Self::Artists => "artists",
            Self::Playlists => "playlists",
            Self::Radio => "radio",
            Self::History => "history",
            Self::Releases => "releases",
            Self::Settings => "settings",
            Self::Pins => "sidebar-pins",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Home => "nav-home",
            Self::New => "nav-new",
            Self::Search => "nav-search",
            Self::Songs => "nav-songs",
            Self::Albums => "nav-albums",
            Self::Artists => "nav-artists",
            Self::Playlists => "nav-playlists",
            Self::Radio => "nav-radio",
            Self::History => "nav-history",
            Self::Releases => "nav-releases",
            Self::Settings => "nav-settings",
            Self::Pins => "nav-pinned",
        }
    }

    /// Whether the row stays out of the sidebar until the listener adds it, rather than showing
    /// until hidden.
    pub fn optional(self) -> bool {
        matches!(self, Self::Settings)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Search,
    History,
    Songs,
    Albums,
    Playlists,
    Artists,
}

impl Screen {
    pub const ALL: [Self; 7] = [
        Self::Home,
        Self::Search,
        Self::Songs,
        Self::Albums,
        Self::Artists,
        Self::Playlists,
        Self::History,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Search => "search",
            Self::History => "history",
            Self::Songs => "songs",
            Self::Albums => "albums",
            Self::Playlists => "playlists",
            Self::Artists => "artists",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Home => "nav-home",
            Self::Search => "nav-search",
            Self::History => "nav-history",
            Self::Songs => "nav-songs",
            Self::Albums => "nav-albums",
            Self::Playlists => "nav-playlists",
            Self::Artists => "nav-artists",
        }
    }

    /// The screen a stored id names. The local music screen joined Songs, so its old id opens there.
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "imported" => Some(Self::Songs),
            id => Self::ALL.into_iter().find(|screen| screen.id() == id),
        }
    }

    pub fn destination(self) -> Destination {
        match self {
            Self::Home => Destination::Home,
            Self::Search => Destination::Search,
            Self::History => Destination::History,
            Self::Songs => Destination::Library(LibraryTab::Songs),
            Self::Albums => Destination::Library(LibraryTab::Albums),
            Self::Playlists => Destination::Library(LibraryTab::Playlists),
            Self::Artists => Destination::Library(LibraryTab::Artists),
        }
    }
}

/// One page of settings. The first sixteen are sections of the tabs, each tab showing its sections
/// one after another on one scrolling page, and the rest are drill-ins that open from a row
/// on their parent page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPage {
    Providers,
    General,
    Appearance,
    PlayerBar,
    NowPlaying,
    Lyrics,
    Playback,
    Sound,
    Storage,
    Discord,
    Scrobbling,
    /// Playing on other devices, and listening together.
    Devices,
    About,
    Keybinds,
    Screensaver,
    LiquidGlass,
    LyricsSources,
    MusicFolders,
    RadioStations,
    Accounts,
}

impl SettingsPage {
    /// Every page, the sections first and the drill-ins after them.
    pub const ALL: [Self; 20] = [
        Self::Providers,
        Self::General,
        Self::Appearance,
        Self::PlayerBar,
        Self::NowPlaying,
        Self::Lyrics,
        Self::Playback,
        Self::Sound,
        Self::Storage,
        Self::Discord,
        Self::Scrobbling,
        Self::Devices,
        Self::About,
        Self::Keybinds,
        Self::Screensaver,
        Self::LiquidGlass,
        Self::LyricsSources,
        Self::MusicFolders,
        Self::RadioStations,
        Self::Accounts,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Providers => "providers",
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::PlayerBar => "player-bar",
            Self::NowPlaying => "now-playing",
            Self::Lyrics => "lyrics",
            Self::Playback => "playback",
            Self::Sound => "sound",
            Self::Storage => "storage",
            Self::Discord => "discord",
            Self::Scrobbling => "scrobbling",
            Self::Devices => "devices",
            Self::About => "about",
            Self::Keybinds => "keybinds",
            Self::LyricsSources => "lyrics-sources",
            Self::MusicFolders => "music-folders",
            Self::RadioStations => "radio-stations",
            Self::Accounts => "accounts",
            Self::Screensaver => "screensaver",
            Self::LiquidGlass => "liquid-glass",
        }
    }

    /// The Fluent key of the page's name.
    pub fn key(self) -> &'static str {
        match self {
            Self::Providers => "settings-page-providers",
            Self::General => "settings-page-general",
            Self::Appearance => "settings-page-appearance",
            Self::PlayerBar => "settings-page-player-bar",
            Self::NowPlaying => "settings-page-now-playing",
            Self::Lyrics => "settings-page-lyrics",
            Self::Playback => "settings-page-playback",
            Self::Sound => "settings-page-sound",
            Self::Storage => "settings-page-storage",
            Self::Discord => "settings-page-discord",
            Self::Scrobbling => "settings-page-scrobbling",
            Self::Devices => "settings-page-devices",
            Self::About => "settings-page-about",
            Self::Keybinds => "settings-page-keybinds",
            Self::LyricsSources => "settings-lyrics-sources",
            Self::MusicFolders => "settings-music-folders",
            Self::RadioStations => "settings-radio-stations",
            Self::Accounts => "settings-accounts",
            Self::Screensaver => "screensaver-title",
            Self::LiquidGlass => "settings-liquid",
        }
    }

    /// The page a drill-in returns to, or `None` for a section of a tab.
    pub fn parent(self) -> Option<Self> {
        match self {
            Self::LyricsSources => Some(Self::Lyrics),
            Self::MusicFolders | Self::RadioStations | Self::Accounts => Some(Self::Providers),
            _ => None,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.id() == id)
    }

    /// The tab the page shows in. A drill-in belongs to its parent's tab.
    pub fn tab(self) -> SettingsTab {
        match self {
            Self::General => SettingsTab::General,
            Self::Providers | Self::MusicFolders | Self::RadioStations | Self::Accounts => {
                SettingsTab::Sources
            }
            Self::Storage => SettingsTab::Storage,
            Self::Appearance => SettingsTab::Appearance,
            Self::LiquidGlass => SettingsTab::LiquidGlass,
            Self::PlayerBar | Self::NowPlaying => SettingsTab::Player,
            Self::Screensaver => SettingsTab::Screensaver,
            Self::Lyrics | Self::LyricsSources => SettingsTab::Lyrics,
            Self::Playback => SettingsTab::Playback,
            Self::Sound => SettingsTab::Sound,
            Self::Discord | Self::Scrobbling | Self::Devices => SettingsTab::Integrations,
            Self::Keybinds => SettingsTab::Keybinds,
            Self::About => SettingsTab::About,
        }
    }
}

/// One tab of settings. A tab is one scrolling page of its sections, each under its own title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Sources,
    Storage,
    Appearance,
    LiquidGlass,
    Player,
    Screensaver,
    Lyrics,
    Playback,
    Sound,
    Integrations,
    Keybinds,
    About,
}

/// The tabs in the order they are listed, under the Fluent key of the heading each run stands
/// under.
pub const SETTINGS_INDEX: [(&str, &[SettingsTab]); 4] = [
    (
        "settings-index-app",
        &[
            SettingsTab::General,
            SettingsTab::Sources,
            SettingsTab::Storage,
        ],
    ),
    (
        "settings-index-look",
        &[
            SettingsTab::Appearance,
            SettingsTab::LiquidGlass,
            SettingsTab::Player,
            SettingsTab::Screensaver,
            SettingsTab::Lyrics,
        ],
    ),
    (
        "settings-index-listening",
        &[SettingsTab::Playback, SettingsTab::Sound],
    ),
    (
        "settings-index-more",
        &[
            SettingsTab::Integrations,
            SettingsTab::Keybinds,
            SettingsTab::About,
        ],
    ),
];

impl SettingsTab {
    /// Every tab, in the order they are listed.
    pub const ALL: [Self; 13] = [
        Self::General,
        Self::Sources,
        Self::Storage,
        Self::Appearance,
        Self::LiquidGlass,
        Self::Player,
        Self::Screensaver,
        Self::Lyrics,
        Self::Playback,
        Self::Sound,
        Self::Integrations,
        Self::Keybinds,
        Self::About,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Sources => "sources",
            Self::Storage => "storage",
            Self::Appearance => "appearance",
            Self::LiquidGlass => "liquid-glass",
            Self::Player => "player",
            Self::Screensaver => "screensaver",
            Self::Lyrics => "lyrics",
            Self::Playback => "playback",
            Self::Sound => "sound",
            Self::Integrations => "integrations",
            Self::Keybinds => "keybinds",
            Self::About => "about",
        }
    }

    /// The Fluent key of the tab's name.
    pub fn key(self) -> &'static str {
        match self {
            Self::General => "settings-page-general",
            Self::Sources => "settings-page-providers",
            Self::Storage => "settings-page-storage",
            Self::Appearance => "settings-page-appearance",
            Self::LiquidGlass => "settings-liquid",
            Self::Player => "settings-tab-player",
            Self::Screensaver => "screensaver-title",
            Self::Lyrics => "settings-page-lyrics",
            Self::Playback => "settings-page-playback",
            Self::Sound => "settings-page-sound",
            Self::Integrations => "settings-tab-integrations",
            Self::Keybinds => "settings-page-keybinds",
            Self::About => "settings-page-about",
        }
    }

    /// The icon before the tab's name, and beside a search result found in it.
    pub fn icon(self) -> &'static str {
        match self {
            Self::General => "icons/settings.svg",
            Self::Sources => "icons/library-big.svg",
            Self::Storage => "icons/download.svg",
            Self::Appearance => "icons/palette.svg",
            Self::LiquidGlass => "icons/sparkles.svg",
            Self::Player => "icons/disc-3.svg",
            Self::Screensaver => "icons/moon.svg",
            Self::Lyrics => "icons/mic-vocal.svg",
            Self::Playback => "icons/play.svg",
            Self::Sound => "icons/volume-2.svg",
            Self::Integrations => "icons/link.svg",
            Self::Keybinds => "icons/keyboard.svg",
            Self::About => "icons/info.svg",
        }
    }

    /// The pages the tab shows, top to bottom. The first is the one the tab opens on.
    pub fn sections(self) -> &'static [SettingsPage] {
        match self {
            Self::General => &[SettingsPage::General],
            Self::Sources => &[SettingsPage::Providers],
            Self::Storage => &[SettingsPage::Storage],
            Self::Appearance => &[SettingsPage::Appearance],
            Self::LiquidGlass => &[SettingsPage::LiquidGlass],
            Self::Player => &[SettingsPage::PlayerBar, SettingsPage::NowPlaying],
            Self::Screensaver => &[SettingsPage::Screensaver],
            Self::Lyrics => &[SettingsPage::Lyrics],
            Self::Playback => &[SettingsPage::Playback],
            Self::Sound => &[SettingsPage::Sound],
            Self::Integrations => &[
                SettingsPage::Discord,
                SettingsPage::Scrobbling,
                SettingsPage::Devices,
            ],
            Self::Keybinds => &[SettingsPage::Keybinds],
            Self::About => &[SettingsPage::About],
        }
    }

    /// The page the tab opens on, at its top.
    pub fn lead(self) -> SettingsPage {
        self.sections()[0]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Home,
    History,
    /// The new releases of the followed artists, day by day.
    Releases,
    Library(LibraryTab),
    Album(SharedString),
    Song(SharedString),
    Playlist(SharedString),
    /// A folder of playlists, by the id its provider's library gives it.
    Folder(SharedString),
    Artist(SharedString),
    User(SharedString),
    Genre(SharedString),
    /// The provider's page of what its editors picked as new.
    Picks,
    /// A shelf of the provider's home feed in full, by the provider's id of the shelf.
    Shelf(SharedString),
    /// The internet radio stations Sonora and the signed-in server keep.
    Radio,
    Search,
    Settings(SettingsPage),
    /// The equalizer's own settings page, opened from Sound.
    Equalizer,
    /// The song playing as a page between the sidebars, with its cover large.
    NowPlaying,
    /// The song playing over the whole window.
    Fullscreen,
    /// The page that arranges the title bar, the sidebar and the player bar. The bars stand
    /// ready to take and give up items for as long as it shows.
    Customize,
}

impl From<&ui::Pin> for Destination {
    fn from(pin: &ui::Pin) -> Self {
        let id = SharedString::from(pin.id.clone());
        match pin.kind {
            ui::PinKind::Album => Destination::Album(id),
            ui::PinKind::Artist => Destination::Artist(id),
            ui::PinKind::Playlist => Destination::Playlist(id),
            ui::PinKind::Folder => Destination::Folder(id),
            ui::PinKind::Song => Destination::Song(id),
            ui::PinKind::Liked => Destination::Library(LibraryTab::Songs),
            ui::PinKind::Station => Destination::Radio,
        }
    }
}

impl Destination {
    /// Whether the sidebar row leading to `self` is lit while `other` is open. Every settings page
    /// lights the one Settings row, and every other row is lit only on its own page.
    pub fn same_section(&self, other: &Destination) -> bool {
        (self.in_settings() && other.in_settings()) || self == other
    }

    /// Whether this destination is a settings page, the equalizer included.
    pub fn in_settings(&self) -> bool {
        matches!(self, Destination::Settings(_) | Destination::Equalizer)
    }

    /// The settings page a drill-in's back button returns to. Only drill-ins have one.
    pub fn parent(&self) -> Option<Destination> {
        match self {
            Destination::Equalizer => Some(Destination::Settings(SettingsPage::Sound)),
            Destination::Settings(page) => page.parent().map(Destination::Settings),
            _ => None,
        }
    }

    /// The tabbed page this destination belongs to: the page itself, or a drill-in's parent.
    pub fn settings_page(&self) -> Option<SettingsPage> {
        match self {
            Destination::Equalizer => Some(SettingsPage::Sound),
            Destination::Settings(page) => Some(page.parent().unwrap_or(*page)),
            _ => None,
        }
    }

    /// Whether this page shows provider data that Refresh can load again. Settings, search and
    /// the fullscreen player have nothing to reload, so they get no refresh button.
    pub fn refreshes(&self) -> bool {
        !matches!(
            self,
            Destination::Search
                | Destination::Settings(_)
                | Destination::Equalizer
                | Destination::NowPlaying
                | Destination::Fullscreen
                | Destination::Customize
        )
    }
}

#[derive(Clone)]
struct Router(Entity<Navigation>);

impl Global for Router {}

pub fn init(start: Destination, cx: &mut App) {
    let navigation = cx.new(|_| Navigation::new(start));
    cx.set_global(Router(navigation));
}

pub fn trail(cx: &App) -> Entity<Navigation> {
    cx.global::<Router>().0.clone()
}

pub fn navigate(destination: Destination, cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.go(destination, cx));
}

/// Replaces the current destination so Back and Forward do not revisit a page that disappeared.
pub fn replace(destination: Destination, cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.replace(destination, cx));
}

pub fn back(cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.back(cx));
}

/// Opens the page of the song playing, or leaves it when it is the page on show.
pub fn toggle_now_playing(cx: &mut App) {
    match trail(cx).read(cx).current() {
        Destination::NowPlaying => back(cx),
        _ => navigate(Destination::NowPlaying, cx),
    }
}

pub fn forward(cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.forward(cx));
}

/// Steps up from a drill-in to `parent`, going back when it is the page before so the history
/// holds no loop, and replacing the drill-in otherwise.
pub fn up(parent: Destination, cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.up(parent, cx));
}

/// Opens settings on the page they last showed, or on General the first time.
pub fn open_settings(cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.open_settings(cx));
}
