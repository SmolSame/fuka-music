//! Brings the settings, sign-ins and data of an installed Sonora over to Fuka the first time Fuka
//! starts. Everything is copied and nothing of Sonora's is changed, so both keep working side by
//! side.

use std::fs;
use std::path::Path;

use anyhow::{Context as _, Result};
use rusqlite::{Connection, OpenFlags};

const FROM: &str = "sonora";
const TO: &str = "fuka";
/// The app state, copied through SQLite so a copy made while Sonora runs is still whole.
const DATABASE: &str = "state.sqlite";
/// What either settings file is called. They go last with the database, since finding one of these
/// in Fuka's folder is what says the folder was brought over already.
const SETTINGS: [&str; 2] = ["settings.toml", "settings.json"];
/// What the cache and the running app keep in the same folder on systems that have only one.
/// Fuka makes its own.
const LEFT: [&str; 11] = [
    "cache.sqlite",
    "cache.sqlite-shm",
    "cache.sqlite-wal",
    "state.sqlite-shm",
    "state.sqlite-wal",
    "images",
    "mosaics",
    "updates",
    "webview2",
    "widevine",
    "sonora.log",
];
/// The folder of downloaded tracks. They never change once written, so they are linked rather than
/// copied where the disk can, which takes no room.
const DOWNLOADS: &str = "downloads";

/// Copies Sonora's settings and data folders to Fuka's when Fuka has none. It has to run before
/// anything opens either. A failure is logged, and Fuka then starts with what it got.
pub fn adopt_sonora() {
    for root in [dirs::config_dir(), dirs::data_local_dir()]
        .into_iter()
        .flatten()
    {
        match adopt(&root.join(FROM), &root.join(TO)) {
            Ok(true) => log::info!("storage: brought sonora's {} over", root.display()),
            Ok(false) => {}
            Err(error) => log::warn!(
                "storage: cannot bring sonora's {} over: {error:#}",
                root.display()
            ),
        }
    }
}

/// Copies what `from` holds and `to` does not, and says whether there was anything to do.
fn adopt(from: &Path, to: &Path) -> Result<bool> {
    let settled = |name: &str| to.join(name).exists();
    if !from.is_dir() || settled(DATABASE) || SETTINGS.into_iter().any(settled) {
        return Ok(false);
    }
    make_like(from, to)?;

    let mut last = Vec::new();
    for entry in fs::read_dir(from).context("cannot read the folder")? {
        let entry = entry.context("cannot read the folder")?;
        let name = entry.file_name();
        let known = name.to_str().unwrap_or_default();
        if LEFT.contains(&known) {
            continue;
        }
        if known == DATABASE || SETTINGS.contains(&known) {
            last.push(entry.path());
            continue;
        }
        copy(&entry.path(), &to.join(&name), known == DOWNLOADS)?;
    }
    for path in last {
        let name = path.file_name().context("a file has no name")?;
        match name == DATABASE {
            true => copy_database(&path, &to.join(name))?,
            false => copy(&path, &to.join(name), false)?,
        }
    }
    Ok(true)
}

/// Copies a file or a whole folder, leaving anything `to` already holds alone. With `link` files
/// are hard-linked where the disk allows it.
fn copy(from: &Path, to: &Path, link: bool) -> Result<()> {
    if from.is_dir() {
        make_like(from, to)?;
        for entry in fs::read_dir(from).context("cannot read a folder")? {
            let entry = entry.context("cannot read a folder")?;
            copy(&entry.path(), &to.join(entry.file_name()), link)?;
        }
        return Ok(());
    }
    // a socket or a dangling link is nothing to bring over
    if to.exists() || !from.is_file() || (link && fs::hard_link(from, to).is_ok()) {
        return Ok(());
    }
    fs::copy(from, to)
        .map(drop)
        .with_context(|| format!("cannot copy {}", from.display()))
}

/// Makes the folder `to` with the permissions of `from`, so the sign-ins stay private.
fn make_like(from: &Path, to: &Path) -> Result<()> {
    if to.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(to).with_context(|| format!("cannot create {}", to.display()))?;
    let permissions = fs::metadata(from)
        .context("cannot read a folder's permissions")?
        .permissions();
    fs::set_permissions(to, permissions).context("cannot set a folder's permissions")
}

/// Copies the database as one transaction sees it, with what its write-ahead log still holds. The
/// copy takes its name only once it is whole.
fn copy_database(from: &Path, to: &Path) -> Result<()> {
    let partial = to.with_extension("partial");
    fs::remove_file(&partial).ok();
    let target = partial.to_str().context("the path is not valid text")?;
    Connection::open_with_flags(from, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .and_then(|source| source.execute("VACUUM INTO ?", [target]))
        .context("cannot copy the app state")?;
    fs::rename(&partial, to).context("cannot keep the copied app state")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sonora(root: &Path) -> Connection {
        let from = root.join(FROM);
        fs::create_dir_all(from.join("accounts/youtube")).unwrap();
        fs::write(from.join("accounts/youtube/cookies"), "secret").unwrap();
        fs::write(from.join("settings.json"), "{}").unwrap();
        fs::write(from.join("cache.sqlite"), "cache").unwrap();
        let state = Connection::open(from.join(DATABASE)).unwrap();
        state
            .execute_batch(
                "PRAGMA journal_mode=WAL; CREATE TABLE flags (key TEXT); INSERT INTO flags VALUES ('kept');",
            )
            .unwrap();
        state
    }

    #[test]
    fn brings_everything_over_while_sonora_has_the_database_open() {
        let root = tempfile::tempdir().unwrap();
        let _running = sonora(root.path());
        let (from, to) = (root.path().join(FROM), root.path().join(TO));
        #[cfg(unix)]
        fs::set_permissions(
            from.join("accounts"),
            std::os::unix::fs::PermissionsExt::from_mode(0o700),
        )
        .unwrap();

        assert!(adopt(&from, &to).unwrap());

        assert_eq!(
            fs::read_to_string(to.join("accounts/youtube/cookies")).unwrap(),
            "secret"
        );
        assert!(to.join("settings.json").exists());
        assert!(!to.join("cache.sqlite").exists());
        let kept: String = Connection::open(to.join(DATABASE))
            .unwrap()
            .query_row("SELECT key FROM flags", [], |row| row.get(0))
            .unwrap();
        assert_eq!(kept, "kept");
        assert!(from.join("accounts/youtube/cookies").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(to.join("accounts"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o700);
        }
    }

    #[test]
    fn leaves_a_folder_fuka_already_uses_alone() {
        let root = tempfile::tempdir().unwrap();
        let _running = sonora(root.path());
        let (from, to) = (root.path().join(FROM), root.path().join(TO));
        fs::create_dir_all(&to).unwrap();
        fs::write(to.join("settings.toml"), "mine").unwrap();

        assert!(!adopt(&from, &to).unwrap());

        assert_eq!(
            fs::read_to_string(to.join("settings.toml")).unwrap(),
            "mine"
        );
        assert!(!to.join("accounts").exists());
    }
}
