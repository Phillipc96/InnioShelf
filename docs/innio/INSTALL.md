# Installation and recovery

The first candidate targets an **Innioasis Y2 already running the matching Y2Linux 1.0 Beta 9.3.69 layout**. The upgrade tested so far was from InnioShelf v12. Do not use this system-only update for stock Android, a different player, a newer Y2Linux release or an unknown partition layout. No fresh-install package is provided.

## Before you start

1. Check [release status](RELEASE.md). Download the preserve-data ZIP and SHA256SUMS from the [beta release](https://github.com/Phillipc96/InnioShelf/releases/tag/v1.0.0-beta.1). GitHub's “Source code” files are for developers.
2. Charge the player, sync listening progress, back up accessible media and settings, and keep a known working compatible recovery package. A preserving update still carries risk.
3. Verify the ZIP against the published SHA-256 using `shasum -a 256 filename.zip` on macOS or `Get-FileHash filename.zip -Algorithm SHA256` in PowerShell. Stop on a mismatch.

## Install the matching update

In Innioasis Updater CE, use **Browse Files** to select the local preserve-data ZIP. Check the displayed filename. Cancel any request to format, erase data or reinstall stock software. Select **Install / Restore**. Switch the Y2 off and disconnect it. Continue, then connect the powered-off player only when prompted. Keep it connected until both partitions are verified and the installer reports success. Unplug, power on and follow the [user guide](InnioShelf-v13.md).

If the installer fails, save its error, wait for it to stop writing and check the cable and device compatibility before retrying. If the Y2 fails to start after a verified write, use a known compatible system-only recovery package or seek help via [Issues](https://github.com/Phillipc96/InnioShelf/issues). Avoid formatting storage. Reinstalling upstream Reborn removes InnioShelf. Never share raw account files or logs containing credentials.
