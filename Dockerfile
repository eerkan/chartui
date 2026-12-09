# syntax=docker/dockerfile:1

# chartui as a container image: one static binary on an empty image.
#
#   docker build -t chartui .
#   docker run -it --rm chartui
#
# The application needs nothing beyond a terminal and the network. TLS is rustls with its root
# certificates built in, so there is no certificate store to keep current, and the fonts of the
# PNG export are part of the binary. The time zone rules are the only files copied next to it:
# `TZ` selects one (`docker run -e TZ=Europe/Istanbul`), and the clock is UTC without it.

# The Alpine image of Rust builds for the musl target, which gives a static binary
FROM rust:1-alpine AS build
# Set by the builder for the platform it builds (`linux/arm64`, `linux/amd64`). The build output
# of two platforms is kept apart, so that one is not compiled over the other.
ARG TARGETPLATFORM
RUN apk add --no-cache tzdata
WORKDIR /src
COPY . .
# The downloaded crates and the build output live in cache mounts, so a second build on the
# same machine compiles only what changed. The binary is copied out of them, because a cache
# mount is not kept in the layer.
RUN --mount=type=cache,id=chartui-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=chartui-target-${TARGETPLATFORM},target=/src/target \
    cargo build --release --locked && cp target/release/chartui /chartui

FROM scratch
COPY --from=build /chartui /chartui
COPY --from=build /usr/share/zoneinfo /usr/share/zoneinfo
# The empty image has no user database, so the runtime sets no `HOME` of its own. The application
# finds its settings (`~/.config/chartui`) and the folder of its exports (`~/Downloads`) through
# it; mount a folder over the settings to keep them:
#   docker run -it --rm -v ~/.config/chartui:/root/.config/chartui chartui
ENV HOME=/root
ENV TERM=xterm-256color
ENTRYPOINT ["/chartui"]
