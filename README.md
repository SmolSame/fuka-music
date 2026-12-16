<div align="center">

<img src="./.github/readme-icon.svg" alt="" width="60" height="60">

<h1>Fuka</h1>

### Music from the deep

A native music player for YouTube Music, Spotify and the files on your computer, based on
[Sonora](https://github.com/sonorahq/sonora).
</div>

Fuka is a personal fork of Sonora. On top of what Sonora does, it adds:

- **Spotify playlists without a Spotify account.** Paste a public link, or pick Spotify's data
  export or a CSV from Exportify, and the songs are found on the service you are signed in to.
- **Crossfade** of 1 to 10 seconds, at the end of a song and when you pick another one.
- **New releases** of the artists you follow on YouTube Music.

It leaves out Sonora's other services to stay small. Building with
`--features other-services` brings Apple Music, Tidal, Deezer, SoundCloud, Subsonic, Jellyfin and
Plex back. It also leaves out the installation count and the sono.rs links, and keeps Sonora
Sessions off until you choose a server. Your settings and sign-ins are copied from Sonora the first time Fuka starts,
and Sonora keeps its own.

> [!IMPORTANT]
> **Fuka is not a piracy tool.** It does not export decrypted streams, licenses or keys, and it
> does not get around subscriptions. If a service asks for one to play its tracks, so does Fuka.

## Installation

There are no packages yet, so Fuka is built from source with the Rust toolchain named in
`rust-toolchain.toml`, which [rustup](https://rustup.rs) installs by itself.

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
| English (`en-US`) | 1694/1694 | 100% |
| Deutsch (`de`) | 1428/1694 | 84% |
| Español (`es`) | 1674/1694 | 99% |
| Català (`ca`) | 1435/1694 | 85% |
| Français (`fr`) | 1402/1694 | 83% |
| Italiano (`it`) | 1402/1694 | 83% |
| Bahasa Indonesia (`id`) | 1688/1694 | 100% |
| 日本語 (`ja`) | 1402/1694 | 83% |
| 한국어 (`ko`) | 1694/1694 | 100% |
| Русский (`ru`) | 1479/1694 | 87% |
| Українська (`uk`) | 1421/1694 | 84% |
| Polski (`pl`) | 1402/1694 | 83% |
| Čeština (`cs`) | 1503/1694 | 89% |
| Português (Brasil) (`pt-BR`) | 1402/1694 | 83% |
| Português (Portugal) (`pt-PT`) | 1402/1694 | 83% |
| 简体中文 (`zh-CN`) | 1402/1694 | 83% |
| 繁體中文 (`zh-TW`) | 1673/1694 | 99% |
| Türkçe (`tr`) | 1652/1694 | 98% |
| Shqip (`sq`) | 1402/1694 | 83% |
| Tiếng Việt (`vi`) | 1402/1694 | 83% |
| فارسی (`fa`) | 1688/1694 | 100% |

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

Fuka is free software, released under the [GNU General Public License version
3 or later](COPYING). It is an unofficial client.

The binary also embeds the [Inter](https://github.com/rsms/inter) typeface (SIL
Open Font License 1.1) and four interchangeable icon sets:
[Lucide](https://lucide.dev) (ISC), [Iconoir](https://iconoir.com) (MIT),
[Remix Icon](https://remixicon.com) 4.8.0 (Apache 2.0) and the
[Solar](https://www.figma.com/community/file/1166831539721848736) Linear set
(CC BY 4.0, by 480 Design). Each pack keeps its licence beside its files in
`assets/icons`. [`docs/THIRD-PARTY.md`](docs/THIRD-PARTY.md) lists every bundled dependency.
