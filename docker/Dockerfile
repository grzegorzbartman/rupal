# syntax=docker/dockerfile:1.7
# The Rupal container image (docs/guides/release.md).
#
# The image runs `rupal serve` as a non-root user on distroless (glibc, libgcc; no shell).
# It holds the `rupal` binary only: no Drupal core files and no Drupal docroot. The binary is the
# default build, which reads no Drupal file: the site is the data
# volume (SQLite database, public files).
#
# From source (the default; compiles in the builder stage):
#   docker build -f docker/Dockerfile -t rupal:dev .
# From prebuilt binaries (scripts/release.sh --image, .github/workflows/release.yml); the named
# context `dist` holds linux-<arch>/rupal:
#   docker build -f docker/Dockerfile --build-arg BIN_STAGE=bin-prebuilt \
#     --build-context dist=dist/v0.1.0/image -t rupal:0.1.0 .
#
# Run (the hash salt is a secret of the site: never bake it into an image):
#   docker run --rm -e RUPAL_HASH_SALT=<random> -v rupal-data:/var/lib/rupal \
#     rupal:<version> site:install minimal --account-pass <pw>
#   docker run -d -p 8080:8080 -e RUPAL_HASH_SALT=<random> -v rupal-data:/var/lib/rupal \
#     rupal:<version>

ARG RUST_VERSION=1.97.0
ARG BIN_STAGE=bin-source

# --- The binary, built from this checkout ---------------------------------------------------
FROM rust:${RUST_VERSION}-slim-trixie AS builder
ARG RUST_VERSION
# The image's toolchain: rust-toolchain.toml also names rustfmt and clippy, which rustup would
# download first; the build needs neither.
ENV RUSTUP_TOOLCHAIN=${RUST_VERSION}
WORKDIR /src
COPY . .
# Optional secret `cacert`: the CA bundle of a TLS-intercepting proxy for the crates.io
# downloads (`--secret id=cacert,src=<bundle>`, with `--network host` and the build argument
# HTTPS_PROXY for a proxy on the host's loopback). A secret is not stored in the image.
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/src/target,sharing=locked \
    --mount=type=secret,id=cacert,required=false \
    if [ -s /run/secrets/cacert ]; then export CARGO_HTTP_CAINFO=/run/secrets/cacert; fi \
    && CARGO_INCREMENTAL=0 cargo build --locked --profile dist -p rupal-cli --bin rupal \
    && cp target/dist/rupal /rupal

FROM scratch AS bin-source
COPY --from=builder /rupal /rupal

# --- The binary, prebuilt by the release workflow (glibc 2.35 baseline) ---------------------
FROM scratch AS bin-prebuilt
ARG TARGETARCH
COPY --from=dist linux-${TARGETARCH}/rupal /rupal

FROM ${BIN_STAGE} AS bin

# --- The writable data directory, made on the build platform (no emulation for arm64) ------
FROM --platform=$BUILDPLATFORM busybox:1.37.0 AS layout
RUN mkdir -p /out/var/lib/rupal && chown 65532:65532 /out/var/lib/rupal

# --- Runtime --------------------------------------------------------------------------------
FROM gcr.io/distroless/cc-debian13:nonroot AS runtime
# Nested directories keep their owner (a COPY of a directory itself would make it root's).
COPY --from=layout /out/ /
COPY --from=bin /rupal /usr/local/bin/rupal
# The site root is the data directory (its public files); the release build reads no Drupal
# file.
ENV RUPAL_SITE_ROOT=/var/lib/rupal \
    RUPAL_DATABASE_URL=sqlite:///var/lib/rupal/rupal.sqlite
USER 65532:65532
WORKDIR /var/lib/rupal
EXPOSE 8080
VOLUME ["/var/lib/rupal"]
LABEL org.opencontainers.image.title="Rupal" \
      org.opencontainers.image.description="Rupal: Drupal core in Rust (rupal serve)"
ENTRYPOINT ["/usr/local/bin/rupal"]
CMD ["serve", "--listen", "0.0.0.0:8080"]
