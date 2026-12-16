//! Reads public lists from the live Spotify. Each needs only a few requests:
//!
//! ```sh
//! cargo test --package transfer --test live -- --ignored --nocapture
//! ```

use transfer::{ListKind, Trouble, spotify};

async fn read(link: &str) -> transfer::List {
    rustls::crypto::ring::default_provider()
        .install_default()
        .ok();
    let list = spotify::fetch(link).await.expect("a list");
    eprintln!(
        "{:?} {:?}: {} songs, {} skipped, truncated: {}",
        list.kind,
        list.name,
        list.songs.len(),
        list.skipped,
        list.truncated
    );
    for song in list.songs.iter().take(2) {
        eprintln!("  {} by {}", song.song.title, song.song.artists.join(", "));
    }
    list
}

#[tokio::test]
#[ignore = "asks the live Spotify"]
async fn a_public_album_reads() {
    let list = read("https://open.spotify.com/album/2noRn2Aes5aoNVsU6iWThc").await;
    assert_eq!(list.kind, ListKind::Album);
    assert_eq!(list.songs.len(), 14);
}

/// The page itself holds the first 100 songs, and the rest comes from the web player's api.
#[tokio::test]
#[ignore = "asks the live Spotify"]
async fn a_playlist_longer_than_its_page_reads_whole() {
    let list = read("https://open.spotify.com/playlist/37i9dQZF1DX4UtSsGT1Sbe").await;
    assert_eq!(list.kind, ListKind::Playlist);
    assert!(list.songs.len() > 100 && !list.truncated);
}

#[tokio::test]
#[ignore = "asks the live Spotify"]
async fn a_list_that_is_not_there_says_so() {
    rustls::crypto::ring::default_provider()
        .install_default()
        .ok();
    let error = spotify::fetch("https://open.spotify.com/playlist/0000000000000000000000")
        .await
        .expect_err("no list");
    assert_eq!(Trouble::of(&error), Some(Trouble::Private));
}
