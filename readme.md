# InnioShelf

An Audiobookshelf client for the **Innioasis Y2**. Browse your server with the scroll wheel, start a stream, or take books offline on a microSD card. InnioShelf runs inside [Reborn](https://github.com/SchulzCode/Y2Reborn) on [Y2Linux](https://github.com/SchulzCode/Y2Linux).

![Classic home menu with InnioShelf highlighted above Music](docs/innio/InnioShelf-Classic.png)

**[Wireless beta v18](https://github.com/Phillipc96/InnioShelf/releases/tag/ota-v18)** brings Reborn 10.6 to enrolled players. See [update instructions](docs/innio/UPDATES.md). InnioShelf appears above Music in the standard menu. Use Reborn’s Home Menu customization to move or hide it.

**[Download the first beta · v1.0.0-beta.1](https://github.com/Phillipc96/InnioShelf/releases/tag/v1.0.0-beta.1)** · [Release status](docs/innio/RELEASE.md) · [User guide](docs/innio/InnioShelf-v13.md) · [Build and test](docs/innio/BUILD.md)

The first beta corresponds to development build v13 on Y2Linux 1.0 Beta 9.3.69. The preserve-data firmware ZIP is for Y2 players already on the matching 9.3.69 layout. Physical microSD testing remains incomplete. Back up before installing. GitHub's automatic source archives cannot be flashed. Use only an explicitly listed InnioShelf firmware asset from [Releases](https://github.com/Phillipc96/InnioShelf/releases) for your exact device and supported starting version.

## Wireless updates

Starting with v17, press Center on **Settings → System → Software Update → Update Channel** to switch between **Beta** and **Stable**. Enrolled players stay on Beta until you switch. Stable offers only builds the maintainer has tested and approved. Changing channels keeps the installed version and your library.

[How to update over Wi-Fi](docs/innio/UPDATES.md) · [Channel configuration](tools/innio/ota/beta14.patch)

Development build v14 adds the InnioShelf verification key and beta feed to the v13 player. Enrollment requires a compatible USB build. The v13 release cannot enroll over Wi-Fi. A release marked **OTA files** is for the device updater only. Never flash individual payloads or GitHub source archives.

## On the player

Open **InnioShelf → Settings → Server Setup** and enter your own HTTPS server address. Example: `https://books.example.com`. Sign in on the player. No shared server or account is required.

| To… | Use |
| --- | --- |
| Pick up where you stopped | Continue Listening, including downloaded titles offline |
| Explore your catalog | Genres, series, authors, narrators, collections or search |
| Change a list | Hold Center for cover art, sorting and filters |
| Listen or read | Stream, download audio or open a supported EPUB |
| Choose storage | Settings → Download Location → Prefer microSD |
| Move existing audio | Downloads → Move to microSD → Move Audiobooks |

Pause playback and transfers before moving books. Keep the card inserted until the move finishes. The Y2 normally protects the card between writes. InnioShelf requests temporary access during transfers.

**Updates:** On v13 and earlier, the built-in Y2Linux updater replaces this custom player with upstream Reborn. On enrolled v14 players, use **Settings → System → Software Update** for InnioShelf. Back up your data before updating. See the [installation and recovery notes](docs/innio/INSTALL.md).

## Community

[Report an issue](https://github.com/Phillipc96/InnioShelf/issues) · [Contribute](CONTRIBUTING.md) · [Upstream documentation](UPSTREAM.md)

Independent community project. Thanks to the Reborn, Y2Linux and [Audiobookshelf](https://github.com/advplyr/audiobookshelf) teams. This fork is unaffiliated with those projects and Innioasis. Reborn and the InnioShelf changes use the [MIT license](LICENSE). Bundled fonts, assets and third-party dependencies retain their own licenses. See [distribution notes](docs/innio/NOTICE.md).
