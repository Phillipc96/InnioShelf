# InnioShelf wireless updates

## On the player

The first enrolled build is **v14** (system version 1.0.0-beta.9.3.69.14). A Y2 running InnioShelf v13 or earlier needs the compatible preserve-data USB update once. Its original updater trusts the upstream keys. Do not install a stock Y2Linux update to enroll.

On v14–v16, use **Settings → System → Software Update → Check for Updates** to get v17 (1.0 Beta 9.3.69.17) or newer. If v14 still shows Beta 10.2, skip it and wait for the daily refresh or use a compatible USB update.

On v17 or newer, press Center on **Update Channel** to switch between **Beta** and **Stable**. The selection persists across restarts. Beta is the default for enrolled players. Beta receives new builds first. Stable follows only after testing. A version number containing “Beta” is part of the build name even after promotion. Read the channel row to confirm your selection.

Changing channels does not install firmware. Connect to Wi-Fi and select **Check for Updates** or **Check Again**. Automatic checks also run daily. Choose **Update Now** only for the intended release. Leave power and storage connected through restart. Back up your data first. Switching to a channel with an older release leaves your current version installed until a newer release is available.

Each channel updates the entire operating system. Settings, media and the microSD card are outside the update payload. Keep backups. Retain a compatible USB recovery package in case the device cannot boot. Verify the installed version and saved downloads after restart.

## Channel operation

The ota-beta and ota-stable branches each serve a signed release index and detached signature. The signed Stable index includes a channel field set to stable. Original unlabelled indexes are Beta. Each feed has independent replay protection and saved offers. Each index entry pins the SHA-256 of one exact manifest in a tag-specific GitHub release. Only the InnioShelf beta release key is trusted. A GitHub login alone cannot authorize a new image. Release files are public and contain no account or server settings.

The index is independent of GitHub's latest release selection. An upstream release or a new USB ZIP does not change the version offered to players. Software updates are installed only at the user's request. The original upstream auto-update channel is replaced on enrolled builds.

## Maintainer checklist

1. Start with the exact Y2Linux source and public configuration for the enrolled release. Match the installed hardware, data layout, recovery API and signing authority. Increment the system version and update sequence for each release. v14 uses 22800. Preserve the same public key in the system and both boot images. Rebuild the paired images.
2. Run Y2Linux production validation and privacy checks. Verify both USB partitions, the recovery payload and the installed channel. Test on owned hardware before promoting a newer build.
3. Use the reviewed Y2Linux tools/update/package.py candidate command with the offline private key, key ID innioshelf-beta-01, rollback allowed and no downgrade option. Keep the private key outside the checkout, release archives, workflows and player. Keep an encrypted backup under owner control. Key loss requires another USB enrollment.
4. Verify the current signed index. Carry forward all prior withdrawals, use a strictly increasing index serial and sign the new index with the same key. Use a new tag and never replace an existing payload. Verify the signed package and the index with the native update core on disposable files.
5. Upload the versioned files and source notices first. Confirm anonymous GitHub downloads and their hashes before advancing the channel. Commit releases.json and releases.sig together on ota-beta with a normal fast-forward push. Never force-push. Check the public files again. GitHub caching can briefly serve mismatched metadata. A signature error must stop installation.
6. To withdraw a problem release, publish a higher-serial signed index listing that sequence as withdrawn and pointing to a known good release. Already updated devices need a newer corrective build. Keep the updater's anti-rollback policy enabled.

## Stable promotion

Publish every new version to Beta first. Advance Stable only when the owner explicitly confirms the exact build was tested and works. Never advance Stable automatically. The initial approved release is ota-v16 (22802). v17 remains on Beta pending testing.

Verify the approved signed manifest and public files against the tested copy. From the patched Y2Linux checkout run [promote-tested.py](../../tools/innio/ota/promote-tested.py) with the existing tag directory, a new output directory, `--tested-tag`, `--approved-manifest-sha256`, `--private` pointing to the offline key, and `--previous` pointing to the verified current Stable releases.json. Only the first initialization omits the previous index. Review withdrawals and verify the new signed index with the native core before publishing both index files together on ota-stable. Recheck public downloads. Keep the original GitHub release assets unchanged.

## Reproducing v18

Pair this app at tag ota-v18 with [Y2Linux baseline 384](https://github.com/SchulzCode/Y2Linux/tree/023a99d842054b6044f241c05a50594ba794e328). Apply only [beta18.patch](../../tools/innio/ota/beta18.patch) to that clean platform checkout and commit it. The patch includes all InnioShelf changes for this baseline. Prepare the locked build environments and build the paired kernel and root filesystem. Use the v17 images for the system update fallback. The system version is 1.0.0-beta.10.6.18 with sequence 28901. Personal builds require their own signing and trust setup.

## Reproducing v17

Use the app from ota-v17, follow the platform patch sequence through v16, then apply [beta17.patch](../../tools/innio/ota/beta17.patch). Use a paired system and kernel build with the v16 fallback. Sequence 22803 introduces the on-device selector.

## Reproducing v16

Use the app from tag ota-v16 and the v15 platform instructions below. Apply [beta16.patch](../../tools/innio/ota/beta16.patch) after beta15.patch. Build the paired kernel and system with the v15 fallback. This release changes only the version, build ID, root filesystem version and update sequence (22802). After installation, reconnect to Wi-Fi, check for updates and confirm the player reports 1.0 Beta 9.3.69.16 as current. Check your saved downloads and resume position.

## Reproducing v15

Use the app from tag ota-v15. Follow the v14 platform instructions below, then apply [beta15.patch](../../tools/innio/ota/beta15.patch) on top of beta14.patch before building. Pair the new system and kernel with the v14 fallback. Version 1.0.0-beta.9.3.69.15 has sequence 22801. It separates offer and check records by feed URL while retaining the existing recovery journal. Older unscoped offers are ignored.

## Reproducing v14

Use the [build guide](BUILD.md) with the same player source as v13. After applying the libxml2 input patch to Y2Linux, apply [beta14.patch](../../tools/innio/ota/beta14.patch) in the Y2Linux checkout and commit both changes before building. The source mirrors the v14 Y2Linux build at 98be3e3ed3e7c2ccb13794889c241bb70b10d1db. Use a full paired kernel and userspace build. Never reuse an old rescue image after a trust change. The fallback for this system update is the verified v13 system package. The underlying kernel and player remain 9.3.69.

The public patch only grants trust to the InnioShelf beta channel. Independent forks should supply their own release key pair and channel URLs before distributing firmware. A USB install changes the trust relationship so only install a package from a source you trust.

The [native verifier harness](../../tools/innio/ota/verify.py) runs from the matching Y2Linux checkout on Linux with a C compiler, libsodium, json-c, zlib and debugfs. Supply the signed OTA folder, validated system package directory and signed index folder in that order. It uses a temporary test root, never a device. The [network check](../../tools/innio/ota/check-live.py) accepts the built channel.json and a directory containing index/ and the signed tag folder. Run it after local signature verification to compare public downloads with the validated bytes.
