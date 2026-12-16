//! Downloads a song from YouTube as a guest and plays it with the network said to be gone. It
//! needs a network and an audio output, so it runs only when asked for:
//!
//! ```sh
//! cargo test --package mobile --test offline -- --ignored --nocapture
//! ```

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fuka_mobile::{Account, Core, DownloadState, Listener, Now, Phase, Shelf};

struct Deaf;

impl Listener for Deaf {
    fn on_now(&self, _: Now) {}
    fn on_queue(&self) {}
    fn on_trouble(&self, title: String, stopped: bool) {
        eprintln!("trouble: {title:?}, stopped: {stopped}");
    }
    fn on_token_wanted(&self, _: String) {}
    fn on_home(&self, _: Vec<Shelf>) {}
    fn on_accounts(&self, _: Vec<Account>) {}
    fn on_downloads(&self) {}
}

async fn until(what: &str, patience: Duration, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < patience, "{what} took too long");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    eprintln!("{what} after {:?}", started.elapsed());
}

#[tokio::test]
#[ignore = "needs YouTube and an audio output"]
async fn a_downloaded_song_plays_without_a_network() {
    let folder: PathBuf = std::env::temp_dir().join(format!("fuka-offline-{}", std::process::id()));
    let text = |path: PathBuf| path.display().to_string();
    let core = Core::new(
        text(folder.join("data")),
        text(folder.join("cache")),
        Arc::new(Deaf),
    )
    .expect("a core");
    core.sign_in_as_guest().await.expect("a guest");
    let album = core
        .search("Daft Punk Discovery".to_owned())
        .await
        .expect("results");
    let songs: Vec<_> = album.songs.into_iter().take(2).collect();
    let ids: Vec<String> = songs.iter().filter_map(|song| song.id.clone()).collect();

    // a network that counts its data holds the downloads back
    core.set_network(true, true);
    core.download(songs.clone());
    tokio::time::sleep(Duration::from_secs(1)).await;
    let waiting = core.downloads();
    assert!(
        waiting
            .songs
            .iter()
            .all(|row| row.state == DownloadState::Waiting)
    );

    core.set_network(true, false);
    until("downloaded", Duration::from_secs(90), || {
        core.downloads()
            .songs
            .iter()
            .all(|row| row.state == DownloadState::Done)
    })
    .await;
    assert!(core.download_progress().is_none());
    until("the covers are kept", Duration::from_secs(20), || {
        let page = core.downloads();
        page.songs.iter().all(|row| {
            let cover = row.song.cover.as_deref().unwrap_or_default();
            cover.starts_with("file://")
        })
    })
    .await;
    eprintln!("{ids:?} take {} bytes", core.downloaded_bytes());

    // nothing of the session is left, as when the app opens on a plane
    core.set_network(false, false);
    assert!(core.open_offline());
    let kept = core.downloads().songs.into_iter().map(|row| row.song);
    core.play(kept.collect(), 0, None);
    until("playing", Duration::from_secs(5), || {
        core.now().phase == Phase::Playing
    })
    .await;

    // stopping after this song leaves the next one ready at its start
    core.stop_after_this(true);
    let first = core.now().song.expect("a song").id;
    core.seek(core.now().duration_ms - 3_000);
    until("rested", Duration::from_secs(15), || {
        core.now().phase == Phase::Paused
    })
    .await;
    let now = core.now();
    assert_ne!(now.song.expect("the next song").id, first);
    assert_eq!((now.position_ms, now.last), (0, false));

    for id in ids {
        core.remove_download(id);
    }
    assert_eq!(core.downloads().songs.len(), 0);
    // the core brings a runtime of its own, which cannot be dropped inside this one
    tokio::task::spawn_blocking(move || drop(core)).await.ok();
    std::fs::remove_dir_all(folder).ok();
}
