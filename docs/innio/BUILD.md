# Building the first beta

The app source is complete in this fork. Development build v13 was packaged against Reborn commit db91c21b9bc976b7e03f406efdc2a9247e70a96f. Use a clean Linux build machine with Git, Rust (see rust-toolchain.toml), the native libraries described in [Reborn's guide](../../UPSTREAM.md) and FFmpeg 9.0.2. Keep the two checkouts as siblings.

```sh
git clone --branch innioshelf https://github.com/Phillipc96/InnioShelf.git Y2Reborn
git clone --branch baseline-322 https://github.com/SchulzCode/Y2Linux.git Y2Linux
git -C Y2Linux checkout --detach 133fb2e699a9a8b9ac55c9c33006cf94a041a000
git -C Y2Linux apply ../Y2Reborn/tools/innio/y2linux-inputs.patch
git -C Y2Linux commit -am "Pin Alpine libxml2 2.13.9-r5 for the builder"
cd Y2Reborn
cargo clippy --offline --locked --workspace --all-targets -- -D warnings
cargo test --offline --locked --workspace -- --test-threads=1
cd ../Y2Linux
sh tools/development/platform-gate.sh
```

For a release, check out the exact release tag in Y2Reborn before building. Follow the [Y2Linux production guide](https://github.com/SchulzCode/Y2Linux/tree/baseline-322/tools/production) for prerequisites. Use a fresh output folder. The local patch updates only a build dependency. Commit IDs and image hashes will differ on a rebuild.

```sh
python3 tools/production/build.py --output out/innio --public
# BASE must point to the unpacked matching 9.3.69 production package with its manifest and original root image.
: "${BASE:?Set BASE to the verified compatible base package}"
python3 tools/production/system_update.py --build out/innio --base "$BASE" --fallback-rootfs "$BASE/Y2ROOT.img" --output out/innio-update --public
python3 tools/production/validate.py out/innio-update --build out/innio
python3 tools/production/privacy.py --tree out/innio-update
python3 tools/production/privacy.py --root-image out/innio-update/Y2ROOT.img
```

Keep test builds off real devices until compatibility checks pass. For a preserving USB package, verify the manifest, checksums and scatter. Only BOOTIMG and ANDROID should be selected. Exclude user data. Never use a fresh-install image as a preserving update.

## Isolated tests

Use a disposable Linux container with the native build dependencies above, Python 3, OpenSSL, curl and the pinned Rust toolchain. Disable external networking. Do not mount any actual device storage. From the app checkout, set IMAGE to your prepared development image.

```sh
docker run --rm --network none -v "$PWD:/src:ro" -v "$PWD/tools/innio:/qa:ro" -e CARGO_TARGET_DIR=/tmp/target "$IMAGE" sh /qa/qa.sh
docker run --rm --network none -v "$PWD:/src:ro" -v "$PWD/tools/innio/sim:/sim:ro" -e CARGO_TARGET_DIR=/tmp/check "$IMAGE" sh /sim/sim.sh
```

The first run starts loopback HTTPS fixtures with generated credentials and tests incorrect catalog sizes and interrupted downloads. The second creates a temporary source copy, substitutes a simulated card and write permission service, holds a transfer window for 64 seconds and exercises migration, card swaps and deletion. It cannot establish physical card compatibility.

Run `python3 tools/innio/verify-source.py` from the app checkout to compare the 49 changed build files against the development v13 snapshot. This checks source correspondence, not binary reproducibility.
