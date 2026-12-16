//! Reads real playlists from YouTube Music as a guest. Run with
//! `cargo test -p youtube --test live -- --ignored --nocapture`.

use std::sync::Arc;

use music::MusicApi as _;
use youtube::YouTubeClient;
use ytmusic::YtMusic;

#[tokio::test]
#[ignore = "asks YouTube"]
async fn a_list_with_a_queue_and_no_page_opens() {
    let api = Arc::new(YtMusic::anonymous());
    // the mix YouTube makes around one song has no page of its own
    let mix = "RDAMVMkJQP7kiw5Fk";
    let page = api.playlist_page(mix).await;
    println!("its page: {:?}", page.err());
    let detail = YouTubeClient::new(api)
        .playlist(mix)
        .await
        .expect("the mix opens");
    println!("{:?}: {} songs", detail.playlist.name, detail.tracks.len());
    assert!(!detail.tracks.is_empty());
}

#[tokio::test]
#[ignore = "asks YouTube"]
async fn playlists_of_music_videos_open() {
    let client = YouTubeClient::new(Arc::new(YtMusic::anonymous()));
    let found = client.search_playlists("music video playlist").await;
    for playlist in found.expect("playlists").into_iter().take(6) {
        let started = std::time::Instant::now();
        let detail = client.playlist(playlist.id.as_str()).await;
        let songs = detail.map(|detail| detail.tracks.len());
        println!("{}: {songs:?} in {:?}", playlist.name, started.elapsed());
        assert!(songs.is_ok());
    }
}
