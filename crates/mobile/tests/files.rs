//! Playlists of music files, which need neither a sign-in, a network nor an audio output.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fuka_mobile::{Account, Core, Failure, Listener, Now, Shelf};

struct Deaf;

impl Listener for Deaf {
    fn on_now(&self, _: Now) {}
    fn on_queue(&self) {}
    fn on_trouble(&self, _: String, _: bool) {}
    fn on_token_wanted(&self, _: String) {}
    fn on_home(&self, _: Vec<Shelf>) {}
    fn on_accounts(&self, _: Vec<Account>) {}
    fn on_downloads(&self) {}
}

fn open(folder: &Path) -> Core {
    Core::new(
        folder.join("data").display().to_string(),
        folder.join("cache").display().to_string(),
        Arc::new(Deaf),
    )
    .expect("a core")
}

/// A tenth of a second of silence.
fn silence(path: &Path) -> String {
    let samples = vec![0u8; 8820];
    let mut file = b"RIFF".to_vec();
    file.extend((36 + samples.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x44\xac\0\0\x88\x58\x01\0\x02\0\x10\0data");
    file.extend((samples.len() as u32).to_le_bytes());
    file.extend(samples);
    std::fs::write(path, file).expect("a file");
    path.display().to_string()
}

/// Waits for the core outside any runtime, since it ends its own when it is dropped.
fn wait<T>(work: impl Future<Output = T>) -> T {
    tokio::runtime::Runtime::new()
        .expect("a runtime")
        .block_on(work)
}

#[test]
fn keeps_a_playlist_of_files_without_an_account() {
    let folder: PathBuf = std::env::temp_dir().join(format!("fuka-files-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("music")).expect("a folder");
    let paths: Vec<String> = ["one", "two", "three"]
        .iter()
        .map(|name| silence(&folder.join("music").join(format!("{name}.wav"))))
        .collect();
    let names = |songs: &[fuka_mobile::Song]| -> Vec<String> {
        songs.iter().map(|song| song.title.clone()).collect()
    };

    let core = open(&folder);
    let notes = folder.join("notes.txt").display().to_string();
    std::fs::write(&notes, "no music").expect("a file");
    let made = wait(core.create_local_playlist("Mine".to_owned(), vec![paths[0].clone(), notes]))
        .expect("a playlist");
    assert_eq!((made.added, made.skipped), (1, 1));
    wait(core.add_files(made.id.clone(), paths[1..].to_vec())).expect("more songs");
    let page = wait(core.playlist(made.id.clone())).expect("the playlist");
    assert!(page.local && page.editable);
    assert!(page.songs.iter().all(|song| song.local && song.playable));
    assert_eq!(names(&page.songs), ["one", "two", "three"]);
    drop(core);

    // the files are in no library folder, and are found again all the same
    let core = open(&folder);
    let page = wait(core.playlist(made.id.clone())).expect("the playlist");
    assert_eq!(names(&page.songs), ["one", "two", "three"]);

    let seen: Vec<String> = page
        .songs
        .iter()
        .filter_map(|song| song.id.clone())
        .collect();
    let wanted = vec![seen[2].clone(), seen[0].clone(), seen[1].clone()];
    wait(core.reorder_local_playlist(made.id.clone(), seen.clone(), wanted)).expect("a new order");
    wait(core.remove_from_playlist(made.id.clone(), seen[0].clone())).expect("one song less");
    wait(core.rename_local_playlist(made.id.clone(), "Ours".to_owned())).expect("a new name");
    let page = wait(core.playlist(made.id.clone())).expect("the playlist");
    assert_eq!(page.title, "Ours");
    assert_eq!(names(&page.songs), ["three", "two"]);

    let listed = wait(core.local_playlists()).expect("the playlists");
    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].name.as_str(), listed[0].songs), ("Ours", 2));
    wait(core.delete_local_playlist(made.id)).expect("none left");
    assert!(
        wait(core.local_playlists())
            .expect("the playlists")
            .is_empty()
    );
    assert!(Path::new(&paths[0]).exists(), "the files stay");

    // YouTube's own still ask for a sign-in
    assert!(matches!(wait(core.playlists()), Err(Failure::SignedOut)));
    drop(core);
    std::fs::remove_dir_all(&folder).ok();
}
