<div align="center">

<img src="./.github/readme-icon.svg" alt="" width="60" height="60">

<h1>Fuka™</h1>

### Music from the deep

A native music player for YouTube Music, Spotify, SoundCloud and the files on your computer, based on
[Sonora](https://github.com/sonorahq/sonora).
</div>

<div align="center">
  <img src="./.github/screenshots/now-playing.webp" alt="Now playing: a large cover, the seek bar as a line of water with a shark's fin, and the lyrics following the song" width="100%">
  <br>
  <img src="./.github/screenshots/screensaver.webp" alt="The screensaver: a sea at night with the moon, a shark's fin and a handwritten clock" width="49.5%">
  <img src="./.github/screenshots/home.webp" alt="The home page in the light theme" width="49.5%">
  <br>
  <img src="./.github/screenshots/android-player.webp" alt="The Android player in the colours of the cover" width="26%">
  <img src="./.github/screenshots/android-home.webp" alt="The Android app's home page" width="26%">
  <img src="./.github/screenshots/android-player-dark.webp" alt="The Android player in a dark theme" width="26%">
</div>

<div align="center">

**[Download for Windows, macOS, Linux and Android](https://github.com/SmolSame/fuka-music/releases/latest)**

Free and open source · no ads · no account needed for YouTube Music

</div>

## Why Fuka

- **Listen for free.** YouTube Music and SoundCloud play without paying, with or without an
  account. Spotify plays with a Premium account, and your own files play too.
- **Bring your Spotify playlists.** Paste a public link, or pick Spotify's data export or a CSV
  from Exportify. Fuka finds every song on the service you use and makes the playlist there, no
  Spotify account needed.
- **Songs flow into each other.** Crossfade of 1 to 10 seconds, at the end of a song and when you
  pick another one.
- **A seek bar that swims.** It is a line of water with a shark's fin riding the song. The fin
  dives when the song changes, splashes when you drag it, and the water takes the cover's colour.
- **Now playing, made big.** Press the cover in the player bar: the cover fills the middle, the
  window takes its colours, and the queue, lyrics and comments sit beside it.
- **A night sea while you listen.** Leave Fuka alone and it turns into a calm sea with the moon, a
  large handwritten clock and the song. Add ducks, a whale, dolphins or pictures of your own.
- **Lyrics that follow the song**, synced word by word where the song has them.
- **New releases** from the artists you follow on YouTube Music.
- **A mini player** that stays over every other window. Press `M`.
- **Your music on Discord**, if you want it. It is off until you turn it on.
- **Light on your computer.** A native app, not a web page in a box: about 100 MB of memory
  while it plays.
- **In your language.** English and Vietnamese are complete, and 19 more languages are most of the
  way there.

### On Android

The same water seek bar and crossfade, ten themes, a player in the colours of the cover, downloads
that play offline, a sleep timer, a home screen widget, and a sound quality for Wi-Fi and another
for mobile data. Updates install from inside the app.

## Based on Sonora

Fuka is a personal fork of [Sonora](https://github.com/sonorahq/sonora). It keeps YouTube Music,
Spotify, SoundCloud and your own files, and leaves Sonora's other services out to stay small:
building with `--features other-services` brings Apple Music, Tidal, Deezer, Subsonic, Jellyfin
and Plex back. It also leaves out the installation count and the sono.rs links, and keeps Sonora
Sessions off until you choose a server. Your settings and sign-ins are copied from Sonora the
first time Fuka starts, and Sonora keeps its own.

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

## Building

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

## Translations

<!-- i18n:start -->

| Language | Translated | Coverage |
| --- | --- | --- |
| English (`en-US`) | 1725/1725 | 100% |
| Deutsch (`de`) | 1425/1725 | 83% |
| Español (`es`) | 1671/1725 | 97% |
| Català (`ca`) | 1432/1725 | 83% |
| Français (`fr`) | 1399/1725 | 81% |
| Italiano (`it`) | 1399/1725 | 81% |
| Bahasa Indonesia (`id`) | 1685/1725 | 98% |
| 日本語 (`ja`) | 1399/1725 | 81% |
| 한국어 (`ko`) | 1688/1725 | 98% |
| Русский (`ru`) | 1473/1725 | 85% |
| Українська (`uk`) | 1418/1725 | 82% |
| Polski (`pl`) | 1399/1725 | 81% |
| Čeština (`cs`) | 1500/1725 | 87% |
| Português (Brasil) (`pt-BR`) | 1399/1725 | 81% |
| Português (Portugal) (`pt-PT`) | 1399/1725 | 81% |
| 简体中文 (`zh-CN`) | 1399/1725 | 81% |
| 繁體中文 (`zh-TW`) | 1670/1725 | 97% |
| Türkçe (`tr`) | 1649/1725 | 96% |
| Shqip (`sq`) | 1399/1725 | 81% |
| Tiếng Việt (`vi`) | 1725/1725 | 100% |
| فارسی (`fa`) | 1685/1725 | 98% |

<!-- i18n:end -->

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
