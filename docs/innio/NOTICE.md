# Attribution and distribution

InnioShelf builds on [Reborn Beta 10.6](https://github.com/SchulzCode/Y2Reborn/tree/a030e67844d5cd94f6cb032aa5a39740b8b3ebd9) under the [MIT license](../../LICENSE). Copyright © 2026 Reborn contributors. The same license covers the InnioShelf additions. This source release includes the project's vendored Rust dependencies with their original notices. See also [Open Sans](../../assets/fonts/OpenSans-OFL.txt), [AutoEq](../../assets/eq/LICENSE-AutoEq.txt) and the individual licenses under skins.

[Audiobookshelf](https://github.com/advplyr/audiobookshelf) is a separate server project. Users supply their own server, account and media. No user library or account is distributed here.

## v18 source files

Use this tag for the app. The [platform patch and build notes](UPDATES.md#reproducing-v18) identify the Y2Linux revision and local changes. The [baseline 384 release](https://github.com/SchulzCode/Y2Linux/releases/tag/baseline-384) provides the Linux 6.18.71 archive, Buildroot legal information, third-party sources, build packages and toolchain sources. The build uses FFmpeg 9.0.3. The platform patch also pins the updated Alpine libxml2 host package.

## Device images

The MIT terms for the app do not cover the entire OS. A v13 firmware distribution must be accompanied by the matching [Y2Linux base](https://github.com/SchulzCode/Y2Linux/tree/133fb2e699a9a8b9ac55c9c33006cf94a041a000) with [build changes](../../tools/innio/y2linux-inputs.patch), this player's source, Linux 6.18.56 with the Y2Linux kernel patches, Buildroot sources, notices and manifests, the corresponding third-party package and toolchain sources, and the build instructions. Review warnings in the generated legal inventory. Do not redistribute device-specific radio files, credentials, signing keys or calibration data.

### Source archive map for beta 1

| Component | Where to look |
| --- | --- |
| Reborn and InnioShelf | This release's Git source, including vendor, tests and tools |
| Kernel and device configuration | linux-6.18.56.tar.xz and Y2Linux-v13.tar.gz under kernel/patches |
| Platform, connectivity and update helpers | Y2Linux-v13.tar.gz under platform, tools/connectivity and tools/update |
| Buildroot | buildroot-2026.08.tar.xz and the Y2Linux external tree under buildroot |
| Host and target packages | Buildroot-legal-info-and-sources.tar, including manifest.csv, host-manifest.csv, license texts and package sources |
| Bootlin runtime libraries | Y2Linux-sources-toolchain-58ddbedfca09.tar, with the toolchain summary and glibc and GCC sources |

Buildroot does not automatically save its own source or the Bootlin runtime sources. Those are separate archives. The Y2Linux package recipes identify y2-connectivity and y2-update as GPL-2.0-only and y2-platform as GPL-2.0-only with the MIT y2p-contract and MIT or Apache-2.0 dependencies. The source archive retains the component notices. The Linux tree contains COPYING and LICENSES. The GCC runtime exception and glibc terms accompany their sources.
