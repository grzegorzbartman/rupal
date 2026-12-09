# Releases: versions, changelog, binaries, container image


** (license): AGPL-3.0-or-later** (accepted 2026-12-07; `LICENSE`, `THIRD_PARTY_NOTICES.md`). Before a release stayed a draft: do not publish
binaries or images, and do not set `RUPAL_PUBLISH_IMAGE`.

## Versions

| What | Where | Example |
|---|---|---|
| Rupal version | `workspace.package.version` in the root `Cargo.toml` (all crates inherit it); `rupal_kernel::version::RUPAL_VERSION` | `0.1.0`, `0.1.0-rc1`, `0.2.0-dev` |
| Drupal core version that Rupal implements | `[workspace.metadata.rupal] drupal-core`; `rupal_kernel::version::DRUPAL_CORE_VERSION` | `12.0.0-rc1` |
| Both | `rupal --version`, `rupal -V`; `rupal_kernel::version::LONG_VERSION` | `rupal 0.1.0 (Drupal core 12.0.0-rc1)` |

Grammar: `MAJOR.MINOR.PATCH` with an optional `-alphaN`, `-betaN`, `-rcN` (releases) or `-dev`
(the workspace between releases). Not allowed: `0.1.0-dev.1`, `0.1.0-alpha.1`, `0.1.0+meta`:
Drupal's `ExtensionVersion` cannot read them, so the update report could not compare them with
the release feed. `rupal_kernel::version::version_kind()` is the check; its unit test fails when
`Cargo.toml` has another version or another Drupal core version than the constants.

Change the Drupal core version in two places: `Cargo.toml` (`drupal-core`) and the macro in
`crates/rupal-kernel/src/version.rs` (the test compares them). `modules/locale/src/config.rs`
keeps its own literal (no rupal-kernel dependency).

## Make a release

Prerequisites: a clean tree on the release branch, CI green for `HEAD`, Python 3.11 or newer
(`tomllib`), and the changes since the last release written in the `[Unreleased]` section of
`CHANGELOG.md` ([Keep a Changelog](https://keepachangelog.com/en/1.1.0/): `Added`, `Changed`,
`Deprecated`, `Removed`, `Fixed`, `Security`).

```bash
# Try it first: every step, then Cargo.toml, the lockfiles and CHANGELOG.md are restored.
scripts/release.sh 0.1.0 --dry-run [--image]
# The release: bump, changelog, scripts/check.sh, dist build, tarball, SHA256SUMS,
# feed entry, one local commit "release: v0.1.0". Nothing is tagged or pushed.
scripts/release.sh 0.1.0 [--type "Bug fixes"] [--type "Security update"]
```

The script prints the commands for a person:

```bash
git show --stat HEAD
git tag -a v0.1.0 -m "Rupal 0.1.0"
git push origin <branch>
git push origin v0.1.0     # starts .github/workflows/release.yml
```

Options and environment:

| | |
|---|---|
| `--dry-run` | Restore the changed files at the end; no commit. |
| `--skip-check` | Skip `scripts/check.sh` (only with `--dry-run`). |
| `--image` | Also build the local image `rupal:<version>` from the binary and run `scripts/release-image-smoke.sh`. Needs Docker, curl and python3. The smoke test installs `minimal` and `standard` and serves them without any Drupal file. |
| `--type T` | Release type of the feed entry: `New features` (default), `Bug fixes`, `Security update`. |
| `CARGO_TARGET_DIR` | Default `target`. The binary is `$CARGO_TARGET_DIR/dist/rupal`. |
| `RUPAL_DIST_DIR` | Default `dist` (ignored by git). Output: `dist/v<version>/`. |
| `RUPAL_RELEASE_REPO_URL` | The GitHub repository URL for the feed links; default from `git remote get-url origin`. |

Output of `dist/v<version>/`: `rupal-<version>-<host target>.tar.gz` (`rupal`, `README.md`,
`CHANGELOG.md`; reproducible: sorted names, owner 0, mtime = release time, `gzip -n`),
`SHA256SUMS`, `release-history/rupal-release-<version>.xml` (the `<release>` element) and
`release-history/rupal-current-<version>.xml` (a feed document with this release only).

After the version bump the next development version can be set by hand: `version =
"0.2.0-dev"` in `Cargo.toml`, then `cargo update --workspace --offline`.

## The release workflow

`.github/workflows/release.yml` runs on a pushed tag `v*`, or by hand (`workflow_dispatch` with
an existing tag). It never publishes:

| Job | Does |
|---|---|
| `verify` | The tag is `v<release version>`, equals `workspace.package.version`, and `CHANGELOG.md` has its section. |
| `build` | `cargo build --locked --profile dist -p rupal-cli --bin rupal` for `x86_64-unknown-linux-gnu` and, cross-compiled on the same Ubuntu 22.04 runner, `aarch64-unknown-linux-gnu`; `--version` check (aarch64 under `qemu-aarch64`); prints the newest glibc symbol; tarball by `scripts/release-package.sh`; the feed tool (`release_feed`) on x86_64. |
| `image` | `docker buildx` of `docker/Dockerfile` with the prebuilt binaries for `linux/amd64,linux/arm64` into an OCI archive; the amd64 image is loaded and smoke-tested (`scripts/release-image-smoke.sh` without a docroot: `--version`, non-root, no Drupal files, then `minimal` and `standard` installed into SQLite and served with the HTTP steps of `scripts/standalone-smoke.py`; the workflow never downloads Drupal); pushed to `ghcr.io/<owner>/rupal:<version>` only if the repository variable `RUPAL_PUBLISH_IMAGE` is `true`. |
| `release` | `SHA256SUMS` of all assets, the feed entry for both tarballs, notes from the `CHANGELOG.md` section, `gh release create --draft --verify-tag` (`--prerelease` for `-alphaN`/`-betaN`/`-rcN`). |

Then a person: checks the draft, adds `rupal-release-<version>.xml` on top of `<releases>` of the
published feed document (`<feed>/rupal/current`) and checks it with
`cargo run -p rupal-module-update --example release_feed -- check <feed file>`, and publishes the
draft (only).

## The release feed entry

`rupal_module_update::feed` writes the `<release>` element in the drupal.org release
history format and checks a feed document the way a site reads it: `parse_xml()`, the
`short_name`, `ProjectRelease::from_array()` and `ExtensionVersion` for each release, and the
calculator (the newest release, installed, is `CURRENT`).

```bash
cargo run -p rupal-module-update --example release_feed -- entry --version 0.1.0 \
  --date "$(date -u +%s)" --release-link <repo>/releases/tag/v0.1.0 --link <repo> \
  --file <repo>/releases/download/v0.1.0/rupal-0.1.0-x86_64-unknown-linux-gnu.tar.gz=<local tarball> \
  --out-dir /tmp/feed
cargo run -p rupal-module-update --example release_feed -- check /tmp/feed/rupal-current-0.1.0.xml
```

## The container image

`docker/Dockerfile` (with `.dockerignore` at the root): distroless `cc-debian13:nonroot`,
user 65532, no shell. Contents: `/usr/local/bin/rupal` and the empty directories
`/var/lib/rupal` (owned by 65532). **No Drupal core files and no Drupal docroot are in the
image or the release, the build never downloads them, and the release binary has no code that
reads Drupal files** (the release and image builds are the default feature set,
without `drupal-themes`; the guard `default_build_reads_no_drupal_files` proves the code, and
`scripts/release-image-smoke.sh` the image). Defaults:
`RUPAL_DATABASE_URL=sqlite:///var/lib/rupal/rupal.sqlite`, `CMD serve --listen 0.0.0.0:8080`,
volume `/var/lib/rupal`. Set `RUPAL_HASH_SALT` at run time; it is never in the image. For MySQL
or PostgreSQL set `RUPAL_DATABASE_URL`.

The site is the volume: `RUPAL_SITE_ROOT=/var/lib/rupal` (its public files). The former
temporary Drupal docroot mount at `/opt/rupal/web` is gone. A site whose `system.theme`
names a Drupal theme does not render pages in this build: `rupal theme:enable rupal_front
--default` (and `rupal_admin --admin`), or `rupal import:php-site` for a PHP site.

```bash
# Build from prebuilt binaries (what the workflow does); dist/v<version>/image/linux-amd64/rupal:
docker build -f docker/Dockerfile --build-arg BIN_STAGE=bin-prebuilt \
  --build-context dist=dist/v0.1.0/image -t rupal:0.1.0 .
# Build from source (compiles in a rust:1.97.0-slim-trixie stage; the image's toolchain, no
# rustup component download):
docker build -f docker/Dockerfile -t rupal:dev .
# ... behind a TLS-intercepting proxy on the host's loopback (the agent containers): the proxy's
# CA as the optional build secret `cacert` (never stored in the image), and Docker Hub images
# from a mirror when Docker Hub answers 429 (a named context replaces a FROM image):
docker build -f docker/Dockerfile --network host --build-arg HTTPS_PROXY="$HTTPS_PROXY" \
  --secret id=cacert,src=/root/.ccr/ca-bundle.crt \
  --build-context rust:1.97.0-slim-trixie=docker-image://mirror.gcr.io/library/rust:1.97.0-slim-trixie \
  --build-context busybox:1.37.0=docker-image://mirror.gcr.io/library/busybox:1.37.0 -t rupal:dev .

# A new site on a volume, then the server:
salt=$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')
docker run --rm -e RUPAL_HASH_SALT=$salt -v rupal-data:/var/lib/rupal \
  rupal:0.1.0 site:install minimal --account-pass '<password>'
docker run -d -p 8080:8080 -e RUPAL_HASH_SALT=$salt -v rupal-data:/var/lib/rupal rupal:0.1.0

# --version, non-root, no Drupal files; for minimal and standard: install, /user/login 200,
# its stylesheet 200, /core/misc/drupal.js 404, then scripts/standalone-smoke.py (form login,
# admin pages in rupal_admin, for standard an article through /node/add/article, saved and
# viewed in rupal_front, logout):
scripts/release-image-smoke.sh rupal:0.1.0
```

Parity work against PHP (the legacy Drupal-theme path) uses a separate build,
`cargo build -p rupal-cli --features drupal-themes`; it is never released.

## Proof (2026-12-04, the image without Drupal files)

- The image from source (`bin-source`, default build): first failed on the build context
  (`.dockerignore` lacked `themes/` and `translations/`); fixed, then built in 13m 48s
  (`dist` profile 13m 35s), 256.0 MB, binary 150.7 MB.
  `scripts/release-image-smoke.sh` on it: `--version`, user 65532:65532, 0 Drupal files; for
  `minimal` and `standard`: install into SQLite on a volume (no docroot mounted), first
  `/user/login` 200, its CSS aggregate 200, `/core/misc/drupal.js` 404, then 51/51 steps of
  `scripts/standalone-smoke.py` PASS (minimal 21, standard 30: form login, 11 or 13 admin pages
  in `rupal_admin`, the lists without views or the views, an article saved through
  `/node/add/article` and viewed in `rupal_front`, logout).
- `scripts/release.sh 0.1.0-alpha1 --dry-run --image` on a clean tree: the full
  `scripts/check.sh` with the bumped version passed (692 test result lines ok, 0 failed, 64
  oracle tests skipped: the reference site's), then the `dist` build stopped on a full disk of
  the shared host (no space left on device); the files were restored. A second run with
  `--skip-check` on the same clean tree: `dist` binary (`rupal 0.1.0-alpha1 (Drupal core
  12.0.0-rc1)`), tarball (58 MB) and `SHA256SUMS`, the feed entry read back by the update
  module, the image from the prebuilt binary (255.8 MB, user 65532, 0 Drupal files) and the
  smoke test above (51/51); `git status` clean afterwards, no tag.
- Not run: the workflow on GitHub, the arm64 image, the GHCR push.

## Proof (2026-12-03, Phase 11.5)

- `scripts/release.sh 0.1.0-dev.1 --dry-run`: refused before any change (exit 1); also refused:
  a dirty tree, the current version, `--skip-check` without `--dry-run`.
- `scripts/release.sh 0.1.0-alpha1 --dry-run --image` on a clean tree: the
  full `scripts/check.sh` with the bumped version (313 test result lines ok, cargo-deny ok), the
  `dist` binary (`rupal 0.1.0-alpha1 (Drupal core 12.0.0-rc1)`), the tarball (54 MB) and
  `SHA256SUMS`, the feed entry read back by the update module, the image built from the
  prebuilt binary (235 MB, user 65532, 0 Drupal files) and `scripts/release-image-smoke.sh`
  with the temporary docroot mount (site install, first `/user/login` 200, core asset 200, CSS
  aggregate 200); then the files were restored (`git status` clean). Two earlier dry runs failed
  and found two problems (a test with the literal version; the `dist` build).
- `scripts/release-package.sh` twice with the same input: byte-identical tarballs.
- The C dependencies of the aarch64 build (`aws-lc-sys`, `libsqlite3-sys`, `libz-sys`)
  cross-compile with `gcc-aarch64-linux-gnu` (`cargo build --profile dist --target
  aarch64-unknown-linux-gnu -p rupal-database -p rupal-http-client`, 2m 44s).
- A local `release.sh` binary needs the host's glibc (2.39 here); the 2.35 baseline holds only
  for the workflow's Ubuntu 22.04 builds (checked there with `objdump -T`).
- Not run: the workflow on GitHub (no tag was pushed; `actionlint` not available), the image
  from source (`bin-source`), the full aarch64 binary and its qemu check, the multi-arch OCI
  export, the GHCR push.
