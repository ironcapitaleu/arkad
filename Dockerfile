# Container images for the binaries `backfill`, `daily_filings`, `gold-export`, `series`,
# `taxonomy_elements`, and `transform`, one image per binary.
#
# Build from the repository root, one target per image:
#   docker build --target backfill -t arkad-backfill .
#   docker build --target daily-filings -t arkad-daily-filings .
#   docker build --target gold-export -t arkad-gold-export .
#   docker build --target series -t arkad-series .
#   docker build --target taxonomy-elements -t arkad-taxonomy-elements .
#   docker build --target transform -t arkad-transform .
#
# The binaries are static musl binaries for x86_64, linked by zig through `cargo zigbuild`.
# Every stage pins `linux/amd64`, so an arm64 host builds the same image as CI and Cloud Run.

# The runtime base holds the CA certificates, `/etc/passwd`, and `/tmp`, and has no shell.
FROM --platform=linux/amd64 gcr.io/distroless/static-debian13 AS distroless

# The build stage compiles every binary in one call. Every target shares its cache.
# The tag names the version of `rust-toolchain.toml`. CI fails if the two differ.
FROM --platform=linux/amd64 rust:1.99.1-trixie AS toolchain
ARG ZIGLANG_VERSION=0.17.0
# The SHA-256 of the manylinux x86_64 wheel of `ziglang` ${ZIGLANG_VERSION}, from the PyPI JSON API.
# Change it together with ZIGLANG_VERSION.
ARG ZIGLANG_SHA256=97079827064a7492cce5541ceb438ae8003ce1e54e399676da2d62fb7a5dc08b
ARG CARGO_ZIGBUILD_VERSION=0.24.0
# zig comes from the `ziglang` wheel on PyPI. The image has no pip, so the wheel is unpacked as a zip.
RUN wheel_url="$(curl -fsSL "https://pypi.org/pypi/ziglang/${ZIGLANG_VERSION}/json" \
        | python3 -c 'import json, sys; print(next(u["url"] for u in json.load(sys.stdin)["urls"] if "manylinux" in u["filename"] and "x86_64" in u["filename"]))')" \
    && curl -fsSL "$wheel_url" -o /tmp/ziglang.whl \
    && echo "${ZIGLANG_SHA256}  /tmp/ziglang.whl" | sha256sum -c - \
    && python3 -m zipfile -e /tmp/ziglang.whl /opt/ \
    && rm /tmp/ziglang.whl \
    && chmod +x /opt/ziglang/zig \
    && ln -s /opt/ziglang/zig /usr/local/bin/zig \
    && cargo install --locked "cargo-zigbuild@${CARGO_ZIGBUILD_VERSION}" \
    && rustup target add x86_64-unknown-linux-musl \
    && cargo install --locked cargo-chef@0.1.78
WORKDIR /arkad

FROM toolchain AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM toolchain AS build
COPY --from=planner /arkad/recipe.json recipe.json
RUN cargo chef cook --release --zigbuild --locked -p sec -p gold --features tracing-logging \
        --target x86_64-unknown-linux-musl --recipe-path recipe.json
# The binaries to compile, separated by spaces. The default compiles every binary. CD passes only
# the binaries of the images it builds, so one build compiles each crate once.
ARG BINARIES="backfill daily_filings gold-export series taxonomy_elements transform"
WORKDIR /arkad
COPY . .
# `--features` applies to each selected package that declares the feature, so only `sec` gets
# `tracing-logging`. Both packages stay selected for any set of binaries, so cargo resolves the
# same features, and each binary is the same whichever others compile with it.
RUN cargo zigbuild --release --locked -p sec -p gold --features tracing-logging \
        $(printf -- '--bin %s ' ${BINARIES}) \
        --target x86_64-unknown-linux-musl
# An empty home directory to copy with its owner into the runtime stage.
RUN mkdir -p /out/home/arkad
# The distroless `passwd` and `group` plus the user and group `arkad` (10001), so `HOME` is
# `/home/arkad`. The images do not use the distroless user `nonroot` (65532).
COPY --from=distroless /etc/passwd /etc/group /out/etc/
RUN echo 'arkad:x:10001:10001:arkad:/home/arkad:/sbin/nologin' >> /out/etc/passwd \
    && echo 'arkad:x:10001:' >> /out/etc/group

FROM distroless AS runtime
COPY --from=build /out/etc/passwd /out/etc/group /etc/
# Without `--chown`, root owns `/home/arkad`, and user 10001 cannot create the storage root `data`.
COPY --from=build --chown=10001:10001 /out/home/arkad /home/arkad
USER 10001:10001
WORKDIR /home/arkad

FROM runtime AS backfill
COPY --from=build /arkad/target/x86_64-unknown-linux-musl/release/backfill /usr/local/bin/backfill
ENTRYPOINT ["/usr/local/bin/backfill"]

FROM runtime AS daily-filings
COPY --from=build /arkad/target/x86_64-unknown-linux-musl/release/daily_filings /usr/local/bin/daily_filings
ENTRYPOINT ["/usr/local/bin/daily_filings"]

FROM runtime AS taxonomy-elements
COPY --from=build /arkad/target/x86_64-unknown-linux-musl/release/taxonomy_elements /usr/local/bin/taxonomy_elements
ENTRYPOINT ["/usr/local/bin/taxonomy_elements"]

FROM runtime AS transform
COPY --from=build /arkad/target/x86_64-unknown-linux-musl/release/transform /usr/local/bin/transform
ENTRYPOINT ["/usr/local/bin/transform"]

FROM runtime AS series
COPY --from=build /arkad/target/x86_64-unknown-linux-musl/release/series /usr/local/bin/series
ENTRYPOINT ["/usr/local/bin/series"]

FROM runtime AS gold-export
COPY --from=build /arkad/target/x86_64-unknown-linux-musl/release/gold-export /usr/local/bin/gold-export
ENTRYPOINT ["/usr/local/bin/gold-export"]
