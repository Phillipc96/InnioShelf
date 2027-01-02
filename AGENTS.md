# Y2Reborn working rules

Write code to [the coding standard](https://github.com/SchulzCode/Y2Linux/blob/main/docs/CODING-STANDARD.md)
(Y2Linux `docs/CODING-STANDARD.md`; it covers Reborn and the platform alike). Before a commit: `cargo fmt --all`,
`cargo clippy --workspace --all-targets` without a warning, `cargo test --workspace` without a failure, then Y2Linux's
`tools/development/platform-gate.sh`, which runs Reborn's contract test and the code-quality ratchet over Reborn.

Records from the platform are read in their `y2p-contract` types; the contract crate is edited in Y2Linux only and
copied here with `release.py sync-contract`.

Preserve the existing configured Git author/committer identity. Do not modify identity settings or add model
attribution.

## InnioShelf release policy

Every new release goes to Beta first. Leave Stable untouched until the owner explicitly confirms testing that exact version and says everything works. Automated tests, elapsed time, and approval to publish Beta do not qualify. Promote only the existing tested tag and manifest digest. Never rebuild for promotion. Keep the owner's player on Beta. See docs/innio/UPDATES.md.
