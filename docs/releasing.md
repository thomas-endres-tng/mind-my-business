# Releasing

A release is built automatically when a version tag is pushed, through the GitHub Actions workflow
at `.github/workflows/release.yml` and the mirrored Forgejo Actions workflow at
`.forgejo/workflows/release.yml`.

## Trigger

```sh
git tag v0.1.0
git push origin v0.1.0
```

Only tags matching `v*` start the release pipeline; other tags are ignored. The tag name is used
as the release name.

## Pipeline

1. **Verify.** Nothing is built for release until verification passes:
   - GitHub: the release workflow calls the full CI workflow (`ci.yml`). That covers format,
     Clippy, tests on Linux/macOS/Windows, benchmark budgets, the MSRV check, `cargo deny`
     (advisories, licenses, sources) and coverage.
   - Forgejo: a `verify` job runs format, Clippy and the test suite on Linux.
2. **Build matrix** (native/cross release builds using `--locked`):
   - Linux x86_64 (`x86_64-unknown-linux-gnu`) → `mind-my-business-linux-x86_64`
   - Windows x86_64 (`x86_64-pc-windows-msvc`) → `mind-my-business-windows-x86_64.exe`
   - macOS Apple Silicon (`aarch64-apple-darwin`) → `mind-my-business-macos-aarch64`
   - macOS Intel (`x86_64-apple-darwin`) → `mind-my-business-macos-x86_64`
3. Each build uploads its binary as a workflow artifact.
4. A single release job downloads all artifacts, adds `LICENSE`, `README.md`,
   `THIRD_PARTY_NOTICES.md`, generates `SHA256SUMS.txt`, and publishes the release:
   - GitHub: `softprops/action-gh-release` with generated release notes.
   - Forgejo: `actions/forgejo-release` (`direction: upload`, `override: "true"`).

## Supply-chain hardening

- **Pinned actions.** Every third-party action is referenced by its full commit SHA, with the
  release tag in a comment (`uses: owner/action@<sha> # vX.Y.Z`). To update one, resolve the new
  tag to its commit (for example
  `curl -H 'Accept: application/vnd.github.sha' https://api.github.com/repos/<owner>/<action>/commits/<tag>`)
  and replace both the SHA and the comment.
- **Least privilege (GitHub).** Workflows default to `contents: read`; only the final release job
  gets `contents: write`. Checkouts use `persist-credentials: false`.
- **Pinned toolchain.** `rust-toolchain.toml` pins the exact Rust release used by CI and release
  builds. The minimum supported version (`rust-version` in `Cargo.toml`) is checked separately
  in CI. Bump both deliberately.
- **Verified Rust installer (Forgejo).** Forgejo runners may lack rustup, so
  `scripts/ci/install-rust.sh` downloads a pinned `rustup-init` release and checks its SHA-256
  before running it, instead of piping a script into `sh`. Update `RUSTUP_VERSION` and the
  checksums together; the script header explains where to find them.
- **Dependency policy.** `deny.toml` lists allowed licenses (all compatible with
  GPL-3.0-or-later) and allowed sources (crates.io only). Known vulnerabilities and yanked
  crates fail CI.

## Forgejo runner requirements

Forgejo has no hosted runner fleet; the repository's Forgejo runner must provide runners with
labels matching the matrix (`ubuntu-latest`, `windows-latest`, `macos-latest`). If your runners use
different labels (`docker`, `linux`, etc.), update the matrix `os` values in
`.forgejo/workflows/release.yml` accordingly. Runners need `bash`, `curl`, network access to
`static.rust-lang.org`, and a C toolchain for the platform (Xcode CLT on macOS, MSVC build tools
on Windows).

Forgejo does not support the workflow `permissions:` field (including it causes the job to be
ignored with a warning), so the Forgejo workflow omits it. The release action uses Forgejo's
automatic job token (`forge.token`) by default, which has repository write access for tag pushes.
If your Forgejo instance restricts the automatic token, create an authorized integration/token with
`write:repository` permission and pass it via a secret to the `token` input of the release step.

## Local verification

The same checks used by the pipelines can be run locally:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run --release --locked -p mindmap-app --example benchmark
cargo deny check            # requires: cargo install cargo-deny --locked
```
