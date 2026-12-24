<div align="center">

<img src="./.github/readme-icon.svg" alt="" width="60" height="60">

<h1>Fuka™</h1>

### Music from the deep

A light, native music player for YouTube Music, Spotify, SoundCloud and your own files.

**[Download for Windows, macOS, Linux and Android](https://github.com/SmolSame/fuka-music/releases/latest)**

Free and open source · no ads · no account needed for YouTube Music

</div>

<div align="center">
  <img src="./.github/screenshots/playlist.webp" alt="An album under liquid glass: its cover runs up behind the clear sidebars, and the player bar floats over the songs" width="100%">
  <br>
  <img src="./.github/screenshots/now-playing.webp" alt="Now playing: a large cover, the queue beside it and a seek bar of water with a shark's fin" width="49.5%">
  <img src="./.github/screenshots/screensaver.webp" alt="The screensaver: a sea at night with the moon, a shark's fin and a handwritten clock" width="49.5%">
  <br>
  <img src="./.github/screenshots/home.webp" alt="The home page in the light theme, with liquid glass" width="32.8%">
  <img src="./.github/screenshots/search.webp" alt="Search results: the best match, songs, albums and artists" width="32.8%">
  <img src="./.github/screenshots/settings.webp" alt="The settings: a list of pages, and four modes from Light to Beautiful" width="32.8%">
</div>

## Why Fuka

- **It is light.** A native app, not a web page in a box. On our Linux machine it takes
  about 200 MB while you browse and play, and hands a good part of that back once you leave it be.
- **It costs nothing.** YouTube Music and SoundCloud play for free, and so do your own files. Only
  Spotify asks for Premium.
- **Your Spotify playlists come along.** Paste a public link and Fuka builds the same playlist on
  the service you use. It can add new songs every day.
- **Songs flow into each other.** Crossfade works at the end of a song and when you pick another.
- **It looks like the music.** The seek bar is water with a shark's fin riding it. Turn on liquid
  glass, and the whole app floats as clear panes over the cover.
- **It is set up in one press.** Pick Light, Balanced or Beautiful, as in a game, or tune
  everything yourself. Settings that work the computer harder say so.
- **You decide what plays.** Block a song or an artist, and radio, shuffle and playlists pass over
  them. Playback runs from 0.5× to 2× with the pitch kept, except on Spotify.
- **It goes with you.** The Android app has the same look, liquid glass and crossfade. It plays
  downloads offline, and playlists of the music files on your phone without any account.

<div align="center">
  <img src="./.github/screenshots/android-player.webp" alt="The Android player in the colours of the cover" width="26%">
  <img src="./.github/screenshots/android-home.webp" alt="The Android app's home page" width="26%">
  <img src="./.github/screenshots/android-player-dark.webp" alt="The Android player in a dark theme" width="26%">
</div>

> [!IMPORTANT]
> **Fuka is not a piracy tool.** It does not export decrypted streams, licenses or keys, and it
> does not get around subscriptions. If a service asks for one to play its tracks, so does Fuka.

## Installation

Downloads are on the [releases page](https://github.com/SmolSame/fuka-music/releases):

| | File | |
| --- | --- | --- |
| Linux | `fuka-*-x86_64.AppImage` | Make it executable and run it. It updates itself. |
| Windows 10 and 11 | `Fuka-Setup.exe` | It updates itself. The `portable` file runs without installing, and does not. |
| macOS 11 and later | `fuka-*-macos.dmg` | For Apple silicon and Intel. Drag Fuka to Applications. It updates itself. |
| Android 10 and later | `fuka-*-android.apk` | A new version installs over the old one. |

The Windows files are not signed, so SmartScreen warns about an unknown publisher. *More info* and
then *Run anyway* starts them.

The macOS app is not notarized, so macOS refuses to open it the first time. Open *System Settings*,
then *Privacy & Security*, and press *Open Anyway* next to Fuka.

<details>
<summary><b>Building from source</b></summary>

Fuka builds with the Rust toolchain named in `rust-toolchain.toml`, which
[rustup](https://rustup.rs) installs by itself.

### Linux

```sh
git clone https://github.com/SmolSame/fuka-music
cd fuka-music
./scripts/install-linux.sh
```

The script builds Fuka and installs it under `~/.local`, with its launcher and icons.

The crates keep Sonora's names, so its updates can still be merged. Signing in to YouTube Music needs
`webkit2gtk-4.1`.

### Android

The Android app plays YouTube Music on Android 10 and later, with the same engine, crossfade and
queue as the desktop app. Building it takes a JDK, the Android SDK with an NDK, and clang:

```sh
export ANDROID_HOME=~/Android/Sdk
./android/build-core.sh
cd android && ./gradlew assembleRelease
```

### Windows

```powershell
git clone https://github.com/SmolSame/fuka-music
cd fuka-music
cargo build --release --locked --package sonora
.\target\release\fuka.exe
```

</details>

<details>
<summary><b>Languages</b></summary>

<!-- i18n:start -->

| Language | Translated | Coverage |
| --- | --- | --- |
| English (`en-US`) | 1962/1962 | 100% |
| Deutsch (`de`) | 1418/1962 | 72% |
| Español (`es`) | 1663/1962 | 85% |
| Català (`ca`) | 1425/1962 | 73% |
| Français (`fr`) | 1392/1962 | 71% |
| Italiano (`it`) | 1392/1962 | 71% |
| Bahasa Indonesia (`id`) | 1677/1962 | 85% |
| 日本語 (`ja`) | 1392/1962 | 71% |
| 한국어 (`ko`) | 1680/1962 | 86% |
| Русский (`ru`) | 1466/1962 | 75% |
| Українська (`uk`) | 1411/1962 | 72% |
| Polski (`pl`) | 1392/1962 | 71% |
| Čeština (`cs`) | 1492/1962 | 76% |
| Português (Brasil) (`pt-BR`) | 1392/1962 | 71% |
| Português (Portugal) (`pt-PT`) | 1392/1962 | 71% |
| 简体中文 (`zh-CN`) | 1392/1962 | 71% |
| 繁體中文 (`zh-TW`) | 1662/1962 | 85% |
| Türkçe (`tr`) | 1641/1962 | 84% |
| Shqip (`sq`) | 1392/1962 | 71% |
| Tiếng Việt (`vi`) | 1962/1962 | 100% |
| فارسی (`fa`) | 1677/1962 | 85% |

<!-- i18n:end -->

</details>

## Based on Sonora

Fuka is a personal fork of [Sonora](https://github.com/sonorahq/sonora). It keeps YouTube Music,
Spotify, SoundCloud and your own files, and leaves the other services out to stay small. Building
with `--features other-services` brings them back. Settings and sign-ins are copied from Sonora the
first time Fuka starts, and Sonora keeps its own.

## Credits

- [Sonora](https://github.com/sonorahq/sonora) by the Sonora contributors, which Fuka is built on.
- [Limusic](https://github.com/SimoHypers/limusic), where the Spotify import and the crossfade come from.
- [Zed](https://github.com/zed-industries/zed) for `gpui`, the native rendering stack.
- [yt-dlp](https://github.com/yt-dlp/yt-dlp), whose ideas
  [ytmusic-rs](https://github.com/sonorahq/ytmusic-rs) builds on.

What Fuka sends over the network, and to whom, is described in the
[privacy policy](docs/PRIVACY.md).

## License

Copyright (C) 2026 Fuka Contributors. Based on Sonora, Copyright (C) 2026 Sonora Contributors.

Fuka™ is the name and mark of this project. The license below covers its code, not the name.

Fuka is free software, released under the [GNU General Public License version
3 or later](COPYING). It is an unofficial client.

The binary also embeds the [Inter](https://github.com/rsms/inter) typeface (SIL
Open Font License 1.1), nine handwritings for the screensaver's clock, whose licences stand
beside them in `assets/fonts/clock`, and four interchangeable icon sets:
[Lucide](https://lucide.dev) (ISC), [Iconoir](https://iconoir.com) (MIT),
[Remix Icon](https://remixicon.com) 4.8.0 (Apache 2.0) and the
[Solar](https://www.figma.com/community/file/1166831539721848736) Linear set
(CC BY 4.0, by 480 Design). Each pack keeps its licence beside its files in
`assets/icons`. [`docs/THIRD-PARTY.md`](docs/THIRD-PARTY.md) lists every bundled dependency.
