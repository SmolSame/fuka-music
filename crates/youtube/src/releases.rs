//! Recent releases of the artists the listener follows.
//!
//! YouTube Music has no page for this, so each artist's discography is read, which says only the
//! year, and then the day of every release recent enough to matter. A day never changes, so it is
//! kept on disk and asked for once. Google blocks a network that asks too much at a time, so few
//! requests run at once, and after a block nothing is asked for a while.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use futures::{StreamExt as _, TryStreamExt as _, stream};
use jiff::civil::Date;
use music::{Album, ArtistCatalogue, ReleaseDate};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use ytmusic::{Client, NetworkBlocked, YtMusic};

use crate::wire;

/// How many requests run at once, over every artist being read.
const AT_ONCE: usize = 4;
/// How many releases of one artist are dated. Labels and reissue series list hundreds a year, and
/// the newest come first.
const DATED: usize = 24;
/// How long nothing is asked after Google blocked the network.
const BLOCKED: Duration = Duration::from_secs(10 * 60);
/// What the label's own description of a release calls its day.
const RELEASED: &str = "Released on:";

/// The release days read so far, and what keeps the reading slow.
pub(crate) struct Releases {
    /// Where the days are kept between runs.
    file: Option<PathBuf>,
    /// The day of each release by its playlist, empty for one that names none.
    days: Mutex<Option<HashMap<String, String>>>,
    turns: Semaphore,
    blocked: Mutex<Option<Instant>>,
}

impl Releases {
    pub fn new(file: Option<PathBuf>) -> Self {
        Self {
            file,
            days: Mutex::new(None),
            turns: Semaphore::new(AT_ONCE),
            blocked: Mutex::new(None),
        }
    }

    /// The releases of each of `artists` from `since` on, one answer per artist in order.
    pub async fn since(
        &self,
        api: &YtMusic,
        artists: &[String],
        since: Date,
    ) -> Vec<Result<(ArtistCatalogue, bool)>> {
        let answers = stream::iter(artists.to_vec())
            .map(|artist| async move { self.artist(api, &artist, since).await })
            .buffered(AT_ONCE)
            .collect()
            .await;
        self.keep();
        answers
    }

    /// The artist's releases from `since` on, and whether there are older ones.
    async fn artist(
        &self,
        api: &YtMusic,
        artist: &str,
        since: Date,
    ) -> Result<(ArtistCatalogue, bool)> {
        let listed = self
            .ask(api.discography(artist))
            .await
            .with_context(|| format!("cannot load the discography of artist {artist}"))?;
        let recent = |album: &ytmusic::Album| {
            album
                .year
                .is_some_and(|year| year >= i32::from(since.year()))
        };
        let mut older = listed.iter().any(|album| !recent(album));
        let dated: Vec<Option<Album>> = stream::iter(listed.into_iter().filter(recent).take(DATED))
            .map(|album| self.dated(api, album))
            .buffered(AT_ONCE)
            .try_collect()
            .await?;
        let mut albums = Vec::new();
        for album in dated.into_iter().flatten() {
            let day = album.release_date.and_then(ReleaseDate::full_day);
            match day.is_some_and(|day| day < since) {
                true => older = true,
                false => albums.push(album),
            }
        }
        let catalogue = ArtistCatalogue {
            albums,
            ..ArtistCatalogue::default()
        };
        Ok((catalogue, older))
    }

    /// `album` with the day it came out, or `None` when YouTube does not say.
    async fn dated(&self, api: &YtMusic, album: ytmusic::Album) -> Result<Option<Album>> {
        let Some(playlist) = album.playlist_id.clone() else {
            return Ok(None);
        };
        let known = self.days().get(&playlist).cloned();
        let day = match known {
            Some(day) => day,
            None => {
                // signed out, so opening hundreds of releases stays off the account
                let page = self
                    .ask(api.execute_with(
                        "next",
                        Client::Web,
                        json!({ "playlistId": playlist }),
                        false,
                    ))
                    .await
                    .with_context(|| format!("cannot read the release day of {playlist}"))?;
                let day = released(&page, album.year)
                    .map(|day| day.to_string())
                    .unwrap_or_default();
                self.days().insert(playlist, day.clone());
                day
            }
        };
        Ok(ReleaseDate::parse(&day).map(|day| Album {
            release_date: Some(day),
            ..wire::album(album)
        }))
    }

    /// Waits for a turn and runs `request`, unless Google turned the network away lately.
    async fn ask<T>(&self, request: impl Future<Output = Result<T>>) -> Result<T> {
        let _turn = self.turns.acquire().await.context("no turn to ask in")?;
        if lock(&self.blocked).is_some_and(|at| at.elapsed() < BLOCKED) {
            bail!("google blocked this network a moment ago, so nothing is asked for now");
        }
        request.await.inspect_err(|error| {
            if error.is::<NetworkBlocked>() {
                *lock(&self.blocked) = Some(Instant::now());
            }
        })
    }

    /// The days read so far, out of the file the first time.
    fn days(&self) -> Days<'_> {
        let mut days = lock(&self.days);
        if days.is_none() {
            let kept = self
                .file
                .as_ref()
                .and_then(|file| std::fs::read(file).ok())
                .and_then(|body| serde_json::from_slice(&body).ok());
            *days = Some(kept.unwrap_or_default());
        }
        Days(days)
    }

    fn keep(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let body = serde_json::to_vec(&*self.days());
        let kept = body
            .map_err(anyhow::Error::from)
            .and_then(|body| Ok(std::fs::write(file, body)?));
        if let Err(error) = kept {
            log::warn!("youtube: cannot keep the release days: {error:#}");
        }
    }
}

/// The days behind their lock, once they are read.
struct Days<'a>(MutexGuard<'a, Option<HashMap<String, String>>>);

impl std::ops::Deref for Days<'_> {
    type Target = HashMap<String, String>;

    fn deref(&self) -> &Self::Target {
        static NONE: std::sync::LazyLock<HashMap<String, String>> =
            std::sync::LazyLock::new(HashMap::new);
        self.0.as_ref().unwrap_or(&NONE)
    }
}

impl std::ops::DerefMut for Days<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.get_or_insert_default()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The day the release on the watch page `page` came out. The label's own day comes first. The
/// day YouTube shows can be one off for its time zone, so it only stands in when the label names
/// none, or names that of an earlier edition, which `listed`, the year in the discography, tells.
fn released(page: &Value, listed: Option<i32>) -> Option<ReleaseDate> {
    let label = find(page, &|_, text| {
        let (_, after) = text.split_once(RELEASED)?;
        full(ReleaseDate::parse(after.split_whitespace().next()?)?)
    });
    let shown = find(page, &|key, text| {
        (key == "simpleText" || key == "content" || key == "dateText").then(|| spelled(text))?
    });
    let listed = listed.and_then(|year| u32::try_from(year).ok());
    [label, shown]
        .into_iter()
        .flatten()
        .find(|day| Some(day.year()) == listed)
        .or(label)
        .or(shown)
}

fn full(day: ReleaseDate) -> Option<ReleaseDate> {
    day.full_day().map(|_| day)
}

/// The first answer `read` has for any text in `value`, with the key the text stands under.
fn find<T>(value: &Value, read: &impl Fn(&str, &str) -> Option<T>) -> Option<T> {
    match value {
        Value::Object(fields) => fields.iter().find_map(|(key, value)| match value {
            Value::String(text) => read(key, text),
            value => find(value, read),
        }),
        Value::Array(items) => items.iter().find_map(|value| find(value, read)),
        _ => None,
    }
}

/// Reads a day as YouTube spells it in English, such as `Sep 24, 2026` or
/// `Premiered Sep 24, 2026`, and nothing else.
fn spelled(text: &str) -> Option<ReleaseDate> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut words = text.split_whitespace().rev();
    let year: i32 = words.next()?.parse().ok()?;
    let day: i32 = words.next()?.strip_suffix(',')?.parse().ok()?;
    let month = words.next()?;
    let month = MONTHS.iter().position(|name| *name == month)?;
    if words.count() > 1 {
        return None;
    }
    full(ReleaseDate::from_parts(year, month as i32 + 1, day)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(description: &str, shown: &str) -> Value {
        json!({ "contents": [
            { "dateText": { "simpleText": shown } },
            { "attributedDescription": { "content": description } },
        ] })
    }

    fn day(text: &str) -> Option<ReleaseDate> {
        ReleaseDate::parse(text)
    }

    #[test]
    fn the_label_s_day_comes_before_the_one_shown() {
        let page = page(
            "Provided to YouTube\n\nReleased on: 2026-09-25\n\nAuto",
            "Sep 24, 2026",
        );
        assert_eq!(released(&page, Some(2026)), day("2026-09-25"));
    }

    #[test]
    fn a_reissue_takes_the_day_of_its_own_year() {
        let page = page("Released on: 1999-03-01", "Nov 19, 2026");
        assert_eq!(released(&page, Some(2026)), day("2026-11-19"));
    }

    #[test]
    fn a_page_without_a_day_has_none() {
        assert_eq!(
            released(&page("No day here", "3 weeks ago"), Some(2026)),
            None
        );
    }

    #[test]
    fn only_a_spelled_day_is_read() {
        assert_eq!(spelled("Premiered Nov 19, 2026"), day("2026-11-19"));
        assert_eq!(spelled("A song from Nov 19, 2026"), None);
        assert_eq!(spelled("2026"), None);
    }
}
