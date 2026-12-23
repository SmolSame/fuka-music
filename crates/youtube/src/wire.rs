use std::time::Duration;

use music::{
    Album, AlbumDetail, Artist, ArtistProfile, ArtistRef, ItemId, Playlist, PlaylistDetail,
    ReleaseType, Track, TrackId, UserProfile,
};

/// The longer edge of a large cover, wide enough for the fullscreen player on a 2x display.
const COVER_LARGE: u32 = 1200;

/// A song as YouTube Music lists it. Only an album listing knows the song's place, so the track
/// and disc numbers stay unknown here and [`album_detail`] sets them.
pub fn track(source: ytmusic::Track) -> Track {
    let artists = source
        .artists
        .iter()
        .map(|artist| artist.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let artist_refs = source
        .artists
        .into_iter()
        .map(|artist| ArtistRef {
            name: artist.name,
            id: artist.id.map(ItemId::provider),
            channel: artist.channel,
        })
        .collect();
    Track {
        id: source.video_id.map(TrackId::Provider),
        name: source.title,
        playable: source.available,
        artists: artists.into(),
        artist_refs,
        album: source
            .album
            .as_ref()
            .map(|album| album.name.as_str())
            .unwrap_or_default()
            .into(),
        // YouTube Music names a song's own artists only
        album_artist: Default::default(),
        album_id: source
            .album
            .and_then(|album| album.id)
            .map(ItemId::provider),
        cover: cover(&source.thumbnails).map(Into::into),
        duration: source.duration.unwrap_or(Duration::ZERO),
        added_at: None,
        popularity: 0,
        explicit: source.explicit,
        ..Track::default()
    }
}

pub fn album(source: ytmusic::Album) -> Album {
    let artists = source
        .artists
        .iter()
        .map(|artist| artist.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    Album {
        id: ItemId::provider(source.browse_id),
        name: source.title,
        artists,
        artist_refs: source
            .artists
            .into_iter()
            .map(|artist| ArtistRef {
                name: artist.name,
                id: artist.id.map(ItemId::provider),
                channel: artist.channel,
            })
            .collect(),
        cover: cover(&source.thumbnails),
        cover_large: cover_large(&source.thumbnails),
        release_type: release_type(source.kind),
        year: source.year.unwrap_or(0),
        track_count: source.track_count.unwrap_or(0),
        release_date: music::ReleaseDate::from_parts(source.year.unwrap_or_default(), 0, 0),
        label: String::new(),
        copyrights: Vec::new(),
        added_at: None,
    }
}

pub fn album_detail(source: ytmusic::AlbumDetail) -> AlbumDetail {
    let album = album(source.album);
    let release_date = music::ReleaseDate::from_parts(album.year, 0, 0);
    let tracks = source
        .tracks
        .into_iter()
        .enumerate()
        .map(|(index, item)| Track {
            release_date,
            track_number: index as u32 + 1,
            disc_number: 1,
            ..track(item)
        })
        .collect();
    AlbumDetail {
        album,
        tracks,
        release_at: None,
    }
}

pub fn playlist(source: ytmusic::Playlist, owned: bool, public: bool) -> Playlist {
    Playlist {
        revision: None,
        id: ItemId::provider(source.id),
        name: source.title,
        owner: source.author.unwrap_or_default(),
        owner_id: String::new(),
        owned: owned || source.owned,
        collaborative: false,
        blend: false,
        public: source.public.unwrap_or(public),
        cover: cover(&source.thumbnails),
        cover_origin: music::CoverOrigin::Unknown,
        track_count: source.track_count.unwrap_or(0),
        modified_at: None,
        read_only: false,
    }
}

pub fn playlist_detail(source: ytmusic::PlaylistDetail) -> PlaylistDetail {
    let owned = source.playlist.owned;
    let public = source.public;
    let tracks = source.tracks.into_iter().map(track).collect();
    PlaylistDetail {
        playlist: playlist(source.playlist, owned, public),
        tracks,
        continuation: source.continuation,
    }
}

pub fn playlist_page(source: ytmusic::PlaylistPage) -> (Vec<Track>, Option<String>) {
    let tracks = source.tracks.into_iter().map(track).collect();
    (tracks, source.continuation)
}

pub fn artist(source: ytmusic::Artist) -> Artist {
    let top_tracks = source.top_tracks.into_iter().map(track).collect();
    let albums = source
        .albums
        .into_iter()
        .chain(source.singles)
        .map(album)
        .collect();
    Artist {
        name: source.name,
        upcoming_release: None,
        cover_large: cover_large(&source.thumbnails),
        // YouTube's header picture is also the artist's portrait, so the page washes the portrait
        // out behind the hero instead of showing the same picture twice.
        banner: None,
        biography: source.description,
        monthly_listeners: None,
        followers: None,
        top_tracks,
        albums,
    }
}

pub fn artist_profile(source: &ytmusic::Artist) -> ArtistProfile {
    ArtistProfile {
        name: source.name.clone(),
        cover_large: cover_large(&source.thumbnails),
        biography: source.description.clone(),
    }
}

pub fn profile(source: ytmusic::Profile) -> UserProfile {
    UserProfile {
        avatar: source
            .thumbnails
            .last()
            .map(|thumbnail| thumbnail.url.clone()),
        id: source.email.unwrap_or_else(|| source.name.clone()),
        display_name: source.name,
    }
}

fn release_type(kind: ytmusic::AlbumKind) -> ReleaseType {
    match kind {
        ytmusic::AlbumKind::Album => ReleaseType::Album,
        ytmusic::AlbumKind::Single => ReleaseType::Single,
        ytmusic::AlbumKind::Ep => ReleaseType::Ep,
        ytmusic::AlbumKind::Compilation => ReleaseType::Compilation,
    }
}

pub fn cover(thumbnails: &[ytmusic::Thumbnail]) -> Option<String> {
    thumbnails.last().map(|thumb| thumb.url.clone())
}

/// The largest thumbnail, asked of Google's image server at `COVER_LARGE` on its longer edge
/// when the api offers less. YouTube Music hands out 544 pixels at most, though the server
/// scales the same picture to any size.
pub fn cover_large(thumbnails: &[ytmusic::Thumbnail]) -> Option<String> {
    thumbnails
        .last()
        .map(|thumb| resized(&thumb.url, COVER_LARGE))
}

/// The edge past which a listed picture of a video is too small, as they come 360 pixels tall at
/// the most and often less.
const LISTED_FRAME: u32 = 360;

/// The large picture of the video a listed one is of, 1280 by 720, or `None` when `url` is not a
/// video's usual picture. Old videos have none and answer with an error.
fn large_frame(url: &str) -> Option<String> {
    let (video, file) = url
        .strip_prefix("https://i.ytimg.com/vi/")?
        .split_once('/')?;
    let usual = ["hq720", "hqdefault", "mqdefault", "sddefault", "default"]
        .iter()
        .any(|name| {
            file.strip_prefix(name)
                .is_some_and(|rest| rest.starts_with(".jpg"))
        });
    let named = !video.is_empty()
        && video
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
    (usual && named).then(|| format!("https://i.ytimg.com/vi/{video}/hq720.jpg"))
}

/// Names the size of a cover that suits `edge`: a smaller one of Google's, or the large picture
/// of a video drawn bigger than the listed one is. `None` keeps the cover as it is.
pub fn thumbnail_at(url: &str, edge: u32) -> Option<String> {
    match large_frame(url) {
        Some(large) => (edge > LISTED_FRAME).then_some(large),
        None => shrunk(url, edge),
    }
}

/// Where to ask for the cover at `url` to fill `edge`, best first. Old videos have no large
/// picture, so the listed one follows it.
pub fn covers(url: &str, edge: u32) -> Vec<String> {
    let listed = resized(url, edge);
    match thumbnail_at(&listed, edge) {
        Some(large) if large_frame(&listed).is_some() => vec![large, listed],
        Some(fitted) => vec![fitted],
        None => vec![listed],
    }
}

/// Shrinks matching width and height options or a longest-side option on a Google cover URL.
/// Without `-c` the server fits the picture inside that square rather than cropping it, so the
/// side leaves room for a wide one. Returns `None` if no smaller size covers `edge`.
fn shrunk(url: &str, edge: u32) -> Option<String> {
    let (base, options) = url.rsplit_once('=')?;
    let host = base.strip_prefix("https://")?.split('/').next()?;
    if !(host.ends_with(".googleusercontent.com") || host.ends_with(".ggpht.com"))
        || base.contains('?')
        || options.contains(['/', '?', '&'])
    {
        return None;
    }
    let size = |prefix: char| {
        options
            .split('-')
            .find_map(|option| option.strip_prefix(prefix)?.parse::<u32>().ok())
    };
    let current = match (size('w'), size('h'), size('s')) {
        (Some(width), Some(height), None) if width == height => width,
        (None, None, Some(longer)) => longer,
        _ => return None,
    };
    let side = match options.split('-').any(|option| option == "c") {
        true => music::cover::thumbnail_side(edge, current)?,
        false => music::cover::fitted_thumbnail_side(edge, current)?,
    };
    let options = options
        .split('-')
        .map(|option| {
            let sized = ['w', 'h', 's'].into_iter().find(|prefix| {
                option
                    .strip_prefix(*prefix)
                    .is_some_and(|value| value.parse::<u32>().is_ok())
            });
            match sized {
                Some(prefix) => format!("{prefix}{side}"),
                None => option.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join("-");
    Some(format!("{base}={options}"))
}

/// Rewrites the `=w<width>-h<height>` options of a googleusercontent url so its longer edge is
/// at least `edge`, keeping the aspect and every other option. Any other url, or one already
/// that large, comes back unchanged.
pub fn resized(url: &str, edge: u32) -> String {
    let Some((base, options)) = url.rsplit_once('=') else {
        return url.to_owned();
    };
    if !base.contains(".googleusercontent.com/") {
        return url.to_owned();
    }
    let size = |prefix: char| {
        options
            .split('-')
            .find_map(|option| option.strip_prefix(prefix)?.parse::<u32>().ok())
    };
    let (Some(width), Some(height)) = (size('w'), size('h')) else {
        return url.to_owned();
    };
    let longer = width.max(height);
    if longer == 0 || longer >= edge {
        return url.to_owned();
    }
    let scale = |side: u32| u64::from(side) * u64::from(edge) / u64::from(longer);
    let numeric = |option: &str, prefix: char| {
        option
            .strip_prefix(prefix)
            .is_some_and(|value| value.parse::<u32>().is_ok())
    };
    let options = options
        .split('-')
        .map(|option| {
            if numeric(option, 'w') {
                format!("w{}", scale(width))
            } else if numeric(option, 'h') {
                format!("h{}", scale(height))
            } else {
                option.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("-");
    format!("{base}={options}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_drawn_large_asks_for_its_large_picture() {
        let listed = "https://i.ytimg.com/vi/LoK17z6xDwI/hqdefault.jpg?sqp=-oaymwEW&rs=AMzJL3l6";
        let large = Some("https://i.ytimg.com/vi/LoK17z6xDwI/hq720.jpg");
        assert_eq!(thumbnail_at(listed, 704).as_deref(), large);
        assert_eq!(thumbnail_at(listed, 192), None);
        // a tall picture of a short is another picture, and a playlist's own is no video's
        let tall = "https://i.ytimg.com/vi/LoK17z6xDwI/oardefault.jpg?sqp=-oaymwEW";
        assert_eq!(thumbnail_at(tall, 704), None);
        let playlist = "https://i.ytimg.com/pl_c/PLwBnYkSZTLg/studio_square_thumbnail.jpg";
        assert_eq!(thumbnail_at(playlist, 704), None);
    }

    /// Only a video's large picture may be missing, so only that one has another to fall back on.
    #[test]
    fn a_large_picture_of_a_video_has_the_listed_one_behind_it() {
        let listed = "https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg?sqp=-oaymwEW&rs=AMzJL3l6";
        let large = "https://i.ytimg.com/vi/jNQXAC9IVRw/hq720.jpg";
        assert_eq!(covers(listed, 1080), [large, listed]);
        assert_eq!(covers(listed, 144), [listed]);
        assert_eq!(covers("file:///covers/a", 1080), ["file:///covers/a"]);
        let song = covers(
            "https://lh3.googleusercontent.com/cover=w60-h60-l90-rj",
            1080,
        );
        assert_eq!(song.len(), 1);
    }

    /// A square size the server fits a picture into leaves room for a wide one, as a longest
    /// side does, while one it crops to asks for the edge alone.
    #[test]
    fn a_square_size_without_a_crop_leaves_room_for_a_wide_picture() {
        let at = |options: &str| {
            thumbnail_at(
                &format!("https://lh3.googleusercontent.com/cover={options}"),
                64,
            )
        };
        let shrunk =
            |options: &str| Some(format!("https://lh3.googleusercontent.com/cover={options}"));
        assert_eq!(at("w544-h544-l90-rj"), shrunk("w128-h128-l90-rj"));
        assert_eq!(at("w544-h544-c-l90-rj"), shrunk("w64-h64-c-l90-rj"));
        assert_eq!(at("s544"), shrunk("s128"));
        assert_eq!(at("s544-c"), shrunk("s64-c"));
        assert_eq!(at("w544-h306-l90-rj"), None);
    }
}
