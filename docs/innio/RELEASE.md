# InnioShelf v1.0.0-beta.1

[First public beta for the Innioasis Y2](https://github.com/Phillipc96/InnioShelf/releases/tag/v1.0.0-beta.1), based on development build v13. The release includes the preserve-data ZIP, SHA-256 checksums, guide and source bundles.

- Stream audiobooks or download them for offline listening. Continue Listening filters out unavailable titles offline.
- Browse by author, narrator, genre, series and collection. Hold Center to customize the view.
- Save progress and bookmarks, adjust playback speed and read supported EPUBs.
- Prefer microSD for new downloads or move existing audio. Temporary write access renews every 20 seconds during a transfer. Download checks use live file sizes when available.

## Verification and limitations

The development package was flashed and both system partitions verified on one Y2. The final single-processor application run passed 1,171 tests including five HTTPS fixtures. A separate audio test intermittently failed during temporary-directory cleanup on multiple processors. Three Y2Linux reference cases still differed by 0.1–0.2 seconds in Wi-Fi event timing on the idle build VM. Simulated card tests covered denied writes, renewal past 60 seconds, interrupted moves, deletion and card swaps.

Hardware checks still pending. Please confirm on real hardware that the player boots, shows free card space, completes a move, resumes offline after reboot, downloads for over a minute and deletes the local copy without losing progress. Also check startup without a card.

[User guide](InnioShelf-v13.md) · [Compatibility and recovery](INSTALL.md) · [Source notices](NOTICE.md)
