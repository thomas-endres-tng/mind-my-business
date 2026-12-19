# Releasing

A release is built automatically when a Git tag is pushed, through the GitHub Actions workflow
at `.github/workflows/release.yml` and the mirrored Forgejo Actions workflow at
`.forgejo/workflows/release.yml`.

## Trigger

```sh
git tag v0.1.0
git push origin v0.1.0
```

Pushing any tag (`tags: ['**']`) runs the release pipeline. The tag name is used as the release
name.

## Pipeline

1. **Build matrix** (native/cross release builds using `--locked`):
   - Linux x86_64 (`x86_64-unknown-linux-gnu`) → `mind-my-business-linux-x86_64`
   - Windows x86_64 (`x86_64-pc-windows-msvc`) → `mind-my-business-windows-x86_64.exe`
   - macOS Apple Silicon (`aarch64-apple-darwin`) → `mind-my-business-macos-aarch64`
   - macOS Intel (`x86_64-apple-darwin`) → `mind-my-business-macos-x86_64`
2. Each build uploads its binary as a workflow artifact.
3. A single release job downloads all artifacts, adds `LICENSE`, `README.md`,
   `THIRD_PARTY_NOTICES.md`, generates `SHA256SUMS.txt`, and creates/publishes the release on the
   hosting platform:
   - GitHub: `softprops/action-gh-release@v2` with generated release notes.
   - Forgejo: `https://code.forgejo.org/actions/forgejo-release@v2` (`direction: upload`,
     `override: "true"`).

## Forgejo runner requirements

Forgejo has no hosted runner fleet; the repository's Forgejo runner must provide runners with
labels matching the matrix (`ubuntu-latest`, `windows-latest`, `macos-latest`). If your runners use
different labels (`docker`, `linux`, etc.), update the matrix `os` values in
`.forgejo/workflows/release.yml` accordingly. The build step installs a Rust toolchain via
rustup, so runners only need network access to `static.rust-lang.org` / `sh.rustup.rs` and a C
toolchain for the platform (Xcode CLT on macOS, MSVC build tools on Windows).

Forgejo does not support the workflow `permissions:` field (including it causes the job to be
ignored with a warning), so the Forgejo workflow omits it. The release action uses Forgejo's
automatic job token (`forge.token`) by default, which has repository write access for tag pushes.
If your Forgejo instance restricts the automatic token, create an authorized integration/token with
`write:repository` permission and pass it via a secret to the `token` input of the release step.

## Local verification

The same commands used by the workflow can be run locally:

```sh
cargo build --release --locked -p mindmap-app --bin mind-my-business
cargo test --workspace
```
