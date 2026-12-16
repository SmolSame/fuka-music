//! The release days YouTube Music gives for artists, read signed out.

use std::sync::Arc;

use anyhow::Result;
use music::features::NewReleases as _;
use youtube::YouTubeClient;
use ytmusic::YtMusic;

/// Taylor Swift, BLACKPINK and Sơn Tùng M-TP: a long catalog, a label act and a regional one.
const ARTISTS: [&str; 3] = [
    "UCPC0L1d253x-KuMNwa05TpA",
    "UCkbbMCA40i18i7UdjayMPAg",
    "UC3muIvzjhubNpJ4Pn_0kCQw",
];

#[tokio::test]
#[ignore = "asks the live YouTube Music"]
async fn youtube_dates_the_releases_of_artists() -> Result<()> {
    let client = YouTubeClient::new(Arc::new(YtMusic::anonymous()));
    let ids = ARTISTS.map(str::to_owned);
    let since = jiff::civil::date(2025, 6, 1);
    let started = std::time::Instant::now();
    for (id, answer) in ids
        .iter()
        .zip(client.releases_since(&ids, since, false).await?)
    {
        match answer {
            Ok((found, older)) => {
                println!("{id}: {} releases, older: {older}", found.albums.len());
                for album in &found.albums {
                    let day = album.release_date.map(|day| day.to_string());
                    println!("  {} {}", day.unwrap_or_default(), album.name);
                }
            }
            Err(error) => println!("{id}: {error:#}"),
        }
    }
    println!("took {:?}", started.elapsed());
    Ok(())
}
