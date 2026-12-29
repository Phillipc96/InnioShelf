# Y2Reborn

**The music player on top of [Y2Linux](https://github.com/SchulzCode/Y2Linux), for the Innioasis Y2.** Made for the
click wheel: smooth at 60 frames per second, quick with large libraries, and it looks the way you want. Written in Rust,
it decodes with FFmpeg, draws with OpenGL ES on the Y2's GPU and keeps its library in SQLite.

<p align="center">
  <img src="docs/images/reborn-hero.png" alt="Reborn's Home screen, Now Playing with its progress wave, and Cover Flow" width="100%">
</p>

**[Website](https://schulzcode.github.io/Y2Reborn/)** · **[Skins](https://schulzcode.github.io/Y2Reborn/skins/)** ·
**[Apps](https://schulzcode.github.io/Y2Reborn/apps/)** · **[Download](https://github.com/SchulzCode/Y2Linux/releases/latest)**

## Reborn and Y2Linux

| | |
| --- | --- |
| **[Y2Linux](https://github.com/SchulzCode/Y2Linux)** is the platform | The system on the player: kernel, drivers, sleep, Bluetooth, Wi-Fi, storage and updates. It runs programs, and its SDK lets anyone write one. |
| **Reborn** is a program on it | The music player, and what you see when the Y2 starts. It plays your music, and shows your apps and both stores. |
| **Apps** run beside Reborn | Games, tools or whatever is missing, made with Y2Linux's SDK. They are not part of Reborn and need no change to it. |
| **Skins** change Reborn's look | Pictures, fonts and a text file. No program. |

**This repository holds** Reborn itself, the [skin store](docs/SKIN-STORE.md), the [app store](docs/APP-STORE.md) and the
[website](site). The SDK and everything about the system are in [Y2Linux](https://github.com/SchulzCode/Y2Linux).

**To install Reborn, install Y2Linux**: it comes with it, from the
[latest release](https://github.com/SchulzCode/Y2Linux/releases/latest) with the
[install guide](https://github.com/SchulzCode/Y2Linux/blob/main/docs/INSTALL.md). Both have the same version number and
update together over Wi-Fi (Settings → System → Software Update).

## What it does

**Finding your music**
- Home with Now Playing, Music, Playlists, Radio, Search and Settings (choose which, and in which order).
- Artists, albums, songs, genres and folders from Internal Storage and the SD card; albums as **Cover Flow** or a
  grid; covers from the album folder (`cover.jpg`, `folder.jpg`, …) or from the file.
- Fast scrolling: turn the wheel quickly and long lists move several rows at a time; spin it and they jump letter
  by letter.
- **Search** with results while you type, across artists, albums, songs, playlists, podcasts and videos, with See All per section.
- **Up Next**: Play Next and Add to Queue for songs, albums, artists, genres and folders; move or remove songs; the
  songs you heard before stay in the list.
- **Videos and podcasts** browse like music: Continue, folders, and how much is left on every row.
- **Delete…** removes a song, film, episode or book from the player, after asking.
- **Playlists** (`.m3u`/`.m3u8`) made and changed on the player or copied from a computer, and Favorites with a
  heart. Changes are written back into the playlist file.
- **Wi-Fi Share**: copy music without a cable. Settings → Music & Storage → Wi-Fi Share shows a QR code; a phone (an
  iPhone too), tablet or computer on the same Wi-Fi then has a file browser for Internal Storage and the SD card
  in its browser ([guide](https://github.com/SchulzCode/Y2Linux/blob/main/docs/WIFI-SHARE.md)).

**Listening**
- **Lyrics:** Now Playing → Lyrics shows a song's lyrics from a `.lrc` file beside it or from its
  tags; timed lyrics follow the music ([guide](docs/lyrics.md)).
- Gapless playback, crossfade up to 12 s, shuffle by song or by album, repeat and a sleep timer.
- A five-band equalizer with presets, headphone profiles for 48 headphones and IEMs (AutoEq) plus your own AutoEq
  `ParametricEQ.txt` files, Normalize Volume (ReplayGain), balance, headphone level and DAC filter. The speaker,
  the headphone jack and each Bluetooth device keep their own equalizer.
- **Bluetooth headphones** with SBC, AAC and LDAC, picked automatically; the music follows them when they connect.
- **Internet radio** from radio-browser.info: popular stations, countries, genres, search, favorites and your own
  `.m3u`/`.pls` lists, with station logos and the song that is playing.
- **FM radio** from the player's own tuner, on Y2s whose hardware receives FM (the first Y2 revision does not):
  search the band, wired headphones as the antenna, no internet needed
  ([guide](https://github.com/SchulzCode/Y2Linux/blob/main/docs/FM-RADIO.md)).
- **Audiobooks** with chapters, your place in every book, a speed per book (0.75–2×) and a sleep timer
  ([guide](https://github.com/SchulzCode/Y2Linux/blob/main/docs/AUDIOBOOKS.md)).
- **Last.fm scrobbling**: scan a QR code with your phone to sign in; plays wait on the player while offline
  ([guide](https://github.com/SchulzCode/Y2Linux/blob/main/docs/LASTFM.md)).

**Making it yours**
- **Skins**: twenty-two come with the player, and **Get Skins** has more from the community. Settings → Skins shows a picture
  of every one.
- **Settings in two halves**: the settings on the left, and beside them how the one in focus is set and what it does;
  holding the centre button on it offers Restore Default.
- Choose what Home shows and in which order, Cover Flow on or off, how lists are sorted and whether they wrap around, a
  wheel click and haptic ticks.
- **Buttons**: give any button, hold or turn of the wheel any command, in the menus, on Now Playing and with the screen
  off, saved as layouts with Reborn Default always there to go back to.

<p align="center">
  <img src="docs/images/reborn-browse.png" alt="Music, an album page and live search results" width="100%">
  <br><em>Music, an album and live search</em>
</p>

<p align="center">
  <img src="docs/images/reborn-listen.png" alt="Internet radio, an audiobook playing and the Up Next queue" width="100%">
  <br><em>Internet radio, an audiobook and Up Next</em>
</p>

<p align="center">
  <img src="docs/images/reborn-settings.png" alt="Settings with its panel, the Sound page and the Skins gallery" width="100%">
  <br><em>Settings, Sound and the Skins gallery</em>
</p>

*The pictures come from Reborn's own drawing code with sample music (`reborn-preview`); those of apps are from the player.*

What is known not to work yet is listed in Y2Linux's
[known issues](https://github.com/SchulzCode/Y2Linux/blob/main/readme.md#known-issues) and in
[Reborn's current state](docs/CURRENT_REBORN_STATE.md).

## Skins and the skin store

<p align="center">
  <img src="docs/images/reborn-skins.png" alt="Now Playing in eight of the twenty-two skins" width="100%">
  <br><em>Now Playing in eight of the twenty-two skins</em>
</p>

A skin is a folder with one file, `skin.json`, and any pictures and fonts you like. A name and five colours are enough for
a first one; a text editor is the only tool. **[How to make a skin](docs/skins.md)** has three examples to start from.

1. **Make it** and copy its folder into `Skins` on the player to try it. A skin with a mistake is greyed out and says why.
2. **Drop it on [Submit a skin](https://schulzcode.github.io/Y2Reborn/skins/submit.html).** The page checks it on your computer
   and opens a form on GitHub, filled in. You add the zip.
3. **It is checked by itself**, and pictures of its screens are taken. What to fix is answered in the same issue.
4. **A person looks at it** and accepts it. It is signed and appears in the
   [gallery](https://schulzcode.github.io/Y2Reborn/skins/) and under Get Skins on every player.

## Apps and the app store

<p align="center">
  <img src="docs/images/reborn-apps.png" alt="The app drawer, Get Apps and the game Pinwork" width="100%">
  <br><em>The app drawer, Get Apps and Pinwork</em>
</p>

Apps are built on Y2Linux, not on Reborn. Reborn shows them (hold **Back** on Home), and its **Get Apps** is the
[app store](https://schulzcode.github.io/Y2Reborn/apps/), with the game **Pinwork** and the Game Boy emulator **Cartridge** as its
first two. An app gets only the permissions you saw before installing it, and Reborn's music stops while one is open.

1. **Make it** with [Y2Linux's SDK](https://github.com/SchulzCode/Y2Linux/blob/main/docs/developer/APP-GUIDE.md), in C or C++, in a window
   on your computer.
2. **Put the source in a public repository** and fill in the [form](https://schulzcode.github.io/Y2Reborn/apps/submit.html).
3. **It is built and tried by itself**, and a person reads the code.
4. **It is built once more from that source**, signed, and appears on the website and under Get Apps.

The SDK gets more functions over time; [how the store works](docs/APP-STORE.md) has the rules and what protects players.

## Take part

- **A skin or an app** needs nobody's permission to start: see above.
- **A problem?** [Open an issue](https://github.com/SchulzCode/Y2Reborn/issues/new/choose) and send an error report from the player
  (Settings → System → Error Reports).
- **A change to Reborn itself:** read [how to contribute](CONTRIBUTING.md) first. Until 1.0 that is fixes and improvements to
  what is there, each agreed in an issue before the pull request.
- **Something for the SDK or the system** goes to [Y2Linux](https://github.com/SchulzCode/Y2Linux/issues/new/choose).

## How scrobbling stays safe

- **Your password:** with the QR sign-in it is typed only into Last.fm's own page on your phone; the fallback sends
  it once over HTTPS and never stores, logs or displays it.
- **Your sign-in:** the player keeps only Last.fm's session key, in one root-only file in `/data/reborn/state` (not
  reachable over USB, never in logs, diagnostics or update images). It can scrobble but cannot read or change your
  password or e-mail; revoke it any time on last.fm (Settings → Applications).
- **The connection:** HTTPS with certificate checks only; every request is signed as Last.fm requires; keys and data
  travel in the request body on curl's standard input, never on a command line.
- **The app key** is not in this repository. Y2Linux's release build installs it as a root-only file
  (`/usr/share/reborn/lastfm-api.json`); a build without it simply has no Last.fm. Forks: register your own key.

Code: `crates/reborn-core/src/scrobble.rs` (what counts), `crates/reborn-platform/src/scrobble.rs` (offline queue,
log, clock), `crates/reborn-platform/src/lastfm.rs` (Last.fm API, signing), `app/reborn/src/scrobbling.rs` (the
player's side) and `crates/reborn-ui/src/qr.rs` (QR codes).

## Development

Use Rust **1.99.0**; `rust-toolchain.toml` pins it together with the `armv7-unknown-linux-gnueabihf` target. All
crates are vendored in `vendor/`, so builds work offline. Host builds link the system's development libraries through
`pkg-config`: FFmpeg (`libavformat`, `libavcodec`, `libavutil`, `libavfilter`, `libswresample`, `libswscale`), ALSA,
D-Bus, SQLite, libdrm, GBM, EGL and GLES v2. Code follows Y2Linux's
[coding standard](https://github.com/SchulzCode/Y2Linux/blob/main/docs/CODING-STANDARD.md).

```sh
cargo fmt --all -- --check
cargo test --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
```

UI previews render the production drawing code on the host with sample data:

```sh
cargo run --release --bin reborn-preview -- OUT [--skin skins/classic]
python3 tools/preview/render_previews.py OUT --output PNG_DIR
```

The ARM binary is built only through Y2Linux's Buildroot, which provides the cross toolchain, sysroot, FFmpeg,
SQLite, ALSA, D-Bus and Mesa. Check out this repository **next to** Y2Linux (`../Y2Reborn`);
`tools/build/cross.sh` is what the Buildroot recipe calls. Host tests don't prove anything about the real Y2:
display, audio and power behaviour need the device.

| Path | Contents |
| --- | --- |
| `app/reborn` | The player binary, `rebornctl`, `reborn-bench` and `reborn-preview` |
| `crates/` | `reborn-core` (state), `reborn-ui`, `reborn-graphics`, `reborn-audio`, `reborn-media` (FFmpeg membrane), `reborn-library` (SQLite), `reborn-platform` (Y2Linux API), `reborn-control`, `reborn-observability` |
| `skins/` | The twenty-two shipped skins |
| `assets/` | Fonts, UI art and media test fixtures |
| `tools/` | Cross build, previews, asset generation, qualification helpers |
| `vendor/` | Vendored, checksummed crate sources |
| `docs/` | Documentation; start at [docs/README.md](docs/README.md) |

On the device the player keeps its state in `/data/reborn` (including the Last.fm session and waiting plays in
`state/`) and plays music from `/media/internal/music` and `/media/sd`.

## Licence

MIT (see [LICENSE](LICENSE)). The Open Sans glyph data is under the SIL Open Font Licence
(`assets/fonts/OpenSans-OFL.txt`). No firmware, keys (including the Last.fm API key), Bluetooth bonds or private
device data belong in this repository.
