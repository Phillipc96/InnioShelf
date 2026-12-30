# InnioShelf beta updates

## On the player

The first enrolled build is **v14** (system version 1.0.0-beta.9.3.69.14). A Y2 running InnioShelf v13 or earlier needs the compatible preserve-data USB update once. Its original updater trusts the upstream keys. Do not install a stock Y2Linux update to enroll.

After the USB update, connect to Wi-Fi and open **Settings → System → Software Update → Check for Updates**. For the v16 wireless test, look for **1.0 Beta 9.3.69.16**. On v15 use **Check Again** if another version is listed. If v14 shows an old offer such as Beta 10.2, back out and wait for the next daily check while online. Do not select the old offer. The new **Check Again** button appears once v15 is installed and an update is available. Automatic checks run daily when connected. Choose **Update Now** to download and install a later signed version. The device restarts during installation. Keep it on a charger, leave storage in place and let it finish. Installation requires external power or at least 50% battery.

The beta channel updates the entire operating system. Settings, media and the microSD card are outside the update payload. Keep backups. Retain a compatible USB recovery package in case the device cannot boot. A physical v14-to-newer wireless upgrade is still pending.

## Channel operation

The dedicated ota-beta branch serves the signed release index and its detached signature. Each index entry pins the SHA-256 of one exact manifest in a tag-specific GitHub release. Only the InnioShelf beta release key is trusted. A GitHub login alone cannot authorize a new image. Release files are public and contain no account or server settings.

The index is independent of GitHub's latest release selection. An upstream release or a new USB ZIP does not change the version offered to players. Software updates are installed only at the user's request. The original upstream auto-update channel is replaced on enrolled builds.

## Maintainer checklist

1. Start with the exact Y2Linux source and public configuration for the enrolled release. Match the installed hardware, data layout, recovery API and signing authority. Increment the system version and update sequence for each release. v14 uses 22800. Preserve the same public key in the system and both boot images. Rebuild the paired images.
2. Run Y2Linux production validation and privacy checks. Verify both USB partitions, the recovery payload and the installed channel. Test on owned hardware before promoting a newer build.
3. Use the reviewed Y2Linux tools/update/package.py candidate command with the offline private key, key ID innioshelf-beta-01, rollback allowed and no downgrade option. Keep the private key outside the checkout, release archives, workflows and player. Keep an encrypted backup under owner control. Key loss requires another USB enrollment.
4. Verify the current signed index. Carry forward all prior withdrawals, use a strictly increasing index serial and sign the new index with the same key. Use a new tag and never replace an existing payload. Verify the signed package and the index with the native update core on disposable files.
5. Upload the versioned files and source notices first. Confirm anonymous GitHub downloads and their hashes before advancing the channel. Commit releases.json and releases.sig together on ota-beta with a normal fast-forward push. Never force-push. Check the public files again. GitHub caching can briefly serve mismatched metadata. A signature error must stop installation.
6. To withdraw a problem release, publish a higher-serial signed index listing that sequence as withdrawn and pointing to a known good release. Already updated devices need a newer corrective build. Keep the updater's anti-rollback policy enabled.

## Reproducing v16

Use the app from tag ota-v16 and the v15 platform instructions below. Apply [beta16.patch](../../tools/innio/ota/beta16.patch) after beta15.patch. Build the paired kernel and system with the v15 fallback. This release changes only the version, build ID, root filesystem version and update sequence (22802). After installation, reconnect to Wi-Fi, check for updates and confirm the player reports 1.0 Beta 9.3.69.16 as current. Check your saved downloads and resume position.

## Reproducing v15

Use the app from tag ota-v15. Follow the v14 platform instructions below, then apply [beta15.patch](../../tools/innio/ota/beta15.patch) on top of beta14.patch before building. Pair the new system and kernel with the v14 fallback. Version 1.0.0-beta.9.3.69.15 has sequence 22801. It separates offer and check records by feed URL while retaining the existing recovery journal. Older unscoped offers are ignored.

## Reproducing v14

Use the [build guide](BUILD.md) with the same player source as v13. After applying the libxml2 input patch to Y2Linux, apply [beta14.patch](../../tools/innio/ota/beta14.patch) in the Y2Linux checkout and commit both changes before building. The source mirrors the v14 Y2Linux build at 98be3e3ed3e7c2ccb13794889c241bb70b10d1db. Use a full paired kernel and userspace build. Never reuse an old rescue image after a trust change. The fallback for this system update is the verified v13 system package. The underlying kernel and player remain 9.3.69.

The public patch only grants trust to the InnioShelf beta channel. Independent forks should supply their own release key pair and channel URLs before distributing firmware. A USB install changes the trust relationship so only install a package from a source you trust.

The [native verifier harness](../../tools/innio/ota/verify.py) runs from the matching Y2Linux checkout on Linux with a C compiler, libsodium, json-c, zlib and debugfs. Supply the signed OTA folder, validated system package directory and signed index folder in that order. It uses a temporary test root, never a device. The [network check](../../tools/innio/ota/check-live.py) accepts the built channel.json and a directory containing index/ and the signed tag folder. Run it after local signature verification to compare public downloads with the validated bytes.
